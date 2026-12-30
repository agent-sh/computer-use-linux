//! Opt-in, foreground GNOME activation. Only a keyboard portal session may
//! drive the switcher. Never use these observations to infer pointer geometry.
use super::gnome_atspi::{self, Listing};
use crate::remote_desktop::{
    switch_chord, InputOperationGuard, PortalKeyboardSession, SwitchChord,
};
use crate::windowing::{WindowFocusResult, WindowInfo, GNOME_ATSPI_BACKEND};
use anyhow::{bail, ensure, Context, Result};
use std::time::Duration;
use tokio::time::{sleep, timeout};
use zbus::{Connection, Proxy};

// At most 18 taps per chord: 35 ms to open the switcher, then 17
// repeats at 20 ms. Reserve 125 ms of the Alt hold for portal round trips.
const MAX_FORWARD_TAPS: usize = 18;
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

fn plan(attempt: usize, large_list: bool, backward: bool) -> Result<SwitchChord> {
    if large_list && attempt > 1 && backward {
        return Ok(SwitchChord::Backward);
    }
    ensure!(
        attempt <= MAX_FORWARD_TAPS,
        "GNOME needs a matching backward switcher shortcut to continue safely"
    );
    Ok(SwitchChord::Forward(attempt))
}

async fn backward_bound(windows: bool, group: bool) -> Result<bool> {
    let (action, key) = if group {
        ("switch-group-backward", "Above_Tab")
    } else if windows {
        ("switch-windows-backward", "Tab")
    } else {
        ("switch-applications-backward", "Tab")
    };
    Ok(bound(action, &format!("<Shift><Alt>{key}")).await?
        || bound(action, &format!("<Alt><Shift>{key}")).await?)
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
        // A forward selection moves the chosen entry to the front. A
        // backward selection moves the tail to the front, so repeated
        // single backward steps visit the rest without a long Alt hold.
        let large_list = list.windows.len() > MAX_FORWARD_TAPS + 1;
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
            let backward = large_list && count > 1 && backward_bound(windows, within_app).await?;
            let chord = plan(count, large_list, backward)?;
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
                switch_chord(session, within_app, chord, guard.clone()),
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
    // Keep the original overall deadline independent of the window count.
    let budget = Duration::from_millis(81_380);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_switcher_visits_every_entry_without_extending_a_chord() {
        for size in [20, 24, 50] {
            let mut mru: Vec<_> = (0..size).collect();
            let mut seen = vec![mru[0]];
            for attempt in 1..size {
                let index = match plan(attempt, true, true).unwrap() {
                    SwitchChord::Forward(1) => 1,
                    SwitchChord::Backward => size - 1,
                    other => panic!("unexpected chord {other:?}"),
                };
                let selected = mru.remove(index);
                mru.insert(0, selected);
                seen.push(selected);
            }
            seen.sort_unstable();
            assert_eq!(seen, (0..size).collect::<Vec<_>>());
        }
        assert!(plan(MAX_FORWARD_TAPS + 1, true, false).is_err());
        assert_eq!(plan(2, false, true).unwrap(), SwitchChord::Forward(2));
    }
}
