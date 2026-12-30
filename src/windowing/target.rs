use crate::windowing::alt_tab::{self, Switcher};
use crate::windowing::backends::{gnome_atspi, x11};
use crate::windowing::registry::{self, WINDOW_PERMISSION_HINT};
use crate::windowing::types::{WindowFocusResult, WindowInfo, WindowTarget};
use anyhow::{bail, Context, Result};
use std::future::Future;
use tokio::time::{sleep_until, timeout, timeout_at, Duration, Instant};

/// How long focus may take to land, for example across a workspace switch.
const FOCUS_VERIFY_TRANSITION_TIMEOUT: Duration = Duration::from_secs(1);
/// Upper bound for one focused-window query. Some backends run several
/// bounded commands per query (Hyprland waits twice for `hyprctl`, up to
/// 2 s each), so a query can outlast the transition allowance.
const FOCUS_VERIFY_QUERY_TIMEOUT: Duration = Duration::from_secs(5);
const FOCUS_VERIFY_DELAY: Duration = Duration::from_millis(50);

pub async fn list_windows() -> Result<Vec<WindowInfo>> {
    registry::list_windows().await
}

pub async fn focused_window() -> Result<Option<WindowInfo>> {
    Ok(focused_window_with_backend().await?.1)
}

/// The focused window together with the backend that answered, which is known
/// even when no window has focus.
pub async fn focused_window_with_backend() -> Result<(String, Option<WindowInfo>)> {
    if let Some(window) = registry::focused_window_override().await {
        return Ok((window.backend.clone(), Some(window)));
    }

    Ok(focused_in(list_windows().await?))
}

pub(crate) fn focused_in(windows: Vec<WindowInfo>) -> (String, Option<WindowInfo>) {
    let backend = windows
        .first()
        .map(|window| window.backend.clone())
        .unwrap_or_else(|| registry::UNAVAILABLE_BACKEND.to_string());
    (backend, windows.into_iter().find(|window| window.focused))
}

/// Focuses `target`. Where that takes key presses, as on GNOME Wayland without
/// the Shell extension, this only verifies a window that has the focus.
pub async fn focus_window_target(target: &WindowTarget) -> Result<WindowFocusResult> {
    focus_window_target_with(target, None::<&NoSwitcher>).await
}

/// For callers that must not send keys. Never constructed.
enum NoSwitcher {}

impl Switcher for NoSwitcher {
    fn says_active(&self, _window_id: u64) -> bool {
        match *self {}
    }

    async fn prepare(&self) -> Result<()> {
        match *self {}
    }

    async fn refusal(&self) -> Option<String> {
        match *self {}
    }

    async fn send(&self, _switch: alt_tab::Switch) -> Result<()> {
        match *self {}
    }

    async fn windows(&self) -> Result<Vec<WindowInfo>> {
        match *self {}
    }

    fn dialog(&self, _window_id: u64) -> Option<alt_tab::Dialog> {
        match *self {}
    }
}

/// `switcher` presses the window-switching keys where no program can ask the
/// compositor for the focus.
pub(crate) async fn focus_window_target_with<S: Switcher>(
    target: &WindowTarget,
    switcher: Option<&S>,
) -> Result<WindowFocusResult> {
    if !target.has_target() {
        bail!("Pass window_id, pid, app_id, wm_class, title, tty, terminal_pid, terminal_command, or terminal_cwd to target a window.");
    }

    let listing = registry::list_windows_with_failures().await?;
    let switches = switches_with_keys(&listing.windows);
    let focused = focus_listed_window(listing.windows, target, switcher).await;
    if !switches {
        return focused;
    }
    focused.map_err(|error| {
        let error = match gnome_atspi::unanswered_note(listing.unanswered_apps) {
            Some(note) => anyhow::anyhow!("{error:#} {note}."),
            None => error,
        };
        failed_on(registry::GNOME_ATSPI_BACKEND, error)
    })
}

/// Whether activating one of these windows takes Alt+Tab.
fn switches_with_keys(windows: &[WindowInfo]) -> bool {
    alt_tab::enabled()
        && windows
            .iter()
            .any(|window| window.backend == registry::GNOME_ATSPI_BACKEND)
}

/// An error of a backend that works, so that the answer does not call it
/// unavailable.
#[derive(Debug)]
struct FailedOn {
    backend: &'static str,
    error: anyhow::Error,
}

impl std::fmt::Display for FailedOn {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:#}", self.error)
    }
}

impl std::error::Error for FailedOn {}

fn failed_on(backend: &'static str, error: anyhow::Error) -> anyhow::Error {
    FailedOn { backend, error }.into()
}

pub(crate) fn failed_backend(error: &anyhow::Error) -> &'static str {
    error
        .downcast_ref::<FailedOn>()
        .map_or(registry::UNAVAILABLE_BACKEND, |failed| failed.backend)
}

async fn focus_listed_window<S: Switcher>(
    windows: Vec<WindowInfo>,
    target: &WindowTarget,
    switcher: Option<&S>,
) -> Result<WindowFocusResult> {
    let requested_window = resolve_window_target(&windows, target)?.clone();
    ensure_backend_can_focus_target(target, &requested_window)?;
    let only_window_of_app = windows_of_same_app(&requested_window, &windows).count() == 1;

    // GNOME Shell's FocusApp selects an icon in the overview, not a window.
    // Introspect can safely verify an already focused app, but cannot raise it.
    let introspect = requested_window.backend == registry::GNOME_SHELL_INTROSPECT_BACKEND;
    let keyboard = requested_window.backend == registry::GNOME_ATSPI_BACKEND;
    let focused_window = if introspect {
        windows.into_iter().find(|window| window.focused)
    } else {
        match switcher.filter(|_| keyboard) {
            Some(switcher) => alt_tab::activate(switcher, &requested_window).await?,
            None if keyboard && requested_window.focused => {}
            None => registry::activate_window(&requested_window).await?,
        }
        wait_for_focused_window(&requested_window).await
    };
    let exact_window_focused = focused_window
        .as_ref()
        .is_some_and(|window| window.window_id == requested_window.window_id);
    if keyboard && !exact_window_focused {
        bail!(
            "window_id {} got the focus and lost it again at once. If it is still needed, try again.",
            requested_window.window_id
        );
    }
    let app_focused = focused_window
        .as_ref()
        .is_some_and(|window| same_optional_string(&window.app_id, &requested_window.app_id));

    Ok(WindowFocusResult {
        backend: requested_window.backend.clone(),
        requested_window,
        focused_window,
        exact_window_focused,
        app_focused,
        only_window_of_app,
        note: if keyboard {
            "Without the GNOME Shell extension, windows are switched with Alt+Tab and the focus is what the apps report through AT-SPI."
        } else if introspect {
            "GNOME Introspect only verifies current app focus. Focus the target manually or install the GNOME Shell extension to activate windows."
        } else {
            "Computer Use activated the requested window through the available window backend, then verified focus through a fresh window query."
        }.to_string(),
    })
}

/// Check, right before input goes out, that the window `focus` verified still
/// has the focus. This only asks: focusing the target again would raise it over
/// whatever took the focus. An open popup or menu is not a focused window of
/// its own, so its window still passes.
pub(crate) async fn check_focus_kept(focus: &WindowFocusResult) -> Result<()> {
    let verified = focus.focused_window.as_ref().map(|window| window.window_id);
    // Listing X11 windows takes several commands, the active one takes one.
    if focus.backend == registry::X11_BACKEND
        && verified.is_some()
        && x11::active_window_id().await? == verified
    {
        return Ok(());
    }
    let focused = timeout(
        FOCUS_VERIFY_QUERY_TIMEOUT,
        registry::focused_window_for_backend(&focus.backend),
    )
    .await
    .context("the focused-window query timed out")??;
    if let (Some(now), Some(before)) = (&focused, &focus.focused_window) {
        if now.window_id != before.window_id && focus.only_window_of_app {
            let windows = timeout(
                FOCUS_VERIFY_QUERY_TIMEOUT,
                registry::list_windows_with_title_ids(&focus.backend),
            )
            .await
            .context("the window query timed out")??;
            if windows.is_some_and(|windows| only_renamed(before, &windows)) {
                return Ok(());
            }
        }
    }
    match focused {
        Some(window) if Some(window.window_id) == verified => Ok(()),
        Some(window) => bail!(
            "window_id {} {:?} has the focus now",
            window.window_id,
            window.title.as_deref().unwrap_or_default()
        ),
        None => bail!("no window has the focus now"),
    }
}

fn windows_of_same_app<'a>(
    window: &'a WindowInfo,
    windows: &'a [WindowInfo],
) -> impl Iterator<Item = &'a WindowInfo> {
    windows
        .iter()
        .filter(|other| other.app_id == window.app_id && other.pid == window.pid)
}

/// Whether the focused window is `before` under a new title, on a backend whose
/// window ids include the title. The caller knows that the app had one window
/// then. It must have one now too: with more, the focused one may be a dialog
/// that opened, or the parent of one that closed. A window that replaced the
/// app's only one cannot be told from a rename here.
fn only_renamed(before: &WindowInfo, windows: &[WindowInfo]) -> bool {
    let mut same_app = windows_of_same_app(before, windows);
    before.app_id.is_some()
        && same_app.next().is_some_and(|window| window.focused)
        && same_app.next().is_none()
}

pub(crate) fn ensure_backend_can_focus_target(
    target: &WindowTarget,
    window: &WindowInfo,
) -> Result<()> {
    // Not even a window that says it has the focus: AT-SPI misses the focus
    // of apps without accessibility support and of GNOME Shell itself. Alt+Tab
    // checks which windows can be believed.
    if window.backend == registry::GNOME_ATSPI_BACKEND && !alt_tab::enabled() {
        bail!(
            "AT-SPI lists window_id {} but cannot activate it or confirm that it receives the input. Run setup_window_targeting to install the GNOME Shell extension.",
            window.window_id
        );
    }
    if target.requires_exact_focus() && !registry::backend_can_exact_focus(&window.backend) {
        bail!(
            "Exact window targeting requires an exact-focus window backend; {} can list the matched window but cannot activate a specific window safely.",
            window.backend
        );
    }
    Ok(())
}

async fn wait_for_focused_window(requested_window: &WindowInfo) -> Option<WindowInfo> {
    wait_for_focused_window_with(
        requested_window,
        FOCUS_VERIFY_TRANSITION_TIMEOUT,
        FOCUS_VERIFY_QUERY_TIMEOUT,
        || registry::focused_window_for_backend(&requested_window.backend),
    )
    .await
}

async fn wait_for_focused_window_with<F, Fut>(
    requested_window: &WindowInfo,
    transition_timeout: Duration,
    query_timeout: Duration,
    mut query: F,
) -> Option<WindowInfo>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Option<WindowInfo>>>,
{
    // Poll until the transition allowance is over, then run one more query:
    // a query that started before focus moved can return a stale window, so
    // the fresh query after it decides. Each query has its own bound, so a
    // slow backend is not cut off by the transition allowance, while fast
    // queries that keep reporting another window still fail on time.
    let deadline = Instant::now() + transition_timeout;
    let mut last_focused_window = None;
    loop {
        let started = Instant::now();
        match timeout_at(started + query_timeout, query()).await {
            Ok(Ok(focused_window)) => {
                if focused_window
                    .as_ref()
                    .is_some_and(|window| window.window_id == requested_window.window_id)
                {
                    return focused_window;
                }
                if focused_window.is_some() {
                    last_focused_window = focused_window;
                }
            }
            Ok(Err(_)) => {}
            Err(_) => break,
        }

        if started >= deadline {
            break;
        }
        sleep_until((Instant::now() + FOCUS_VERIFY_DELAY).min(deadline)).await;
    }
    last_focused_window
}

pub fn resolve_window_target<'a>(
    windows: &'a [WindowInfo],
    target: &WindowTarget,
) -> Result<&'a WindowInfo> {
    if let Some(window_id) = target.window_id {
        return resolve_window_id_target(windows, window_id);
    }

    if target.has_terminal_target() {
        let matches = windows
            .iter()
            .filter(|window| window_matches_terminal_target(window, target))
            .filter(|window| target.pid.is_none_or(|pid| window.pid == Some(pid)))
            .filter(|window| optional_exact_match(&window.app_id, target.app_id.as_deref()))
            .filter(|window| optional_exact_match(&window.wm_class, target.wm_class.as_deref()))
            .filter(|window| optional_title_match(&window.title, target.title.as_deref()))
            .collect::<Vec<_>>();
        return unique_window_match(matches, "terminal target");
    }

    // Keys that raise the wrong window cannot be taken back, so a target that
    // fits several is refused here instead of taking the first.
    if switches_with_keys(windows) {
        return resolve_the_only_window(windows, target);
    }

    if let Some(pid) = target.pid {
        let matches = windows
            .iter()
            .filter(|window| window.pid == Some(pid))
            .collect::<Vec<_>>();
        return unique_window_match(matches, &format!("pid {pid}"));
    }

    if let Some(app_id) = normalized_target(target.app_id.as_deref()) {
        return resolve_app_id_target(windows, &app_id);
    }

    if let Some(wm_class) = normalized_target(target.wm_class.as_deref()) {
        if let Some(window) = windows.iter().find(|window| {
            window
                .wm_class
                .as_deref()
                .is_some_and(|value| value.eq_ignore_ascii_case(&wm_class))
        }) {
            return Ok(window);
        }
        bail!("No window matched wm_class {wm_class}.");
    }

    if let Some(title) = normalized_target(target.title.as_deref()) {
        let title_lower = title.to_ascii_lowercase();
        if let Some(window) = windows.iter().find(|window| {
            window
                .title
                .as_deref()
                .is_some_and(|value| value.to_ascii_lowercase().contains(&title_lower))
        }) {
            return Ok(window);
        }
        bail!("No window title contained {title}.");
    }

    bail!("Pass window_id, pid, app_id, wm_class, title, tty, terminal_pid, terminal_command, or terminal_cwd to target a window.");
}

/// The one window that fits every field given. An exact app_id or title wins
/// over a partial one.
fn resolve_the_only_window<'a>(
    windows: &'a [WindowInfo],
    target: &WindowTarget,
) -> Result<&'a WindowInfo> {
    let mut matches: Vec<&WindowInfo> = windows.iter().collect();
    let mut given = Vec::new();
    if let Some(pid) = target.pid {
        matches.retain(|window| window.pid == Some(pid));
        given.push(format!("pid {pid}"));
    }
    if let Some(app_id) = normalized_target(target.app_id.as_deref()) {
        matches = exact_or_partial(
            matches,
            |window| window.app_id.as_deref(),
            |value| value.eq_ignore_ascii_case(&app_id),
            |value| crate::windowing::types::app_id_matches(value, &app_id),
        );
        given.push(format!("app_id {app_id:?}"));
    }
    if let Some(wm_class) = normalized_target(target.wm_class.as_deref()) {
        matches.retain(|window| optional_exact_match(&window.wm_class, Some(&wm_class)));
        given.push(format!("wm_class {wm_class:?}"));
    }
    if let Some(title) = normalized_target(target.title.as_deref()) {
        let title_lower = title.to_lowercase();
        matches = exact_or_partial(
            matches,
            |window| window.title.as_deref(),
            |value| value.trim().to_lowercase() == title_lower,
            |value| value.to_lowercase().contains(&title_lower),
        );
        given.push(format!("title {title:?}"));
    }
    let each: Vec<_> = matches.iter().map(|window| tell_apart(window)).collect();
    unique_window_match(matches, &given.join(", ")).map_err(|error| match each.len() {
        0 => error,
        _ => anyhow::anyhow!("{error} {}.", each.join("; ")),
    })
}

fn exact_or_partial(
    windows: Vec<&WindowInfo>,
    field: impl Fn(&WindowInfo) -> Option<&str>,
    exact: impl Fn(&str) -> bool,
    partial: impl Fn(&str) -> bool,
) -> Vec<&WindowInfo> {
    let fit = |test: &dyn Fn(&str) -> bool| {
        windows
            .iter()
            .copied()
            .filter(|window| field(window).is_some_and(test))
            .collect::<Vec<_>>()
    };
    let exact = fit(&exact);
    if exact.is_empty() {
        fit(&partial)
    } else {
        exact
    }
}

fn resolve_app_id_target<'a>(windows: &'a [WindowInfo], app_id: &str) -> Result<&'a WindowInfo> {
    if let Some(window) = windows.iter().find(|window| {
        window
            .app_id
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case(app_id))
    }) {
        return Ok(window);
    }

    let mut matches = windows.iter().filter(|window| {
        window
            .app_id
            .as_deref()
            .is_some_and(|value| crate::windowing::types::app_id_matches(value, app_id))
    });
    let Some(first) = matches.next() else {
        bail!("No window matched app_id {app_id}.");
    };
    if matches.any(|window| !same_optional_string(&first.app_id, &window.app_id)) {
        bail!("app_id {app_id} matched multiple applications; use the full app_id.");
    }
    Ok(first)
}

fn resolve_window_id_target(windows: &[WindowInfo], window_id: u64) -> Result<&WindowInfo> {
    windows
        .iter()
        .find(|window| window.window_id == window_id)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "No window matched window_id {window_id}. Re-run list_windows and pass a current window_id."
            )
        })
}

fn unique_window_match<'a>(
    matches: Vec<&'a WindowInfo>,
    description: &str,
) -> Result<&'a WindowInfo> {
    match matches.as_slice() {
        [window] => Ok(*window),
        [] => bail!("No window matched {description}."),
        windows => {
            let ids = windows
                .iter()
                .map(|window| window.window_id.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            bail!(
                "{description} matched multiple windows ({ids}); add window_id, tty, title, or terminal_command to disambiguate."
            );
        }
    }
}

/// What AT-SPI knows of a window besides its id: no position, no workspace.
fn tell_apart(window: &WindowInfo) -> String {
    let known = [
        window.app_id.as_ref().map(|app| format!("app_id {app:?}")),
        window.pid.map(|pid| format!("pid {pid}")),
        window.focused.then(|| "active now".to_string()),
        window.hidden.then(|| "minimized".to_string()),
    ];
    format!(
        "{} is {:?} ({})",
        window.window_id,
        window.title.as_deref().unwrap_or_default(),
        known.into_iter().flatten().collect::<Vec<_>>().join(", ")
    )
}

fn window_matches_terminal_target(window: &WindowInfo, target: &WindowTarget) -> bool {
    let Some(terminal) = &window.terminal else {
        return false;
    };

    if let Some(tty) = normalized_target(target.tty.as_deref()) {
        if !tty_matches(&terminal.tty, &tty) {
            return false;
        }
    }

    if let Some(pid) = target.terminal_pid {
        let active_pid = terminal.active_process.as_ref().map(|process| process.pid);
        if active_pid != Some(pid) && terminal.root_process.pid != pid {
            return false;
        }
    }

    if let Some(command) = normalized_target(target.terminal_command.as_deref()) {
        let command = command.to_ascii_lowercase();
        let active_matches = terminal
            .active_process
            .as_ref()
            .is_some_and(|process| terminal_process_matches_command(process, &command));
        if !active_matches && !terminal_process_matches_command(&terminal.root_process, &command) {
            return false;
        }
    }

    if let Some(cwd) = normalized_target(target.terminal_cwd.as_deref()) {
        let active_matches = terminal
            .active_process
            .as_ref()
            .is_some_and(|process| terminal_process_matches_cwd(process, &cwd));
        if !active_matches && !terminal_process_matches_cwd(&terminal.root_process, &cwd) {
            return false;
        }
    }

    true
}

fn terminal_process_matches_command(
    process: &crate::terminal::TerminalProcess,
    command_lower: &str,
) -> bool {
    process
        .command_name
        .to_ascii_lowercase()
        .contains(command_lower)
        || process
            .command_line
            .to_ascii_lowercase()
            .contains(command_lower)
}

fn terminal_process_matches_cwd(process: &crate::terminal::TerminalProcess, cwd: &str) -> bool {
    let requested = cwd.trim_end_matches('/');
    process.cwd.as_deref().is_some_and(|value| {
        let actual = value.trim_end_matches('/');
        actual == requested
            || (!requested.starts_with('/')
                && actual
                    .strip_suffix(requested)
                    .is_some_and(|prefix| prefix.ends_with('/')))
    })
}

fn tty_matches(actual: &str, requested: &str) -> bool {
    actual == requested
        || actual
            .strip_prefix("/dev/")
            .is_some_and(|value| value == requested)
        || actual
            .strip_prefix("/dev/pts/")
            .is_some_and(|value| value == requested)
}

fn optional_exact_match(actual: &Option<String>, requested: Option<&str>) -> bool {
    normalized_target(requested).is_none_or(|requested| {
        actual
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case(&requested))
    })
}

fn optional_title_match(actual: &Option<String>, requested: Option<&str>) -> bool {
    normalized_target(requested).is_none_or(|requested| {
        let requested = requested.to_ascii_lowercase();
        actual
            .as_deref()
            .is_some_and(|value| value.to_ascii_lowercase().contains(&requested))
    })
}

pub fn window_permission_hint(error: &str) -> Option<String> {
    let lower = error.to_ascii_lowercase();
    if lower.contains("accessdenied")
        || lower.contains("access denied")
        || lower.contains("not allowed")
        || lower.contains("operation not permitted")
        || lower.contains("failed to connect to session bus")
    {
        Some(WINDOW_PERMISSION_HINT.to_string())
    } else {
        None
    }
}

fn normalized_target(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

fn same_optional_string(left: &Option<String>, right: &Option<String>) -> bool {
    match (left.as_deref(), right.as_deref()) {
        (Some(left), Some(right)) => left.eq_ignore_ascii_case(right),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titled(window_id: u64, title: &str) -> WindowInfo {
        WindowInfo {
            title: Some(title.to_string()),
            backend: registry::GNOME_ATSPI_BACKEND.to_string(),
            focused: false,
            ..focused_test_window(window_id)
        }
    }

    fn title_target(title: &str) -> WindowTarget {
        WindowTarget {
            title: Some(title.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn a_title_that_fits_two_windows_is_refused_with_their_ids_when_keys_would_switch() {
        let windows = [titled(1, "Notes"), titled(2, "Notes")];
        let error = resolve_the_only_window(&windows, &title_target("notes"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("matched multiple windows (1, 2)"), "{error}");
    }

    #[test]
    fn a_refusal_between_two_windows_says_what_tells_them_apart() {
        let python = |id, pid, focused| WindowInfo {
            app_id: Some("python3".to_string()),
            pid: Some(pid),
            focused,
            ..titled(id, "Notes")
        };
        let windows = [python(1, 71, false), python(2, 72, true)];
        let error = resolve_the_only_window(&windows, &title_target("notes"))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(r#"1 is "Notes" (app_id "python3", pid 71); 2 is "Notes" (app_id "python3", pid 72, active now)."#),
            "{error}"
        );
    }

    #[test]
    fn a_failed_activation_keeps_the_backend_and_the_text() {
        let error = anyhow::anyhow!("cause").context("not activated");
        let error = failed_on(registry::GNOME_ATSPI_BACKEND, error);
        assert_eq!(failed_backend(&error), registry::GNOME_ATSPI_BACKEND);
        assert_eq!(format!("{error:#}"), "not activated: cause");
        let other = anyhow::anyhow!("no session bus");
        assert_eq!(failed_backend(&other), registry::UNAVAILABLE_BACKEND);
    }

    #[test]
    fn an_app_id_that_fits_two_windows_is_refused_until_the_title_tells_them_apart() {
        let windows = [(1, "News"), (2, "Bank"), (3, "Bank")].map(|(id, title)| WindowInfo {
            app_id: Some(if id == 3 { "Editor" } else { "Google Chrome" }.to_string()),
            ..titled(id, title)
        });
        let mut target = WindowTarget {
            app_id: Some("google chrome".to_string()),
            ..Default::default()
        };
        let error = resolve_the_only_window(&windows, &target)
            .unwrap_err()
            .to_string();
        assert!(error.contains("matched multiple windows (1, 2)"), "{error}");

        target.title = Some("Bank".to_string());
        let window = resolve_the_only_window(&windows, &target).unwrap();
        assert_eq!(window.window_id, 2);
    }

    #[test]
    fn the_exact_title_wins_over_one_that_contains_it_when_keys_would_switch() {
        let windows = [titled(1, "Notes - Draft"), titled(2, "Notes")];
        let window = resolve_the_only_window(&windows, &title_target("Notes")).unwrap();
        assert_eq!(window.window_id, 2);
    }

    #[test]
    fn focus_verification_allows_workspace_transition_latency() {
        assert!(FOCUS_VERIFY_TRANSITION_TIMEOUT >= Duration::from_secs(1));
        assert!(FOCUS_VERIFY_QUERY_TIMEOUT >= Duration::from_secs(4));
    }

    #[tokio::test]
    async fn slow_focus_query_is_cut_off_at_its_own_bound() {
        let requested_window = WindowInfo {
            window_id: 1,
            title: None,
            app_id: None,
            wm_class: None,
            pid: None,
            bounds: None,
            workspace: None,
            focused: false,
            hidden: false,
            client_type: None,
            backend: "test".to_string(),
            terminal: None,
        };
        let started = Instant::now();

        let focused = wait_for_focused_window_with(
            &requested_window,
            Duration::from_millis(20),
            Duration::from_millis(20),
            || async {
                tokio::time::sleep(Duration::from_secs(1)).await;
                Ok::<_, anyhow::Error>(None)
            },
        )
        .await;

        assert!(focused.is_none());
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    fn focused_test_window(window_id: u64) -> WindowInfo {
        WindowInfo {
            window_id,
            title: None,
            app_id: None,
            wm_class: None,
            pid: None,
            bounds: None,
            workspace: None,
            focused: true,
            hidden: false,
            client_type: None,
            backend: "test".to_string(),
            terminal: None,
        }
    }

    #[test]
    fn a_new_title_is_told_from_a_dialog() {
        let window = |window_id, app_id: &str, focused| WindowInfo {
            app_id: Some(app_id.to_string()),
            focused,
            ..focused_test_window(window_id)
        };
        let before = window(1, "editor", true);
        let other = window(9, "browser", false);
        // The editor's only window has a new id: its title changed.
        assert!(only_renamed(
            &before,
            &[window(2, "editor", true), other.clone()]
        ));
        // A dialog of the editor took the focus, also when the title changed.
        for parent in [1, 2] {
            let windows = [window(parent, "editor", false), window(3, "editor", true)];
            assert!(!only_renamed(&before, &windows));
        }
        // Another app took the focus.
        let windows = [window(2, "editor", false), window(9, "browser", true)];
        assert!(!only_renamed(&before, &windows));
    }

    #[tokio::test]
    async fn slow_fresh_query_verifies_after_a_stale_one() {
        // Each query takes longer than the whole transition allowance. The
        // first one started before focus moved and reports the old window;
        // the next one must still run and see the target.
        let requested_window = WindowInfo {
            focused: false,
            ..focused_test_window(1)
        };
        let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));

        let focused = wait_for_focused_window_with(
            &requested_window,
            Duration::from_millis(20),
            Duration::from_millis(500),
            || {
                let attempts = std::sync::Arc::clone(&attempts);
                async move {
                    tokio::time::sleep(Duration::from_millis(60)).await;
                    let first = attempts.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0;
                    Ok::<_, anyhow::Error>(Some(focused_test_window(if first { 2 } else { 1 })))
                }
            },
        )
        .await;

        assert_eq!(focused.map(|window| window.window_id), Some(1));
    }

    #[tokio::test]
    async fn stale_focus_still_fails_after_the_transition_allowance() {
        // Fast queries that keep reporting another window stop once the
        // transition allowance is over; the longer query bound does not
        // stretch a real focus failure.
        let requested_window = WindowInfo {
            focused: false,
            ..focused_test_window(1)
        };
        let started = Instant::now();

        let focused = wait_for_focused_window_with(
            &requested_window,
            Duration::from_millis(100),
            Duration::from_secs(5),
            || async { Ok::<_, anyhow::Error>(Some(focused_test_window(2))) },
        )
        .await;

        assert_eq!(focused.map(|window| window.window_id), Some(2));
        assert!(started.elapsed() < Duration::from_millis(400));
    }
}
