//! Windows on GNOME Wayland without the Shell extension. GNOME Shell answers
//! its window list only to its own programs, so the list and the focus come
//! from AT-SPI. The optional keyboard switcher checks for focus changes separately.

use crate::atspi_tree::{list_app_windows, AccessibleWindow};
use crate::diagnostics::hydrate_session_bus_env;
use crate::terminal::{drop_sessions_matched_by_order, enrich_terminal_windows};
use crate::windowing::backends::gnome::GNOME_SHELL_EXTENSION_SERVICE;
use crate::windowing::registry::BackendProbe;
use crate::windowing::types::{WindowInfo, MAX_WINDOW_ID};
use anyhow::{bail, Context, Result};
use zbus::names::BusName;

pub const GNOME_ATSPI_BACKEND: &str = "gnome-atspi";
const GNOME_SHELL_SERVICE: &str = "org.gnome.Shell";
const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

pub fn probe() -> BackendProbe {
    // The probe runs on threads that may already drive a runtime.
    let listed = std::thread::spawn(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?
            .block_on(async {
                tokio::time::timeout(PROBE_TIMEOUT, list_windows())
                    .await
                    .map_err(|_| "listing windows through AT-SPI timed out".to_string())?
                    .map_err(|error| format!("{error:#}"))
            })
    })
    .join()
    .unwrap_or_else(|_| Err("the AT-SPI window probe panicked".to_string()));
    let ok = listed.is_ok();
    BackendProbe {
        id: GNOME_ATSPI_BACKEND,
        ok,
        can_list_windows: ok,
        can_focus_apps: false,
        can_focus_windows: false,
        detail: match listed {
            Ok(listing) if super::gnome_switch::enabled() => format!("AT-SPI listed {} windows. Portal keyboard switching is enabled without compositor focus verification.", listing.windows.len()),
            Ok(listing) => format!(
                "AT-SPI listed {} windows; activating one needs the GNOME Shell extension",
                listing.windows.len()
            ),
            Err(detail) => detail,
        },
    }
}

pub(crate) struct Listing {
    pub(crate) windows: Vec<WindowInfo>,
    /// Apps that did not answer, so their windows are missing.
    pub(crate) unanswered: usize,
}

/// The windows as they describe themselves. The focus is what they say, which
/// is not enough to send input: a window can go on saying that it is active
/// after it lost the focus (seen with Qt).
pub(crate) async fn list_windows() -> Result<Listing> {
    hydrate_session_bus_env();
    ensure_gnome_wayland()?;
    let connection = zbus::Connection::session()
        .await
        .context("failed to connect to session bus")?;
    let shell_pid = shell_pid_without_extension(&connection).await?;
    let listed = list_app_windows(Some(shell_pid)).await?;
    let mut windows = windows_from(listed.windows);
    enrich_terminal_windows(&mut windows);
    // window_id is a hash here, so its order says nothing.
    drop_sessions_matched_by_order(&mut windows);
    listing(windows, listed.unanswered)
}

/// An empty list would only say that there are no windows, so when apps did
/// not answer it is an error that says so.
fn listing(windows: Vec<WindowInfo>, unanswered: usize) -> Result<Listing> {
    match unanswered_note(unanswered) {
        Some(note) if windows.is_empty() => bail!(note),
        _ => Ok(Listing {
            windows,
            unanswered,
        }),
    }
}

/// What to add to an answer that may miss windows.
pub(crate) fn unanswered_note(apps: usize) -> Option<String> {
    (apps > 0).then(|| {
        format!("{apps} running app(s) did not answer AT-SPI completely, so some windows may be missing")
    })
}

pub async fn focused_window() -> Result<Option<WindowInfo>> {
    let windows = list_windows().await?.windows;
    Ok(windows.into_iter().find(|window| window.focused))
}

fn ensure_gnome_wayland() -> Result<()> {
    let set = |key: &str| std::env::var(key).ok();
    let desktop = [
        "XDG_CURRENT_DESKTOP",
        "DESKTOP_SESSION",
        "XDG_SESSION_DESKTOP",
    ]
    .map(set);
    if !is_gnome_wayland(
        &desktop,
        set("XDG_SESSION_TYPE").as_deref(),
        set("WAYLAND_DISPLAY").as_deref(),
    ) {
        bail!("not a GNOME Wayland session");
    }
    Ok(())
}

fn is_gnome_wayland(
    desktop: &[Option<String>],
    session_type: Option<&str>,
    wayland_display: Option<&str>,
) -> bool {
    crate::server::session_is_wayland(session_type, wayland_display)
        && desktop
            .iter()
            .flatten()
            .any(|name| name.to_ascii_lowercase().contains("gnome"))
}

/// GNOME Shell's pid, to leave out its own windows. An extension that runs
/// but did not answer is an error to show, not a reason to list with less.
async fn shell_pid_without_extension(connection: &zbus::Connection) -> Result<u32> {
    let dbus = zbus::fdo::DBusProxy::new(connection)
        .await
        .context("failed to create session-bus proxy")?;
    if dbus
        .name_has_owner(BusName::try_from(GNOME_SHELL_EXTENSION_SERVICE)?)
        .await
        .context("failed to ask whether the GNOME Shell extension runs")?
    {
        bail!("the computer-use-linux GNOME Shell extension runs, so it handles the windows");
    }
    dbus.get_connection_unix_process_id(BusName::try_from(GNOME_SHELL_SERVICE)?)
        .await
        .context("GNOME Shell is not on the session bus")
}

/// AT-SPI does not know where a window is, its workspace or its desktop file.
/// Only one window can have the focus, so when several say they do, none is
/// reported as focused.
fn windows_from(windows: Vec<AccessibleWindow>) -> Vec<WindowInfo> {
    let one_active = windows.iter().filter(|window| window.active).count() == 1;
    windows
        .into_iter()
        .map(|window| WindowInfo {
            window_id: window_id(&window.object_ref),
            title: window.title,
            app_id: window.app_name,
            wm_class: None,
            pid: window.pid,
            bounds: None,
            workspace: None,
            focused: window.active && one_active,
            hidden: window.minimized,
            client_type: None,
            backend: GNOME_ATSPI_BACKEND.to_string(),
            terminal: None,
        })
        .collect()
}

fn window_id(object_ref: &str) -> u64 {
    let hash = object_ref
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    hash & MAX_WINDOW_ID
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accessible(object_ref: &str, title: &str) -> AccessibleWindow {
        AccessibleWindow {
            object_ref: object_ref.to_string(),
            pid: Some(7),
            app_name: Some("Files".to_string()),
            title: Some(title.to_string()),
            active: false,
            minimized: false,
        }
    }

    #[test]
    fn switcher_rejects_unconfirmed_or_reused_targets() {
        use super::super::gnome_switch::active;
        let mut first = accessible("one", "Files");
        first.active = true;
        let mut list = listing(windows_from(vec![first, accessible("two", "Files")]), 0).unwrap();
        let target = list.windows[1].clone();
        assert_eq!(
            active(&list, &target).unwrap().window_id,
            list.windows[0].window_id
        );
        list.unanswered = 1;
        assert!(active(&list, &target).is_err());
        list.unanswered = 0;
        list.windows[1].focused = true;
        assert!(active(&list, &target).is_err());
        list.windows[0].focused = false;
        list.windows[1].hidden = true;
        assert!(active(&list, &target).is_err());
        list.windows[1].hidden = false;
        list.windows[1].pid = Some(8);
        assert!(active(&list, &target).is_err());
        list.windows.pop();
        assert!(active(&list, &target).is_err());
    }

    #[test]
    fn a_window_keeps_its_id_when_its_title_changes() {
        let before = windows_from(vec![accessible(":1.7/w/1", "Draft")]);
        let after = windows_from(vec![accessible(":1.7/w/1", "Saved")]);
        assert_eq!(before[0].window_id, after[0].window_id);
        assert!(before[0].window_id <= MAX_WINDOW_ID);
    }

    #[test]
    fn windows_with_the_same_title_have_different_ids() {
        let windows = windows_from(vec![
            accessible(":1.7/w/1", "Same"),
            accessible(":1.7/w/2", "Same"),
        ]);
        assert_ne!(windows[0].window_id, windows[1].window_id);
    }

    #[test]
    fn says_that_windows_are_missing_only_when_an_app_did_not_answer() {
        assert_eq!(unanswered_note(0), None);
        assert!(unanswered_note(2).unwrap().starts_with("2 running app"));
    }

    #[test]
    fn an_empty_list_is_an_error_when_apps_did_not_answer() {
        let error = listing(Vec::new(), 3).err().unwrap().to_string();
        assert!(error.starts_with("3 running app"), "{error}");
        assert!(listing(Vec::new(), 0).unwrap().windows.is_empty());
        let some = listing(windows_from(vec![accessible(":1.7/w/1", "Draft")]), 3).unwrap();
        assert_eq!((some.windows.len(), some.unanswered), (1, 3));
    }

    #[test]
    fn no_window_has_the_focus_when_two_say_they_do() {
        let active = |object_ref| AccessibleWindow {
            active: true,
            ..accessible(object_ref, "Active")
        };
        assert!(windows_from(vec![active(":1.7/w/1")])[0].focused);
        let windows = windows_from(vec![active(":1.7/w/1"), active(":1.8/w/1")]);
        assert!(windows.iter().all(|window| !window.focused));
    }

    #[test]
    fn serves_ubuntu_on_wayland_and_not_gnome_on_x11_or_plasma() {
        let desktop = |name: &str| [Some(name.to_string()), None, None];
        assert!(is_gnome_wayland(
            &desktop("ubuntu:GNOME"),
            Some("wayland"),
            Some("wayland-0")
        ));
        assert!(!is_gnome_wayland(&desktop("GNOME"), Some("x11"), None));
        assert!(!is_gnome_wayland(
            &desktop("KDE"),
            Some("wayland"),
            Some("wayland-0")
        ));
    }
}
