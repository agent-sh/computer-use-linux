//! Window focus on GNOME Wayland without the Shell extension: the key presses
//! that `windowing::alt_tab` asks for, sent through the portal keyboard.

use super::ComputerUseLinux;
use crate::own_keys::{self, OwnKeys};
use crate::remote_desktop::{
    introduce_keyboard, press_switch_chord, InputOperationGuard, PortalKey,
};
use crate::windowing::alt_tab::{Dialog, Switch, Switcher};
use crate::windowing::backends::gnome_atspi;
use crate::windowing::target::focus_window_target_with;
use crate::windows::{WindowFocusResult, WindowInfo, WindowTarget};
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::OwnedMutexGuard;
use tokio::time::Duration;
use xkeysym::key as xkey;

/// The key above Tab, by position: GNOME Shell binds it so on every layout.
const KEY_ABOVE_TAB: PortalKey = PortalKey::Keycode(41);

/// Between two reads while Alt is down.
const READ_PAUSE: Duration = Duration::from_millis(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InputLock {
    /// The caller has it for the input that follows.
    Held,
    /// Taken when keys are needed, so other backends never wait for it.
    Take,
}

struct PortalSwitcher<'a> {
    server: &'a ComputerUseLinux,
    lock: InputLock,
    input_guard: Mutex<Option<OwnedMutexGuard<()>>>,
    reader: tokio::sync::OnceCell<gnome_atspi::Reader>,
    /// Set once the keyboard is ready.
    keys: OnceLock<Arc<tokio::sync::Mutex<OwnKeys>>>,
    dialogs: Mutex<HashMap<u64, Dialog>>,
    active: Mutex<Vec<u64>>,
    /// A window says it is active and is not believed.
    doubt: AtomicBool,
}

impl ComputerUseLinux {
    /// Waits for other input to end, including the release of the keys of a
    /// window switch whose call was cancelled.
    pub(super) async fn lock_input(&self) -> OwnedMutexGuard<()> {
        let guard = Arc::clone(&self.input_operation_lock).lock_owned().await;
        drop(self.window_switch_lock.lock().await);
        guard
    }

    /// Focuses `target`, with key presses where nothing else can. Boxed, since
    /// rustc cannot prove the callers' futures Send through the `Switcher` ones.
    pub(super) fn focus_window<'a>(
        &'a self,
        target: &'a WindowTarget,
        lock: InputLock,
    ) -> Pin<Box<dyn Future<Output = Result<WindowFocusResult>> + Send + 'a>> {
        Box::pin(async move {
            let switcher = PortalSwitcher {
                server: self,
                lock,
                input_guard: Mutex::new(None),
                reader: tokio::sync::OnceCell::new(),
                keys: OnceLock::new(),
                dialogs: Mutex::default(),
                active: Mutex::default(),
                doubt: AtomicBool::new(false),
            };
            focus_window_target_with(target, Some(&switcher)).await
        })
    }
}

impl Switcher for PortalSwitcher<'_> {
    async fn prepare(&self) -> Result<()> {
        if self.lock == InputLock::Take {
            let guard = self.server.lock_input().await;
            *self
                .input_guard
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = Some(guard);
        }
        if let Some(reason) = locked().await {
            bail!("No keys were sent to switch windows: {reason}.");
        }
        let session = self.session().await?;
        own_keys::quiet().await?;
        if !gnome_atspi::knows_keyboard(&session) {
            // Its key would pass for the user's when it came with the first
            // chord.
            let guard = Arc::clone(&self.server.window_switch_lock)
                .lock_owned()
                .await;
            introduce_keyboard(&session, InputOperationGuard::new(guard))
                .await
                .inspect_err(|_| self.server.clear_portal_keyboard_session(&session))?;
            gnome_atspi::keyboard_connected(&session);
        }
        let keys = Arc::new(tokio::sync::Mutex::new(OwnKeys::new().await));
        tokio::spawn(OwnKeys::watch(Arc::downgrade(&keys)));
        self.keys.get_or_init(|| keys);
        Ok(())
    }

    async fn refusal(&self) -> Option<String> {
        if let Some(reason) = locked().await {
            return Some(reason);
        }
        self.keys.get()?.lock().await.refusal().await
    }

    async fn send(&self, switch: Switch) -> Result<()> {
        let session = self.session().await?;
        let (key, presses) = match switch {
            Switch::Apps(presses) => (PortalKey::Keysym(xkey::Tab as i32), presses),
            Switch::WindowsOfApp(presses) => (KEY_ABOVE_TAB, presses),
        };
        let guard = Arc::clone(&self.server.window_switch_lock)
            .lock_owned()
            .await;
        let mut keys = self.keys.get().context("not prepared")?.lock().await;
        keys.start_chord();
        let chord = press_switch_chord(
            &session,
            PortalKey::Keysym(xkey::Alt_L as i32),
            key,
            presses,
            &mut *keys,
            InputOperationGuard::new(guard),
        );
        tokio::pin!(chord);
        // The switcher takes the focus while it is open, and a window that had
        // it reports so. Then it is believed again.
        loop {
            tokio::select! {
                sent = &mut chord => {
                    return sent
                        .inspect_err(|_| self.server.clear_portal_keyboard_session(&session));
                }
                _ = self.read_and_pause(), if self.doubt.load(Ordering::Relaxed) => {}
            }
        }
    }

    async fn windows(&self) -> Result<Vec<WindowInfo>> {
        let mut read = self.reader().await?.read().await?;
        self.doubt.store(
            read.focused.is_none() && !read.active.is_empty(),
            Ordering::Relaxed,
        );
        *self
            .active
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = std::mem::take(&mut read.active);
        *self
            .dialogs
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = std::mem::take(&mut read.dialogs);
        Ok(read.into_windows())
    }

    fn says_active(&self, window_id: u64) -> bool {
        self.active
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .contains(&window_id)
    }

    fn dialog(&self, window_id: u64) -> Option<Dialog> {
        self.dialogs
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&window_id)
            .copied()
    }
}

async fn locked() -> Option<String> {
    gnome_atspi::screen_may_be_locked().await.then(|| {
        "the screen is locked, or GNOME does not say whether it is, so ask the user to unlock it"
            .to_string()
    })
}

impl PortalSwitcher<'_> {
    async fn reader(&self) -> Result<&gnome_atspi::Reader> {
        self.reader.get_or_try_init(gnome_atspi::Reader::open).await
    }

    async fn read_and_pause(&self) {
        if let Ok(reader) = self.reader().await {
            let _ = reader.read().await;
        }
        tokio::time::sleep(READ_PAUSE).await;
    }

    async fn session(&self) -> Result<crate::remote_desktop::PortalKeyboardSession> {
        self.server
            .ensure_portal_keyboard_session()
            .await
            .context("Alt+Tab needs the RemoteDesktop portal keyboard")?
            .context("Alt+Tab needs the RemoteDesktop portal keyboard, which is turned off here")
    }
}
