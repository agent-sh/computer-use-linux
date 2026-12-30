//! Opt-in, foreground GNOME activation. Only a keyboard portal session may
//! drive the switcher. Never use these observations to infer pointer geometry.
use super::gnome_atspi::{self, Listing};
use crate::remote_desktop::{switch_chord, InputOperationGuard, PortalKeyboardSession};
use crate::windowing::{WindowFocusResult, WindowInfo, GNOME_ATSPI_BACKEND};
use anyhow::{bail, ensure, Context, Result};
use std::time::Duration;
use tokio::time::{sleep, timeout};
use zbus::{Connection, Proxy};

// At most 18 taps per chord: 35 ms to open the switcher, then 17
// repeats at 20 ms. Reserve 125 ms of the Alt hold for portal round trips.
const MAX_TAPS: usize = 18;
const ALT_LIMIT: Duration = Duration::from_millis(500);

pub(crate) fn enabled() -> bool {
    std::env::var("COMPUTER_USE_LINUX_GNOME_ALT_TAB").as_deref() == Ok("1")
}

fn same(a: &WindowInfo, b: &WindowInfo) -> bool {
    a.window_id == b.window_id && a.pid.is_some() && a.pid == b.pid
}

pub(super) fn active(list: &Listing, target: &WindowInfo) -> Result<WindowInfo> {
    ensure!(list.unanswered == 0, "GNOME AT-SPI listing is incomplete");
    ensure!(
        list.windows.iter().filter(|w| same(w, target)).count() == 1,
        "GNOME target disappeared or is ambiguous"
    );
    let mut focused = list.windows.iter().filter(|w| w.focused);
    let current = focused
        .next()
        .context("GNOME AT-SPI did not confirm a focused window")?;
    ensure!(
        !current.hidden && current.pid.is_some() && focused.next().is_none(),
        "GNOME focus is ambiguous"
    );
    Ok(current.clone())
}

async fn check_shell(bus: &Connection) -> Result<()> {
    let shell = Proxy::new(
        bus,
        "org.gnome.Shell",
        "/org/gnome/Shell",
        "org.gnome.Shell",
    )
    .await?;
    ensure!(
        !shell.get_property::<bool>("OverviewActive").await?,
        "GNOME overview is open"
    );
    let saver = Proxy::new(
        bus,
        "org.gnome.ScreenSaver",
        "/org/gnome/ScreenSaver",
        "org.gnome.ScreenSaver",
    )
    .await?;
    ensure!(
        !saver.call::<_, _, bool>("GetActive", &()).await?,
        "GNOME screen is locked"
    );
    Ok(())
}

pub(crate) async fn verify(target: &WindowInfo) -> Result<WindowInfo> {
    let current = active(&gnome_atspi::list_windows().await?, target)?;
    ensure!(same(&current, target), "another window has GNOME focus");
    check_shell(&Connection::session().await?).await?;
    Ok(current)
}

async fn bound(action: &str, key: &str) -> Result<bool> {
    let mut cmd = tokio::process::Command::new("gsettings");
    cmd.args(["get", "org.gnome.desktop.wm.keybindings", action]);
    let result = crate::command_runner::output(cmd, "read GNOME window shortcuts").await?;
    ensure!(
        result.status.success(),
        "could not read the GNOME switcher shortcut"
    );
    Ok(String::from_utf8_lossy(&result.stdout)
        .split('\'')
        .any(|s| s.eq_ignore_ascii_case(key)))
}

async fn switch(
    target: &WindowInfo,
    session: &PortalKeyboardSession,
    guard: InputOperationGuard,
    require_transition: bool,
) -> Result<WindowInfo> {
    let bus = Connection::session().await?;
    let mut list = gnome_atspi::list_windows().await?;
    let mut current = active(&list, target)?;
    ensure!(
        list.windows.len() <= MAX_TAPS + 1,
        "GNOME switching supports at most 19 listed windows to limit how long Alt is held"
    );
    // A stale Active bit can survive loss of focus. Before typing, require
    // the target to change from inactive to active in this operation.
    let cycle = require_transition && same(&current, target);
    if cycle || !same(&current, target) {
        ensure!(
            list.windows.len() > 1,
            "Cannot confirm a fresh GNOME focus transition with one window"
        );
        let windows = bound("switch-windows", "<Alt>Tab").await?;
        ensure!(
            windows || bound("switch-applications", "<Alt>Tab").await?,
            "Alt+Tab is not bound to the GNOME switcher"
        );
        let idle = Proxy::new(
            &bus,
            "org.gnome.Mutter.IdleMonitor",
            "/org/gnome/Mutter/IdleMonitor/Core",
            "org.gnome.Mutter.IdleMonitor",
        )
        .await?;
        // Opening a new switcher always starts at the second MRU entry.
        // Advance one more position per attempt instead of toggling two apps.
        let mut tabs = 0;
        let mut group_steps = 0;
        for step in 1..list.windows.len() + usize::from(cycle) {
            let within_app = !windows
                && current.pid == target.pid
                && (!cycle || step != 1 || list.windows.iter().all(|w| w.pid == target.pid));
            let count = if within_app {
                ensure!(
                    bound("switch-group", "<Alt>Above_Tab").await?,
                    "GNOME has no Alt+Above_Tab group shortcut"
                );
                group_steps += 1;
                group_steps
            } else {
                tabs += 1;
                tabs
            };
            check_shell(&bus).await?;
            // Require a quiet half second before starting. Never wait for a
            // person to finish typing and then resume a pending switch.
            if step > 1 {
                // Mutter counts the previous virtual chord as input too.
                sleep(Duration::from_millis(420)).await;
                verify(&current).await?;
            }
            let inactive: u64 = idle.call("GetIdletime", &()).await?;
            ensure!(
                inactive >= 500,
                "GNOME detected recent input; retry when the desktop is idle"
            );
            // Bound how long Alt can be held, including a stalled portal.
            timeout(
                ALT_LIMIT,
                switch_chord(session, within_app, count, guard.clone()),
            )
            .await
            .context("GNOME switcher chord timed out")??;
            sleep(Duration::from_millis(100)).await;
            list = gnome_atspi::list_windows().await?;
            let next = active(&list, target)?;
            ensure!(
                !same(&next, &current),
                "GNOME switcher did not change focus"
            );
            if cycle && step == 1 {
                tabs = 0;
                group_steps = 0;
            }
            current = next;
            if same(&current, target) {
                break;
            }
        }
    }
    if !same(&current, target) {
        bail!("GNOME switcher could not reach the requested window");
    }
    sleep(Duration::from_millis(50)).await;
    verify(target).await
}

pub(crate) async fn activate(
    target: WindowInfo,
    session: &PortalKeyboardSession,
    guard: InputOperationGuard,
    require_transition: bool,
) -> Result<WindowFocusResult> {
    // Allow one full chord (500 ms), settling and idle time (520 ms),
    // and two AT-SPI observations per step, plus startup and final checks.
    let step = ALT_LIMIT + Duration::from_millis(520) + 2 * Duration::from_millis(1500);
    let budget = Duration::from_secs(5) + step * (MAX_TAPS + 1) as u32;
    let current = timeout(budget, switch(&target, session, guard, require_transition))
        .await
        .context("GNOME switching timed out")??;
    Ok(WindowFocusResult {
        requested_window: target,
        focused_window: Some(current),
        exact_window_focused: true,
        app_focused: true,
        only_window_of_app: false,
        backend: GNOME_ATSPI_BACKEND.to_string(),
        note: "GNOME AT-SPI reported the requested window active twice after portal consent."
            .into(),
    })
}
