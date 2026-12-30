//! Activates a window the way a person does: Alt+Tab between applications and
//! Alt+(key above Tab) between the windows of one. GNOME Shell offers other
//! programs no call for it. Every chord is sent whole, so Alt is never down
//! while the windows are read, and only a fresh read tells where it ended.

use crate::windowing::types::WindowInfo;
use anyhow::{bail, Result};
use std::future::Future;
use tokio::time::{sleep, Duration, Instant};

/// Off unless the user asks for it: it raises other windows on the way and
/// holds Alt.
pub(crate) fn enabled() -> bool {
    std::env::var("COMPUTER_USE_LINUX_GNOME_ALT_TAB").as_deref() == Ok("1")
}

/// How long a window may take to report the focus after a chord.
const FOCUS_TIMEOUT: Duration = Duration::from_millis(1000);
const FOCUS_POLL: Duration = Duration::from_millis(50);
/// Apps that AT-SPI does not list take a place in the switcher too.
const UNLISTED_APPS: usize = 4;
const MAX_CHORDS: usize = 24;
/// An app that hangs makes every read slow, and the windows keep moving in
/// front of the user meanwhile.
const SWITCH_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Switch {
    /// Alt held for this many presses of Tab.
    Apps(usize),
    /// Alt held for this many presses of the key above Tab.
    WindowsOfApp(usize),
}

/// A window of the app that is a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dialog {
    Modal,
    /// The app does not say.
    MaybeModal,
}

pub(crate) trait Switcher: Sync {
    /// Gets the keyboard ready, asking the user for permission if needed.
    fn prepare(&self) -> impl Future<Output = Result<()>> + Send;
    /// Why keys must not be sent now, such as a user who is typing: with the
    /// switcher open, a letter meant for an app can close one instead.
    fn refusal(&self) -> impl Future<Output = Option<String>> + Send;
    fn send(&self, switch: Switch) -> impl Future<Output = Result<()>> + Send;
    fn windows(&self) -> impl Future<Output = Result<Vec<WindowInfo>>> + Send;
    /// Whether the last read showed this window as active, believed or not.
    fn says_active(&self, window_id: u64) -> bool;
    /// Whether the last read showed this window as a dialog.
    fn dialog(&self, window_id: u64) -> Option<Dialog>;
}

/// Leaves `target` as the one focused window, or says which window has the
/// focus instead.
pub(crate) async fn activate<S: Switcher>(switcher: &S, target: &WindowInfo) -> Result<()> {
    let windows = switcher.windows().await?;
    if focused_id(&windows) == Some(target.window_id) {
        return Ok(());
    }
    switcher.prepare().await?;
    let mut walk = Walk {
        switcher,
        target,
        focused: None,
        // Windows of one app can take two passes: among them, then among all.
        chords_left: (2 * windows.len() + UNLISTED_APPS).min(MAX_CHORDS),
        sent: false,
        dialog: None,
        deadline: Instant::now() + SWITCH_TIMEOUT,
    };
    // A permission dialog takes the focus and gives it back when it closes.
    walk.focused = walk.focus_after(None).await?;
    if walk.at_target() || walk.at_app_of_target() && walk.windows_of_app().await? {
        return Ok(());
    }
    // The switcher starts at the app used before the focused one, and each
    // chord puts the app it picks first, so one more Tab each time passes
    // every app once. Without a focused window the first app has not been
    // seen, and one Tab twice comes back to it.
    if walk.focused.is_none() {
        if walk.apps(1).await? == Step::Arrived {
            return Ok(());
        }
        // Still none: the last two apps may be unlisted, and one Tab would go
        // back and forth between them. Or the keys go to GNOME itself, where
        // the key above Tab would write into a text field, and where a key
        // that the input method sends back looks like the user's.
        if walk.focused.is_none()
            && switcher.refusal().await.is_none()
            && walk.apps(2).await? == Step::Arrived
        {
            return Ok(());
        }
        if walk.focused.is_none() {
            bail!(
                "No window reported the focus after Alt+Tab. Either something of GNOME is open (the overview, a panel menu, or a dialog such as Run), or the apps in front do not expose accessibility. No more keys were sent, and {} was not activated. Take a screenshot to see which: close what GNOME has open, or bring another app to the front, and try again.",
                describe(target)
            );
        }
    }
    let mut passed: Vec<u64> = walk.focused.iter().map(|w| w.window_id).collect();
    for tabs in 1.. {
        // A window seen before means that a Tab got lost. The rest of the
        // order has not changed, so the same chord goes on from there.
        for _ in 0..2 {
            match walk.apps(tabs).await? {
                Step::Arrived => return Ok(()),
                Step::Moved => {}
                Step::Stayed => bail!(walk.stuck().await),
            }
            match focused_id(walk.focused.as_slice()) {
                Some(id) if passed.contains(&id) => {}
                Some(id) => {
                    passed.push(id);
                    break;
                }
                None => break,
            }
        }
    }
    bail!(walk.missed().await)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Arrived,
    Moved,
    /// The same window has the focus: the switcher came round, or the keys
    /// switch nothing here.
    Stayed,
}

struct Walk<'a, S> {
    switcher: &'a S,
    target: &'a WindowInfo,
    /// The window that had the focus at the last read, when exactly one did.
    focused: Option<WindowInfo>,
    chords_left: usize,
    sent: bool,
    /// A dialog of the target's app that took the focus on the way.
    dialog: Option<WindowInfo>,
    deadline: Instant,
}

impl<S: Switcher> Walk<'_, S> {
    fn at_target(&self) -> bool {
        self.focused
            .as_ref()
            .is_some_and(|window| window.window_id == self.target.window_id)
    }

    /// GNOME Shell groups windows by application, which can run several
    /// processes.
    fn at_app_of_target(&self) -> bool {
        self.focused.as_ref().is_some_and(|window| {
            window.pid.is_some() && window.pid == self.target.pid
                || window.app_id.is_some() && window.app_id == self.target.app_id
        })
    }

    async fn apps(&mut self, tabs: usize) -> Result<Step> {
        let step = self.chord(Switch::Apps(tabs)).await?;
        if step == Step::Moved && self.at_app_of_target() && self.windows_of_app().await? {
            return Ok(Step::Arrived);
        }
        Ok(step)
    }

    /// Passes the windows of the focused app. True when it ends at the target.
    async fn windows_of_app(&mut self) -> Result<bool> {
        // GNOME can take programs with the same `app_id`, such as "python3",
        // for several apps, and then the dialog of one does not block another.
        let kind = self
            .focused
            .as_ref()
            .filter(|window| window.pid.is_some() && window.pid == self.target.pid)
            .and_then(|window| self.switcher.dialog(window.window_id));
        if kind.is_some() {
            // Coming back to it means that it keeps the focus from the target.
            let again = focused_id(self.dialog.as_slice()) == focused_id(self.focused.as_slice());
            self.dialog = self.focused.clone();
            if again {
                bail!(self.stuck().await);
            }
        }
        let mut unseen = false;
        for presses in 1.. {
            match self.chord(Switch::WindowsOfApp(presses)).await? {
                Step::Arrived => return Ok(true),
                Step::Moved if self.at_app_of_target() => unseen = false,
                // A window of the app that AT-SPI does not list, once.
                Step::Moved if self.focused.is_none() && !unseen => unseen = true,
                Step::Moved | Step::Stayed => break,
            }
        }
        // Alt+Tab offers the window under a modal dialog, and the dialog gets
        // the focus. Beside another dialog the target may still be reached:
        // GNOME can take the windows of one process for several apps.
        if kind == Some(Dialog::Modal) {
            bail!(self.stuck().await);
        }
        Ok(false)
    }

    async fn chord(&mut self, switch: Switch) -> Result<Step> {
        let step = self.send(switch).await?;
        if step != Step::Moved || self.focused.is_some() || !self.target_says_active() {
            return Ok(step);
        }
        // The target says it is active and is not believed, so this may be an
        // unlisted app. Leave and come back: when the target had the focus, it
        // now reports losing it and getting it.
        if self.send(Switch::Apps(1)).await? == Step::Arrived {
            return Ok(Step::Arrived);
        }
        self.send(Switch::Apps(1)).await
    }

    fn target_says_active(&self) -> bool {
        self.switcher.says_active(self.target.window_id)
    }

    async fn send(&mut self, switch: Switch) -> Result<Step> {
        let now = focused_window(self.switcher.windows().await?);
        if let (Some(now), Some(before)) = (&now, &self.focused) {
            if now.window_id != before.window_id {
                bail!(
                    "The focus moved to {} by itself, so the user or an app took it. No {}keys were sent, and {} was not activated. If it is still needed, try again.",
                    describe(now),
                    if self.sent { "more " } else { "" },
                    describe(self.target)
                );
            }
        }
        self.focused = now;
        if self.at_target() {
            return Ok(Step::Arrived);
        }
        if self.chords_left == 0 || Instant::now() >= self.deadline {
            bail!(self.missed().await);
        }
        if let Some(reason) = self.switcher.refusal().await {
            bail!(self.refused(&reason).await);
        }
        self.chords_left -= 1;
        self.sent = true;
        self.switcher.send(switch).await?;
        let before = self.focused.as_ref().map(|window| window.window_id);
        self.focused = self.focus_after(before).await?;
        Ok(if self.at_target() {
            Step::Arrived
        } else if before.is_some() && focused_id(self.focused.as_slice()) == before {
            Step::Stayed
        } else {
            Step::Moved
        })
    }

    /// The focused window once it is another than `before`, or what the last
    /// read says when that does not happen in time.
    async fn focus_after(&self, before: Option<u64>) -> Result<Option<WindowInfo>> {
        let deadline = self.deadline.min(Instant::now() + FOCUS_TIMEOUT);
        loop {
            let late = Instant::now() >= deadline;
            let focused = focused_window(self.switcher.windows().await?);
            let moved = focused
                .as_ref()
                .is_some_and(|window| Some(window.window_id) != before);
            if moved || late {
                return Ok(focused);
            }
            sleep(FOCUS_POLL).await;
        }
    }

    async fn active_now(&self) -> String {
        let windows = self.switcher.windows().await.unwrap_or_default();
        let active: Vec<_> = windows
            .iter()
            .filter(|window| window.focused)
            .map(describe)
            .collect();
        match active.as_slice() {
            [] => "no window reports the focus now".to_string(),
            [window] => format!("{window} is active now"),
            several => format!("several windows report the focus: {}", several.join(", ")),
        }
    }

    async fn refused(&self, reason: &str) -> String {
        format!(
            "No {}keys were sent to switch windows: {reason}. {} was not activated; {}.",
            if self.sent { "more " } else { "" },
            describe(self.target),
            self.active_now().await
        )
    }

    /// Why the keys did not move the focus to the target.
    async fn stuck(&self) -> String {
        match self.switcher.refusal().await {
            // It cut the last chord short.
            Some(reason) => self.refused(&reason).await,
            None => self.missed().await,
        }
    }

    async fn missed(&self) -> String {
        if let Some(dialog) = &self.dialog {
            return format!(
                "{} was not activated: the dialog {} of the same app takes the focus. Answer or close the dialog first; {}.",
                describe(self.target),
                describe(dialog),
                self.active_now().await
            );
        }
        format!(
            "Alt+Tab did not reach {}{}; {}. If list_windows still shows it, try again once: a busy desktop can miss a key. If that fails too, it may be on another workspace that Alt+Tab leaves out, or the shortcut may be changed or taken by the focused app.",
            describe(self.target),
            if Instant::now() >= self.deadline {
                format!(" in {} s", SWITCH_TIMEOUT.as_secs())
            } else {
                String::new()
            },
            self.active_now().await
        )
    }
}

fn describe(window: &WindowInfo) -> String {
    format!(
        "window_id {} {:?}",
        window.window_id,
        window.title.as_deref().unwrap_or_default()
    )
}

/// The one window that reports the focus. With several, which one receives
/// the keys is unknown.
pub(crate) fn focused_window(windows: Vec<WindowInfo>) -> Option<WindowInfo> {
    let mut focused = windows.into_iter().filter(|window| window.focused);
    let window = focused.next()?;
    focused.next().is_none().then_some(window)
}

fn focused_id(windows: &[WindowInfo]) -> Option<u64> {
    let mut focused = windows.iter().filter(|window| window.focused);
    let window = focused.next()?;
    focused.next().is_none().then_some(window.window_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// GNOME Shell's switcher over windows in the order they were last used.
    #[derive(Default)]
    struct Desktop {
        used: Mutex<Vec<WindowInfo>>,
        /// Alt+Tab goes through windows, as Ubuntu sets it, not apps.
        switches_windows: bool,
        /// No window has the focus until something is activated.
        unfocused: Mutex<bool>,
        ignores_keys: bool,
        also_active: Option<u64>,
        /// The user clicks this window after the first chord.
        user_picks: Mutex<Option<u64>>,
        user_types_after: Option<usize>,
        /// This window closes with the first chord.
        closes: Option<u64>,
        /// AT-SPI does not list this one window of an app it knows.
        unlisted: Option<u64>,
        /// A modal dialog, and the window under it, which the switcher offers.
        modal: Option<(u64, u64)>,
        /// Says that it is active and is not believed until it loses the focus.
        doubted: Mutex<Option<u64>>,
        /// The user's input stops a chord on its way, before it switches.
        stops_in_chord: bool,
        /// GNOME takes each process for an app, whatever name AT-SPI gives it.
        apps_are_processes: bool,
        /// A dialog that the app does not call modal.
        other_dialog: Option<u64>,
        read_takes: Duration,
        /// GNOME Shell misses one Tab of this chord, counted from 1.
        loses_a_tab_in: Option<usize>,
        chords: Mutex<usize>,
    }

    /// An app that AT-SPI does not list.
    const UNLISTED: &str = "unlisted";

    fn window(id: u64, app: &str, title: &str) -> WindowInfo {
        WindowInfo {
            window_id: id,
            title: Some(title.to_string()),
            app_id: Some(app.to_string()),
            wm_class: None,
            pid: Some(id as u32 / 10),
            bounds: None,
            workspace: None,
            focused: false,
            hidden: false,
            client_type: None,
            backend: "test".to_string(),
            terminal: None,
        }
    }

    fn desktop(used: Vec<WindowInfo>) -> Desktop {
        Desktop {
            used: Mutex::new(used),
            ..Default::default()
        }
    }

    impl Desktop {
        fn focused(&self) -> u64 {
            self.used.lock().unwrap()[0].window_id
        }

        fn chords(&self) -> usize {
            *self.chords.lock().unwrap()
        }

        fn raise(&self, id: u64) {
            let mut used = self.used.lock().unwrap();
            let index = used.iter().position(|w| w.window_id == id).unwrap();
            let raised = used.remove(index);
            used.insert(0, raised);
        }

        fn app(&self, window: &WindowInfo) -> (Option<String>, Option<u32>) {
            if self.apps_are_processes {
                return (None, window.pid);
            }
            (window.app_id.clone(), None)
        }

        /// The windows Alt+Tab offers: all of them, or the last one of each app.
        fn offered(&self) -> Vec<WindowInfo> {
            let mut apps = Vec::new();
            let mut offered = self.used.lock().unwrap().clone();
            self.without_dialog(&mut offered);
            offered.retain(|w| {
                let first = !apps.contains(&self.app(w));
                apps.push(self.app(w));
                self.switches_windows || first
            });
            offered
        }

        /// The window under a dialog stands in the dialog's place.
        fn without_dialog(&self, windows: &mut Vec<WindowInfo>) {
            let Some((dialog, parent)) = self.modal else {
                return;
            };
            let under = windows.iter().position(|w| w.window_id == parent).unwrap();
            let under = windows.remove(under);
            for w in windows {
                if w.window_id == dialog {
                    *w = under.clone();
                }
            }
        }

        fn same_app(&self) -> Vec<WindowInfo> {
            let mut windows = self.used.lock().unwrap().clone();
            let app = self.app(&windows[0]);
            self.without_dialog(&mut windows);
            windows.retain(|w| self.app(w) == app);
            windows
        }
    }

    impl Switcher for Desktop {
        async fn prepare(&self) -> Result<()> {
            Ok(())
        }

        async fn refusal(&self) -> Option<String> {
            (self.stops_in_chord && self.chords() > 0
                || self
                    .user_types_after
                    .is_some_and(|chords| self.chords() >= chords))
            .then(|| "the user is typing".to_string())
        }

        async fn send(&self, switch: Switch) -> Result<()> {
            *self.chords.lock().unwrap() += 1;
            let above_tab = matches!(switch, Switch::WindowsOfApp(_));
            assert!(
                !(above_tab && *self.unfocused.lock().unwrap()),
                "GNOME may write this key into a text field"
            );
            if self.ignores_keys || self.stops_in_chord {
                return Ok(());
            }
            if let Some(id) = self.closes {
                self.used.lock().unwrap().retain(|w| w.window_id != id);
            }
            let (windows, presses) = match switch {
                Switch::Apps(tabs) if self.loses_a_tab_in == Some(self.chords()) => {
                    (self.offered(), tabs - 1)
                }
                Switch::Apps(tabs) => (self.offered(), tabs),
                Switch::WindowsOfApp(presses) => (self.same_app(), presses),
            };
            *self.unfocused.lock().unwrap() = false;
            let left = self.focused();
            let picked = windows[presses % windows.len()].window_id;
            self.raise(picked);
            if let Some((dialog, _)) = self.modal.filter(|(_, parent)| *parent == picked) {
                self.raise(dialog);
            }
            // The switcher took the focus from it.
            self.doubted.lock().unwrap().take_if(|id| *id == left);
            Ok(())
        }

        fn dialog(&self, window_id: u64) -> Option<Dialog> {
            if self.other_dialog == Some(window_id) {
                return Some(Dialog::MaybeModal);
            }
            self.modal
                .is_some_and(|(dialog, _)| dialog == window_id)
                .then_some(Dialog::Modal)
        }

        fn says_active(&self, window_id: u64) -> bool {
            *self.doubted.lock().unwrap() == Some(window_id)
        }

        async fn windows(&self) -> Result<Vec<WindowInfo>> {
            sleep(self.read_takes).await;
            let unfocused = *self.unfocused.lock().unwrap();
            let focused = self.focused();
            let mut listed = self.used.lock().unwrap().clone();
            listed.retain(|w| {
                w.app_id.as_deref() != Some(UNLISTED) && Some(w.window_id) != self.unlisted
            });
            for w in &mut listed {
                w.focused =
                    !unfocused && w.window_id == focused || Some(w.window_id) == self.also_active;
            }
            if let Some(id) = *self.doubted.lock().unwrap() {
                for w in &mut listed {
                    w.focused &= w.window_id != id;
                }
            }
            // The user acts after this read.
            if self.chords() > 0 {
                if let Some(id) = self.user_picks.lock().unwrap().take() {
                    self.raise(id);
                }
            }
            Ok(listed)
        }
    }

    fn four_apps() -> Vec<WindowInfo> {
        vec![
            window(10, "a", "A"),
            window(20, "b", "B"),
            window(30, "c", "C"),
            window(40, "d", "D"),
        ]
    }

    async fn refused(desktop: &Desktop, target: &WindowInfo) -> String {
        activate(desktop, target).await.unwrap_err().to_string()
    }

    #[tokio::test(start_paused = true)]
    async fn a_window_that_has_the_focus_gets_no_keys() {
        let desktop = desktop(four_apps());
        activate(&desktop, &window(10, "a", "A")).await.unwrap();
        assert_eq!(desktop.chords(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_that_only_says_it_is_active_is_left_and_reached_again() {
        let desktop = desktop(four_apps());
        *desktop.doubted.lock().unwrap() = Some(10);
        activate(&desktop, &window(10, "a", "A")).await.unwrap();
        assert_eq!(desktop.focused(), 10);
        assert_eq!(desktop.chords(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn the_only_window_is_confirmed_by_opening_the_switcher() {
        let desktop = desktop(vec![window(10, "a", "A")]);
        *desktop.doubted.lock().unwrap() = Some(10);
        activate(&desktop, &window(10, "a", "A")).await.unwrap();
        assert_eq!(desktop.chords(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn reaches_the_least_recently_used_app() {
        let desktop = desktop(four_apps());
        activate(&desktop, &window(40, "d", "D")).await.unwrap();
        assert_eq!(desktop.focused(), 40);
    }

    #[tokio::test(start_paused = true)]
    async fn reaches_the_last_app_when_the_shell_misses_a_tab() {
        let mut desktop = desktop(four_apps());
        desktop.loses_a_tab_in = Some(3);
        activate(&desktop, &window(40, "d", "D")).await.unwrap();
        assert_eq!(desktop.focused(), 40);
    }

    #[tokio::test(start_paused = true)]
    async fn reaches_the_one_of_two_windows_with_the_same_title_that_was_asked_for() {
        let mut windows = four_apps();
        windows.push(window(31, "c", "C"));
        let desktop = desktop(windows);
        activate(&desktop, &window(31, "c", "C")).await.unwrap();
        assert_eq!(desktop.focused(), 31);
    }

    #[tokio::test(start_paused = true)]
    async fn reaches_another_window_of_the_focused_app() {
        let desktop = desktop(vec![
            window(10, "a", "One"),
            window(11, "a", "Two"),
            window(12, "a", "Three"),
        ]);
        activate(&desktop, &window(12, "a", "Three")).await.unwrap();
        assert_eq!(desktop.focused(), 12);
    }

    #[tokio::test(start_paused = true)]
    async fn reaches_a_window_that_another_process_of_the_same_app_owns() {
        let mut windows = four_apps();
        windows.push(window(50, "b", "B in its own process"));
        let desktop = desktop(windows);
        activate(&desktop, &window(50, "b", "")).await.unwrap();
        assert_eq!(desktop.focused(), 50);
    }

    #[tokio::test(start_paused = true)]
    async fn reaches_the_last_window_when_alt_tab_goes_through_windows() {
        let mut desktop = desktop(vec![
            window(10, "a", "A"),
            window(20, "b", "B"),
            window(30, "c", "C"),
            window(21, "b", "B"),
            window(11, "a", "A"),
            window(40, "d", "D"),
        ]);
        desktop.switches_windows = true;
        activate(&desktop, &window(40, "d", "D")).await.unwrap();
        assert_eq!(desktop.focused(), 40);
    }

    #[tokio::test(start_paused = true)]
    async fn passes_an_app_that_reports_no_focus() {
        let mut windows = four_apps();
        windows[1] = window(20, UNLISTED, "Game");
        let desktop = desktop(windows);
        activate(&desktop, &window(40, "d", "D")).await.unwrap();
        assert_eq!(desktop.focused(), 40);
    }

    #[tokio::test(start_paused = true)]
    async fn passes_a_window_of_the_same_app_that_reports_no_focus() {
        let mut desktop = desktop(vec![
            window(10, "a", "One"),
            window(12, "a", "Unlisted"),
            window(11, "a", "Two"),
        ]);
        desktop.unlisted = Some(12);
        activate(&desktop, &window(11, "a", "Two")).await.unwrap();
        assert_eq!(desktop.focused(), 11);
    }

    #[tokio::test(start_paused = true)]
    async fn reaches_the_first_app_of_the_switcher_when_no_window_has_the_focus() {
        let desktop = desktop(four_apps());
        *desktop.unfocused.lock().unwrap() = true;
        activate(&desktop, &window(10, "a", "A")).await.unwrap();
        assert_eq!(desktop.focused(), 10);
    }

    #[tokio::test(start_paused = true)]
    async fn stops_after_two_chords_when_gnome_itself_has_the_focus() {
        let mut desktop = desktop(four_apps());
        *desktop.unfocused.lock().unwrap() = true;
        desktop.ignores_keys = true;
        let error = refused(&desktop, &window(20, "b", "B")).await;
        assert!(error.contains("something of GNOME is open"), "{error}");
        assert!(error.contains("do not expose accessibility"), "{error}");
        assert_eq!(desktop.chords(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn does_not_blame_the_user_when_gnome_itself_has_the_focus() {
        // In a text field of GNOME the input method sends the keys back.
        let mut desktop = desktop(four_apps());
        *desktop.unfocused.lock().unwrap() = true;
        desktop.stops_in_chord = true;
        let error = refused(&desktop, &window(20, "b", "B")).await;
        assert!(error.contains("something of GNOME is open"), "{error}");
        assert_eq!(desktop.chords(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn passes_two_apps_in_front_that_report_no_focus() {
        let mut windows = vec![window(80, UNLISTED, "Game"), window(90, UNLISTED, "Chat")];
        windows.extend(four_apps());
        let mut desktop = desktop(windows);
        desktop.switches_windows = true;
        activate(&desktop, &window(40, "d", "D")).await.unwrap();
        assert_eq!(desktop.focused(), 40);
    }

    #[tokio::test(start_paused = true)]
    async fn names_the_active_window_when_the_switcher_never_offers_the_target() {
        let desktop = desktop(four_apps());
        let error = refused(&desktop, &window(90, "z", "Elsewhere")).await;
        assert!(error.contains("did not reach window_id 90"), "{error}");
        let active = format!("window_id {} ", desktop.focused());
        assert!(error.contains(&active), "{error}");
        assert!(error.contains("another workspace"), "{error}");
        assert!(error.contains("try again"), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn stops_after_one_chord_when_the_keys_switch_nothing() {
        let mut desktop = desktop(four_apps());
        desktop.ignores_keys = true;
        let error = refused(&desktop, &window(30, "c", "C")).await;
        assert!(error.contains("window_id 10 "), "{error}");
        assert_eq!(desktop.chords(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn gives_up_after_a_bounded_number_of_chords() {
        let mut windows = vec![window(5, "a", "A")];
        windows.extend((1..60).map(|n| window(n * 10, UNLISTED, "Game")));
        let mut desktop = desktop(windows);
        desktop.switches_windows = true;
        let error = refused(&desktop, &window(9000, "z", "Z")).await;
        assert!(desktop.chords() <= MAX_CHORDS);
        assert!(error.contains("no window reports the focus"), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn says_which_window_is_active_when_the_target_closes_on_the_way() {
        let mut desktop = desktop(four_apps());
        desktop.closes = Some(40);
        let error = refused(&desktop, &window(40, "d", "D")).await;
        let active = format!("window_id {} ", desktop.focused());
        assert!(error.contains(&active), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn stops_when_the_user_moves_the_focus() {
        let desktop = desktop(four_apps());
        *desktop.user_picks.lock().unwrap() = Some(30);
        let error = refused(&desktop, &window(40, "d", "D")).await;
        assert!(error.contains("window_id 30 "), "{error}");
        assert_eq!(desktop.focused(), 30, "the user's window keeps the focus");
    }

    #[tokio::test(start_paused = true)]
    async fn sends_nothing_while_the_user_types() {
        let mut desktop = desktop(four_apps());
        desktop.user_types_after = Some(0);
        let error = refused(&desktop, &window(20, "b", "B")).await;
        assert!(error.contains("No keys were sent"), "{error}");
        assert!(error.contains("the user is typing"), "{error}");
        assert_eq!(desktop.chords(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn stops_between_chords_when_the_user_starts_typing() {
        let mut desktop = desktop(four_apps());
        desktop.user_types_after = Some(1);
        let error = refused(&desktop, &window(40, "d", "D")).await;
        assert!(
            error.contains("window_id 20 "),
            "names what is active: {error}"
        );
        assert!(error.contains("No more keys were sent"), "{error}");
        assert_eq!(desktop.chords(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn gives_up_in_time_when_reads_are_slow() {
        let mut windows = vec![window(5, "a", "A")];
        windows.extend((1..20).map(|n| window(n * 10, UNLISTED, "Game")));
        let mut desktop = desktop(windows);
        desktop.switches_windows = true;
        desktop.read_takes = Duration::from_millis(1500);
        let started = Instant::now();
        let error = refused(&desktop, &window(9000, "z", "Z")).await;
        // One read before the clock starts, and at most three after it ends.
        assert!(started.elapsed() <= SWITCH_TIMEOUT + Duration::from_millis(4 * 1500));
        assert!(error.contains("in 20 s"), "{error}");
        assert!(error.contains("no window reports the focus"), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn stops_at_the_modal_dialog_that_takes_the_focus_of_the_target() {
        let mut windows = four_apps();
        windows.insert(2, window(21, "b", "Save changes?"));
        let mut desktop = desktop(windows);
        desktop.modal = Some((21, 20));
        let error = refused(&desktop, &window(20, "b", "B")).await;
        assert!(error.contains("the dialog window_id 21 "), "{error}");
        assert_eq!(desktop.focused(), 21, "no other app comes to the front");
    }

    /// Two Python programs, for AT-SPI both "python3", and one has a dialog.
    fn two_programs_with_one_name() -> Desktop {
        let mut desktop = desktop(vec![
            window(10, "a", "A"),
            window(51, "python3", "Save changes?"),
            window(50, "python3", "Under it"),
            window(20, "python3", "Sheet"),
        ]);
        desktop.apps_are_processes = true;
        desktop.modal = Some((51, 50));
        desktop
    }

    #[tokio::test(start_paused = true)]
    async fn passes_the_modal_dialog_of_another_process_with_the_same_app_id() {
        let desktop = two_programs_with_one_name();
        activate(&desktop, &window(20, "python3", "Sheet"))
            .await
            .unwrap();
        assert_eq!(desktop.focused(), 20);
    }

    #[tokio::test(start_paused = true)]
    async fn does_not_blame_the_dialog_of_another_process() {
        let desktop = two_programs_with_one_name();
        let error = refused(&desktop, &window(90, "python3", "Elsewhere")).await;
        assert!(error.contains("did not reach window_id 90"), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn stops_when_it_comes_back_to_a_dialog_that_does_not_say_it_is_modal() {
        // The unlisted app hides that the switcher came round.
        let mut desktop = desktop(vec![
            window(10, "a", "A"),
            window(20, "b", "B"),
            window(21, "b", "Save changes?"),
            window(30, "c", "C"),
            window(40, UNLISTED, "Game"),
        ]);
        desktop.modal = Some((21, 20));
        desktop.other_dialog = Some(21);
        let error = refused(&desktop, &window(20, "b", "B")).await;
        assert!(error.contains("the dialog window_id 21 "), "{error}");
        assert_eq!(desktop.focused(), 21, "no other app comes to the front");
    }

    #[tokio::test(start_paused = true)]
    async fn does_not_blame_the_dialog_when_the_user_cuts_the_chord() {
        let mut desktop = desktop(vec![
            window(21, "b", "Save changes?"),
            window(20, "b", "B"),
            window(10, "a", "A"),
        ]);
        desktop.modal = Some((21, 20));
        desktop.stops_in_chord = true;
        let error = refused(&desktop, &window(20, "b", "B")).await;
        assert!(error.contains("the user is typing"), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn passes_a_dialog_that_may_not_be_modal() {
        // One process, two apps for GNOME: Find in a text document, and a sheet.
        let sheet = WindowInfo {
            pid: Some(1),
            ..window(30, "sheets", "Sheet")
        };
        let mut desktop = desktop(vec![
            window(11, "text", "Find"),
            window(10, "text", "Text"),
            window(20, "b", "B"),
            sheet.clone(),
        ]);
        desktop.other_dialog = Some(11);
        activate(&desktop, &sheet).await.unwrap();
        assert_eq!(desktop.focused(), 30);
    }

    #[tokio::test(start_paused = true)]
    async fn names_the_dialog_that_may_be_modal_when_the_target_is_not_reached() {
        let mut desktop = desktop(vec![
            window(20, "b", "B"),
            window(11, "a", "Find"),
            window(30, "c", "C"),
        ]);
        desktop.other_dialog = Some(11);
        let error = refused(&desktop, &window(10, "a", "Under it")).await;
        assert!(error.contains("the dialog window_id 11 "), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn confirms_a_window_that_was_active_by_mistake_by_leaving_it_once() {
        let desktop = desktop(four_apps());
        *desktop.doubted.lock().unwrap() = Some(30);
        activate(&desktop, &window(30, "c", "C")).await.unwrap();
        assert_eq!(desktop.focused(), 30);
    }

    #[tokio::test(start_paused = true)]
    async fn does_not_take_an_unlisted_app_for_a_window_that_is_active_by_mistake() {
        let mut windows = four_apps();
        windows[1] = window(20, UNLISTED, "Game");
        let desktop = desktop(windows);
        *desktop.doubted.lock().unwrap() = Some(90);
        let error = refused(&desktop, &window(90, "z", "Elsewhere")).await;
        assert!(error.contains("did not reach window_id 90"), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn says_why_a_chord_was_cut_short() {
        let mut desktop = desktop(four_apps());
        desktop.stops_in_chord = true;
        let error = refused(&desktop, &window(20, "b", "B")).await;
        assert!(error.contains("the user is typing"), "{error}");
        assert_eq!(desktop.chords(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn two_active_windows_do_not_confirm_the_target() {
        let mut desktop = desktop(four_apps());
        desktop.also_active = Some(30);
        refused(&desktop, &window(20, "b", "B")).await;
    }
}
