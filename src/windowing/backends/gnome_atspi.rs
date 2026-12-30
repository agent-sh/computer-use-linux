//! Windows on GNOME Wayland without the Shell extension. GNOME Shell answers
//! its window list only to its own programs, so the list and the focus come
//! from AT-SPI. This backend only reads. Activating a window goes through
//! Alt+Tab (`windowing::alt_tab`), when the user turned that on.

use crate::atspi_tree::{connect, list_app_windows_on, AccessibleWindow, AppWindows};
use crate::diagnostics::hydrate_session_bus_env;
use crate::remote_desktop::PortalKeyboardSession;
use crate::terminal::{drop_sessions_matched_by_order, enrich_terminal_windows};
use crate::windowing::alt_tab::{self, Dialog};
use crate::windowing::backends::gnome::GNOME_SHELL_EXTENSION_SERVICE;
use crate::windowing::registry::BackendProbe;
use crate::windowing::types::{WindowInfo, MAX_WINDOW_ID};
use anyhow::{bail, Context, Result};
use atspi_connection::AccessibilityConnection;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, MutexGuard};
use zbus::names::BusName;

pub const GNOME_ATSPI_BACKEND: &str = "gnome-atspi";
const GNOME_SHELL_SERVICE: &str = "org.gnome.Shell";
const SCREEN_SHIELD_SERVICE: &str = "org.gnome.Shell.ScreenShield";
const LOCK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);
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
        can_focus_apps: ok && alt_tab::enabled(),
        can_focus_windows: ok && alt_tab::enabled(),
        detail: match listed {
            Ok(listing) => format!(
                "AT-SPI listed {} windows; activating one {}",
                listing.windows.len(),
                if alt_tab::enabled() {
                    "sends Alt+Tab through the RemoteDesktop portal"
                } else {
                    "needs the GNOME Shell extension"
                }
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
    let listed = read_windows().await?;
    let mut windows = windows_from(listed.windows);
    enrich_terminal_windows(&mut windows);
    // window_id is a hash here, so its order says nothing.
    drop_sessions_matched_by_order(&mut windows);
    listing(windows, listed.unanswered)
}

async fn read_windows() -> Result<AppWindows> {
    Reader::open().await?.windows().await
}

/// The connections for reading the windows. A window switch reads them many
/// times, so it keeps one of these.
pub(crate) struct Reader {
    session: zbus::Connection,
    accessibility: AccessibilityConnection,
}

impl Reader {
    pub(crate) async fn open() -> Result<Self> {
        hydrate_session_bus_env();
        ensure_gnome_wayland()?;
        let session = zbus::Connection::session()
            .await
            .context("failed to connect to session bus")?;
        // Before the accessibility bus: with the extension it is not needed.
        shell_pid_without_extension(&session).await?;
        Ok(Self {
            session,
            accessibility: connect().await?,
        })
    }

    async fn windows(&self) -> Result<AppWindows> {
        let shell_pid = shell_pid_without_extension(&self.session).await?;
        list_app_windows_on(&self.accessibility, Some(shell_pid)).await
    }

    pub(crate) async fn read(&self) -> Result<DesktopRead> {
        let listed = self.windows().await?;
        let dialogs = listed
            .windows
            .iter()
            .filter_map(|window| {
                let dialog = if window.modal {
                    Dialog::Modal
                } else if window.dialog {
                    Dialog::MaybeModal
                } else {
                    return None;
                };
                Some((window_id(&window.object_ref), dialog))
            })
            .collect();
        let (active, inactive): (Vec<_>, Vec<_>) =
            listed.windows.iter().partition(|window| window.active);
        let ids = |windows: Vec<&AccessibleWindow>| -> Vec<u64> {
            windows
                .iter()
                .map(|window| window_id(&window.object_ref))
                .collect()
        };
        let (active, inactive) = (ids(active), ids(inactive));
        let keyboard = claims().keyboard.clone();
        let connected = match keyboard {
            Some(session) => session.is_open().await,
            None => false,
        };
        let focused = {
            let mut claims = claims();
            claims.note(inactive.into_iter(), connected);
            claims.focused(&active)
        };
        let windows = windows_from(listed.windows);
        Ok(DesktopRead {
            windows,
            focused,
            active,
            dialogs,
        })
    }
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
        format!("{apps} running app(s) did not answer AT-SPI, so their windows are not listed")
    })
}

/// The focused window. With Alt+Tab on this decides where input may go, so
/// what a window says about itself is not enough.
pub async fn focused_window() -> Result<Option<WindowInfo>> {
    let windows = if alt_tab::enabled() {
        Reader::open().await?.read().await?.into_windows()
    } else {
        list_windows().await?.windows
    };
    Ok(windows.into_iter().find(|window| window.focused))
}

/// Which windows to believe when they say they are active. A window that got
/// active while the desktop had no keyboard goes on saying so after it lost the
/// focus (seen with Qt). So only a window that was seen inactive with this
/// server's keyboard connected is believed: it got active later, with a
/// keyboard, and reports losing it.
#[derive(Default)]
struct Claims {
    keyboard: Option<PortalKeyboardSession>,
    believed: HashSet<u64>,
}

static CLAIMS: LazyLock<Mutex<Claims>> = LazyLock::new(Mutex::default);

impl Claims {
    /// `connected` is whether the keyboard stayed connected until now.
    fn note(&mut self, inactive: impl Iterator<Item = u64>, connected: bool) {
        if connected {
            self.believed.extend(inactive);
        } else {
            self.keyboard = None;
            self.believed.clear();
        }
    }

    /// The one window that has the focus for sure.
    fn focused(&self, active: &[u64]) -> Option<u64> {
        let mut believed = active.iter().filter(|id| self.believed.contains(id));
        let focused = believed.next()?;
        believed.next().is_none().then_some(*focused)
    }
}

fn claims() -> MutexGuard<'static, Claims> {
    CLAIMS.lock().unwrap_or_else(|error| error.into_inner())
}

/// Whether `session` is the keyboard that the claims are about.
pub(crate) fn knows_keyboard(session: &PortalKeyboardSession) -> bool {
    claims()
        .keyboard
        .as_ref()
        .is_some_and(|known| known.same_session(session))
}

/// Call once the keyboard of a new `session` is ready.
pub(crate) fn keyboard_connected(session: &PortalKeyboardSession) {
    *claims() = Claims {
        keyboard: Some(session.clone()),
        believed: HashSet::new(),
    };
}

/// One read of the desktop through AT-SPI.
pub(crate) struct DesktopRead {
    windows: Vec<WindowInfo>,
    /// The window that has the focus for sure.
    pub(crate) focused: Option<u64>,
    /// The windows that say they are active.
    pub(crate) active: Vec<u64>,
    pub(crate) dialogs: HashMap<u64, Dialog>,
}

impl DesktopRead {
    pub(crate) fn into_windows(self) -> Vec<WindowInfo> {
        let mut windows = self.windows;
        for window in &mut windows {
            window.focused = Some(window.window_id) == self.focused;
        }
        windows
    }
}

/// Alt+Tab on the lock screen switches nothing, and the keys would go to the
/// password field. No answer counts as locked. A session that GDM did not
/// start has no lock screen, and then nothing owns the name.
pub(crate) async fn screen_may_be_locked() -> bool {
    let asked = async {
        let connection = zbus::Connection::session().await.ok()?;
        let dbus = zbus::fdo::DBusProxy::new(&connection).await.ok()?;
        let name = BusName::try_from(SCREEN_SHIELD_SERVICE).ok()?;
        if !dbus.name_has_owner(name).await.ok()? {
            return Some(false);
        }
        let reply = connection
            .call_method(
                Some(SCREEN_SHIELD_SERVICE),
                "/org/gnome/ScreenSaver",
                Some("org.gnome.ScreenSaver"),
                "GetActive",
                &(),
            )
            .await
            .ok()?;
        reply.body().deserialize::<bool>().ok()
    };
    tokio::time::timeout(LOCK_TIMEOUT, asked)
        .await
        .ok()
        .flatten()
        .unwrap_or(true)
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
            modal: false,
            dialog: false,
        }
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
    fn only_a_window_that_was_seen_inactive_with_the_keyboard_has_the_focus() {
        let mut claims = Claims::default();
        claims.note([2, 3].into_iter(), true);
        assert_eq!(claims.focused(&[1]), None, "1 may have lost it unnoticed");
        assert_eq!(claims.focused(&[1, 2]), Some(2));
        assert_eq!(claims.focused(&[2, 3]), None, "one of them is late");
        claims.note([1].into_iter(), true);
        assert_eq!(claims.focused(&[1]), Some(1));
    }

    #[test]
    fn no_window_is_believed_without_the_keyboard_of_this_server() {
        let mut claims = Claims::default();
        claims.note([1].into_iter(), false);
        assert_eq!(claims.focused(&[1]), None);
        claims.note([1].into_iter(), true);
        claims.note([2].into_iter(), false);
        assert_eq!(claims.focused(&[1]), None, "it was disconnected since");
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
