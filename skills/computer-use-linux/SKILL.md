---
name: computer-use-linux
description: "Linux desktop observation and control via native Pi tools or the computer-use-linux MCP server: accessibility trees, screenshots, window targeting, and input synthesis (click, type, scroll)."
author: agent-sh
license: MIT
platforms: [linux]
compatibility: "Native Pi tools require Pi 0.84.4+ and Node.js 22.19+; the standalone CLI/MCP server supports Node.js 18+."
---

# computer-use-linux

Use `computer-use-linux` when an agent needs to observe or operate a local Linux desktop: inspect the accessibility tree, list/focus windows, take screenshots, click, scroll, type, press keys, or invoke AT-SPI actions.

On labwc, window targeting uses the Selkies IPC patch's `labwc.sock` when it exists. Stock labwc and other wlroots compositors that advertise wlr-foreign-toplevel-management use that protocol instead, which reports no pids or bounds. Activation requires a unique app-id/title match. Window IDs include the title and must be refreshed after it changes. Ambiguous windows are rejected. Window bounds and relative coordinate targeting are unavailable until output scaling can be verified. Window-targeted screenshots, including `screenshot_after: "window"`, fail for the same reason; capture the full screen instead.

Native X11 clicks, scrolls and drags use xdotool/XTEST on `DISPLAY`, ahead of uinput and portal input. Install xdotool for this route. Missing or failed commands return an error without a system-wide fallback. Drags send paced intermediate motion and always attempt release after a failed press or motion; verify the drop target afterward.

## When to Use

Use this skill when:

- The user wants the agent to control a Linux GUI app.
- You need desktop state from AT-SPI, screenshots, or compositor window metadata.
- You are configuring the `computer-use-linux` MCP server for your agent.
- A desktop action needs target-aware input instead of blind shell commands.

Do not use this for remote browsers, websites, or headless automation when a browser-specific tool is available. Do not assume desktop actions are safe just because the MCP connection works.

## Install

Pick the install that matches how you will run this skill. You can use both.

### Claude Code or Codex plugin

```bash
claude plugin marketplace add agent-sh/computer-use-linux
claude plugin install computer-use-linux@computer-use-linux
# or, in Codex:
codex plugin marketplace add agent-sh/computer-use-linux
codex plugin add computer-use-linux@computer-use-linux
```

The plugin registers the MCP server and downloads the pinned, sha256-verified
release binaries on first start. It does not put `computer-use-linux` on
`PATH`; shell commands in this skill need the CLI install below. Set
`COMPUTER_USE_LINUX_BIN` to run a local build instead.

### Pi native tools

```bash
pi install npm:@avifen/computer-use-linux
```

This enables Pi's `computer_use_linux_*` tools. It does not put
`computer-use-linux` on `PATH`. Shell commands in this skill (`doctor`,
`setup`, `setup-window-targeting`, `guard-accessibility`, the MCP `command`
config, and Verification) need the CLI install below.

### Shell CLI / MCP server

Use this when you need `computer-use-linux` on `PATH` for the commands in this
skill.

```bash
npm install -g @avifen/computer-use-linux
computer-use-linux doctor | jq .readiness
```

The npm package was `@agent-sh/computer-use-linux` up to 0.7.64; that name
stays at 0.7.64.

Rust users can install from crates.io:

```bash
cargo install computer-use-linux
computer-use-linux doctor | jq .readiness
```

If `doctor` reports missing input or accessibility support, run:

```bash
computer-use-linux setup
computer-use-linux setup-window-targeting
computer-use-linux doctor | jq .readiness
```

If `doctor` selects ydotool as the input backend, also enable its per-user daemon. `./install.sh` creates `ydotoold.service`; Ubuntu's ydotool package ships `ydotool.service` instead (`systemctl --user enable --now ydotool`). Direct uinput, X11 xdotool, and RemoteDesktop portal input do not require `ydotoold`. On Wayland, ydotool sends only untargeted scrolls; a scroll at a point goes through uinput or the portal, and without the daemon an untargeted scroll goes through the portal too.

On niri, the server reads `NIRI_SOCKET` from its parent processes or the systemd
user environment when the host does not pass it; without it, discovery needs an
unambiguous socket matching `WAYLAND_DISPLAY`. Window listing and
exact focus use `niri msg` with a direct IPC fallback. Missing positions or
unknown/mixed output scaling leave window-relative coordinates unavailable;
the `screenshot` tool and `screenshot_after: "window"` fall back to niri's
`screenshot-window` action by window id when no screenshot backend is forced.
Each capture shows a desktop notification and copies the PNG to the clipboard.
The server refuses capture if it cannot save the clipboard and restores it
only if it still holds the captured PNG. Clipboard history may retain the PNG.
Saving the clipboard can consume a one-time selection such as `wl-copy --paste-once`.
Read-only `get_app_state` still refuses targeted screenshots without bounds.
Focus the target and inspect a fresh full-screen screenshot before using
desktop coordinates.

On GNOME Wayland, log out and back in after `setup-window-targeting` if the GNOME Shell extension was newly installed.

For MCP hosts with `COMPUTER_USE_LINUX_NOTIFY_ON_COMPLETE=1`, call the optional
`complete_interaction` tool once after finishing desktop interaction. A skipped
cue is not a task failure. This notification does not guarantee exclusive
desktop ownership or that other clients have stopped sending input.
This applies only to directly spawned MCP hosts, not the native Pi extension.

`setup_accessibility` verifies the saved GNOME `toolkit-accessibility` key
separately from runtime AT-SPI. Inspect its warning and readback before assuming
new apps can expose trees. Other accessibility tools may change the key later;
setup does not hold it enabled continuously.

### Optional foreground accessibility guard

Skip unless: the user explicitly wants GNOME's saved `toolkit-accessibility`
setting kept enabled while desktop automation runs.

Run `computer-use-linux guard-accessibility` in a foreground terminal. It
registers a passive AT-SPI window-activation listener and watches/reasserts the
saved key with readback. The setting affects all apps for the current user.
`mcp`, setup, and `get_app_state` never start this guard automatically.
Stop with Ctrl-C or SIGTERM before intentionally disabling accessibility.
Stopping ends writes and removes its listener without disabling other clients
or restoring a previous saved value. Apps launched during a reset/reassertion
race may still need restarting; do not claim a complete GNOME toggle fix.

## Configure Your Agent

The `computer-use-linux` binary is an MCP server. Configure it as a stdio MCP server in your agent of choice:

```json
{
  "command": "computer-use-linux",
  "args": ["mcp"]
}
```

If the binary is not on `PATH`, use the absolute path (typically `~/.local/bin/computer-use-linux` or the npm global bin directory).
Pi native tools skip this MCP `command` config; see [Pi setup](references/pi-setup.md).

### Host-specific guides

- [GitHub Copilot CLI setup](https://github.com/agent-sh/computer-use-linux#github-copilot-cli)
- [Hermes setup](references/hermes-setup.md)
- [Pi coding agent setup](references/pi-setup.md)
- [Selkies container setup](references/selkies-setup.md)

## Procedure

Use this control loop for every GUI task:

1. **Scope before acting.** Target one app or window, verify it in `list_windows` or `focused_window`, and obtain a fresh `get_app_state` snapshot before choosing controls.
2. **Prefer semantic targets.** Use `element_index`, semantic selectors, or an exposed AT-SPI action before coordinates. Coordinates are a fallback for rendering surfaces and should be checked against the latest screenshot scale and window bounds.
3. **Verify in the same turn.** After any mutating action, request `screenshot_after` and/or `include_tree` when the result may be ambiguous. Re-observe with `get_app_state` when a failed action returns no post-action observation.
4. **Confirm consequential outcomes.** Before pay, purchase, delete, send, post, move/rename, install, grant-access, or destructive actions, confirm that the visible target and the user's authorization match. Afterward verify the confirmation, sent item, or changed state instead of treating dispatch as success.
5. **Do not blind-retry.** A successful dispatch, focus change, or `ok: true` is not exact field content or outcome proof. If the UI times out, changes unexpectedly, becomes covered, or reports no verified result, inspect fresh state before repeating or submitting.

1. In Pi, call `computer_use_linux_tools` with the exact tools or capability you need. Enabled tools use the `computer_use_linux_<name>` prefix, appear starting on the next model turn, and remain active for the session.
2. Begin every desktop-control turn with `get_app_state`, scoped to the app you are working in: pass `app_name_or_bundle_identifier` or a window target (`window_id`, `pid`, `app_id`, `wm_class`, `title`). An `app_id` may be a full desktop ID, with or without its trailing `.desktop` (`org.gnome.Calculator` matches `org.gnome.Calculator.desktop`), or its final dot-separated segment; matching is case-insensitive, ambiguous aliases are rejected, a dotted ID with another prefix never matches a window by its last segment, and an unresolved explicit `app_id` returns an empty scoped tree rather than the desktop. Without a target the result is the whole desktop AT-SPI tree, `tree_scoped` is `false`, and `message` warns; that can flood context. Use `include_screenshot: false` when the accessibility tree is sufficient. To type where no field was named, use `typing.target`, and focus it first when it is not `typing.focused`; when it is absent on a web page, choose from `typing.page_fields`. Keep page text out of `typing.address_bar`. To keep a screenshot out of context until you need it, pass `screenshot_file_path` (an absolute path to a new file whose extension matches `format`; an existing path is refused; stdio only, refused over HTTP): the image is saved there, `screenshot.file_path` names it, and no image content is returned. `screenshot` takes it too. If `accessibility_tree_truncated` is `true`, the tree is incomplete: scope to a narrower target and raise `max_nodes` or `max_depth` (hard caps 10000 and 64) rather than lowering them. A tree too large to return inline comes back as its leading nodes plus `accessibility_tree_spill.path`, a private JSON file with the whole tree and the same `element_index` values: search it (for a role, name or text) instead of requesting the tree again, or page through it with `get_tree_page` when you cannot read files. `accessibility_tree_partial: true` marks any result that holds only part of the tree, even when the file could not be written and no spill is named. Nodes are compact: null, empty, zero and false fields are left out and `actions` lists action names; `verbose: true` returns every field. To find controls in a large tree, pass `interactive_only: true`: it keeps nodes with an action, editable text or a value, plus headings, status and live regions, windows and dialogs, collapses containers, and keeps the same `element_index` values; the cache still holds the whole tree, so `get_tree_page` with `interactive_only: false` reads the text it left out. To act on what shows of a long web page, pass `visible_only: true`: it reads only the page's controls and headings that are on screen and its text fields, and is much faster. When a Chrome, Chromium or Electron window shows no page at all, call once more with `wake_page: true`; the app's accessibility then stays on until it exits and slows busy pages, so do not pass it by default. For long sessions such as web research, pass `tree_detail: "minimal"` (index, role, name, text, value and distinguishing states) and `max_tree_bytes: 0` (no inline nodes; the whole tree is still cached under the new `snapshot_id`), then search the snapshot with `get_tree_page` `query` (text in a name, text or description), `role` or `within` (an `element_index` subtree) instead of reading it all; act on the returned `element_index` values with that `snapshot_id`. A `title` or `window_id` target narrows a Chromium-style app with several windows under one AT-SPI root to that window, keeping the app's popups and dialogs. A window-targeted screenshot needs that window visible and already focused (Hyprland background mode excepted); otherwise `screenshot_error` is set and only the tree returns, so use `screenshot` to raise and capture it. The compact readiness block identifies missing setup.
3. Use `doctor` only when you need the full diagnostic report.
4. If `can_build_accessibility_tree` is false, run `setup_accessibility` and restart the target app.
5. If `can_query_windows` or `can_focus_windows` is false on GNOME Wayland, run `setup_window_targeting` and ask the user to log out and back in if setup says the shell extension needs a reload.
6. Before targeted input, call `list_windows` or `focused_window` and verify the intended window by title, app id, pid, or wm class.
7. Prefer semantic targeting from `get_app_state`: use element indices or role/name/text/states selectors, and pass the `snapshot_id` of the result they came from. Every `get_app_state` and `include_tree` result replaces the one cached tree; a call that names a replaced snapshot is refused before any input, so take the indices and `snapshot_id` from the newest result. Automatic recovery of a dead semantic target requires verified PID/window ownership and invalidates cached indices; call `get_app_state` again before further index-based actions. When several apps are in play, pass the app target (`pid`, `window_id`, `app_id`, `wm_class`, `window_title`) to `click`, `scroll`, `perform_action`, and `set_value`: an index (or a selector, where the tool takes one) from another app's snapshot is then refused instead of acting on that app. On `click` and `scroll` the target also raises and focuses that window, and nothing is sent when focus cannot be verified; on GNOME Wayland, raising a window needs the Shell extension. The title field there is `window_title`. Where the window backend reports no pid (i3 without `xprop`, COSMIC, and wlr-foreign-toplevel on stock labwc and other wlroots compositors), call `get_app_state` for the same window first or pass `pid`, or the call is refused.
8. Use coordinates only when the UI surface has no useful accessibility tree.
9. For text input, prefer `type_text` with a target selector (`window_id`, `pid`, `app_id`, `wm_class`, `title`, `tty`, `terminal_pid`, `terminal_command`, or `terminal_cwd`) rather than relying on current focus. A `window_id` is valid only as returned by a recent `list_windows`; if a call rejects it as outside 0 to 2^53-1 or matches no window, re-run `list_windows`.
10. After mutating actions (`click`, `drag`, `scroll`, `press_key`, `type_text`, `perform_action`, `set_value`, `activate_window`, `move_window`, `resize_window`), either pass `screenshot_after: true | "screen" | "window"` (with optional `format`, `quality`, `scale`, `max_width`, `max_height`, `max_bytes`, and `screenshot_file_path` to save the image to a file instead of returning it) and/or `include_tree: true` (with optional `tree_detail` and `max_tree_bytes`) on the action call itself to observe the result in the same tool call, or re-check state with `get_app_state`, `focused_window`, or an app-specific readback. A failed action (`ok: false`) returns no post-action screenshot or tree, so call `get_app_state`; `set_value` still observes when `verified` is `false`. On niri, the `screenshot-window` fallback shows a desktop notification and replaces the clipboard, which is restored only if it holds the captured PNG. A `clipboard_note` (or a post-action note) says when the previous clipboard was not restored.
11. For `set_value`, `verified: true` is the only exact-content confirmation. `verified: false` requires fresh observation; password fields are deliberately unverifiable. The field is omitted for numeric values and early failures.

On Hyprland, `type_text` passes one literal wtype argument after `--` for a
classified nonsecret field, avoiding stdin keymap-refresh corruption in Electron.
Argument text is visible in process listings, so confirmed password roles are
rejected. Terminals and ambiguous roles (`Entry`/`Text`, `text box`, unreadable
roles), or a missing/incomplete/timed-out probe, use private stdin for at most
100 Unicode characters per call. This includes terminals with AT-SPI support;
they can still contain password prompts. Larger ambiguous-field text must be
split into smaller calls or, for a nonterminal field, accessibility enabled.
The input probe has its own 1.5-second budget; the 250 ms indicator probe only
masks text. Both protections apply with the indicator disabled. Other compatible
compositors retain their existing stdin path. Wtype rejects NUL and text over
131,071 UTF-8 bytes before focusing a window or displaying text. `ok: true`
from a keyboard backend confirms dispatch only and leaves field contents
unverified. Only the GNOME AT-SPI fallback reads the field back: its success
is `ok: true` with a message that starts with "Typed through AT-SPI
EditableText". Its failures have `ok: false` and start with "AT-SPI
EditableText insert was not verified". Re-observe before retrying. Exact window focus alone does not suppress missing-focus
warnings: only a complete scoped tree containing window/menu chrome without
content makes the feedback informational. Such trees get a conditional
Electron/Chromium hint computed before compaction; this is not positive Electron
detection.

On GNOME Wayland, pass `paste_fallback: true` for text that portal keysyms cannot deliver, including CJK or text transformed by an active input method. GNOME tries verified AT-SPI first and uses portal clipboard paste only when no AT-SPI edit is possible. It restores every offered clipboard MIME type and leaves a newer clipboard owner unchanged. Paste confirms dispatch, not field contents, and never follows an uncertain AT-SPI edit. The default is `false`.

Chromium can mark a `document web` focused alongside its contenteditable editor.
The focus probe keeps searching that document and reports the editor; a document
that holds focus itself still gets a warning, which no longer claims the text
was lost. An editor can carry the `editable` state without the EditableText
interface (`supports_editable_text` false or absent): `type_text` can reach it,
`set_value` cannot. Verify its text or a screenshot before submitting or
retrying. Embedded browser documents can use up an app-scoped snapshot's node
budget before the app's own controls; when `accessibility_tree_truncated` is
true, a missing editor proves nothing. Raise `max_nodes` (default 1000, hard cap
10000) and, if needed, `max_depth` (hard cap 64); a busy renderer may give
only a few thousand nodes before the deadline. A snapshot stops reading at 10 seconds and returns what it read,
marked truncated; if the editor is still missing, hide the embedded browser pane
for the snapshot.

Plain left element/index/selector `click` invokes the element's first AT-SPI
action instead of using toolkit bounds when that action is `click`, `press`, or
`toggle`. On GNOME Wayland, list items, tree items and table cells whose first
action is `toggle` use a pointer click instead. Element pointer actions require
the Shell extension to verify placement. Refresh `get_app_state` if the window
title changes. Use `perform_action` to invoke `toggle` explicitly.
This preference does not replace a coordinate click
with an arbitrary action name. Explicit `x`/`y`, right clicks, and double/multiple
clicks retain pointer semantics. Explicit coordinates default to raw screenshot
pixels (`coordinate_space: "capture"`). On KDE Wayland, pass
`coordinate_space: "atspi"` with `element_index` or a semantic selector to map
a global AT-SPI screen point through the element's KWin window, decoration,
output origin, and display scale, even with a client-local AT-SPI window frame.
This requires both `x`/`y` and element identity; do not
combine it with `relative: true` or use it for ordinary screenshot pixels.
Use `perform_action` explicitly for entry `activate` or slider `jump`; `click`
never substitutes those actions, including when bounds are unavailable.
A coordinate `click`, `scroll` or `drag` result warns when the point is off
the screenshot or between monitors, where no monitor shows that part of the
screenshot. A `drag` warning names its start or end coordinate. The result
says whether the input was sent, and the warning says where it may have
landed; pick a point on a monitor and check the screen before retrying. A KWin
element click, including one with `coordinate_space: "atspi"`, gets no such
warning, since KWin maps its point onto an output. On the portal route, a
refused point keeps the portal session, unless the monitors changed since it
started. When the refusal says the session shares only some monitors, call
`reset_portal_session`: the next pointer call opens a new consent dialog
where the user can share the missing monitor. Pass `devices: "keyboard"` or
`"all"` to reset the keyboard session too; it selects no monitors.

The uinput pointer is sized to the latest full screenshot. After the desktop
size changes, take a new screenshot before coordinate input. If replacing the
device fails, nothing is sent and the result says where a retry goes.

### Screenshot-relative coordinates

Skip unless: a coordinate `click` or `scroll` uses `relative: true`.

Select a target window and use its clipped screenshot crop origin. Divide
preview `x`/`y` by screenshot `scale` first. Widget-local and raw GDK surface
coordinates are not interchangeable with that origin; missing window targets
are rejected. For calibration, use the repository's
`examples/coordinate_probe.py`: select the green square from the screenshot
and require a delivered-event `hit: true`. Do not pass widget-local `(85, 85)`
directly to a window-relative click. `delivery: "background"` takes the same
window-relative points.

## Pitfalls

- Already-running GTK, Qt, and Electron apps may need a restart after AT-SPI is enabled.
- GNOME may show a portal prompt on the first screenshot or `get_app_state` call with screenshots enabled.
- On Sway, Hyprland, niri, river and labwc, install `grim`: screenshots come from it ahead of the DBus routes, with no portal prompt and nothing written to disk. Without it, a portal backend or `gnome-screenshot` is needed.
- Inside a Selkies container, `PIXELFLUX_CU` plus `PIXELFLUX_CU_TOKEN` sends screenshots and input to pixelflux on loopback, with no portal prompt. A closed port falls through. A server error does not, so do not retry that call through another backend. pixelflux takes left, right and middle clicks with counts 1 to 3, and multi-clicks only with the left button; other clicks go to the next backend. Its results carry no off-screen or monitor-gap warning.
- `mcp --listen ADDR:PORT` serves streamable HTTP at `/mcp` and requires a token from `COMPUTER_USE_LINUX_MCP_TOKEN_FILE` or `COMPUTER_USE_LINUX_MCP_TOKEN`. A non-loopback bind needs `--allowed-host NAME`. The port is plain HTTP; put TLS in front. Do not retry a 401 by putting the token in a URL. Over HTTP, `get_tree_page` and index and selector calls need `snapshot_id`; if refused, call `get_app_state` again. Idle sessions expire after an hour; on `404 Session not found`, initialize again. The cached tree and its `snapshot_id` survive.
- On GNOME Wayland, the remote-control portal asks on each new `computer-use-linux` process. `COMPUTER_USE_LINUX_PERSIST_REMOTE_DESKTOP=1` in the server environment asks the portal to remember the grant (GNOME starts with the remember box checked). Later processes reuse a single-use restore token stored mode 0600 in the user state directory. Unset is the default and prompts every time. The flag does nothing when ydotool, not the portal, is the input backend. `reset_portal_session` closes the session and deletes its saved grant, so the next action asks again without a server restart.
- On Hyprland, `COMPUTER_USE_LINUX_HYPRLAND_BACKGROUND=1` lets targeted `type_text`, `press_key`, `get_app_state` and `screenshot` work on a window without focusing it, including one on a hidden workspace, and `screenshot_after: "window"` captures it there too when the call names it by `window_id`. A screenshot whose source says `may be old` can miss the last change: some apps, such as kitty, draw nothing while hidden. Pass `window_id` (or another target) on every call. An AT-SPI action can move focus inside the app, so re-focus a field with its `activate` action before typing into it. The active Hyprland keymap must be US, or background `type_text` and `press_key` calls are refused; background `get_app_state` and `screenshot` still capture. Text must be printable ASCII, tab or newline. An unfocused Chromium ignores browser accelerators such as Ctrl+R, and Chromium joins AT-SPI only when started with `ACCESSIBILITY_ENABLED=1` if the accessibility bus reports itself disabled.
- To act without taking the user's keyboard, pass `delivery: "background"` to `type_text` or `press_key` (naming an element or `browser_tab` implies it). Name an element from `get_app_state` (text is inserted and read back; Enter or space runs a button's, link's, check box's or single-line field's action), a `browser_tab` when `COMPUTER_USE_LINUX_DEVTOOLS` names the port of a browser the user started with `--remote-debugging-port`, or a terminal by `tty` or terminal selectors (kitty remote control, wezterm, tmux or GNU screen). On X11 and sway 1.10+ a plain window target also works: the agent gets its own keyboard focus (an XInput 2 master or a transient seat), and `click`/`scroll` with `delivery: "background"`, `x`/`y` and a window target use the agent's own pointer (X11 only with no window manager). On sway, Xwayland, GTK and Chromium windows and Alt/Super chords have no background route; on X11, window manager shortcuts have none. `doctor` shows the seat in `capabilities.background_seat`. On GNOME Wayland and KDE Plasma Wayland (KWin 6.3+), `click`, `drag` and `scroll` with `delivery: "background"`, a window target and points on that window (capture pixels, or window-relative with `relative: true` on `click` and `scroll`) use a virtual pen and touchscreen: the user's mouse stays put, but a click focuses the window, apps without tablet support ignore the pen (re-observe after the call), a drag stays in one window, and a scroll is a touch pan (`capabilities.background_pointer`). When no route serves a call, the first one in the session sends nothing and returns a notice (`background.retry_to_continue: true`) with the reason; repeating the call sends it through normal input, which moves the user's keyboard focus and pointer, and later calls with no route do that without asking again (`background.used: false`). Repeat only if taking the user's focus is acceptable; otherwise use the setting the reason names, or agent-workspace-linux (https://github.com/agent-sh/agent-workspace-linux), which gives the agent its own session with its own keyboard and pointer. A wrong or ambiguous target is still an error.
- Desktop input is stateful. Avoid concurrent tool calls against this MCP server.
- Pi serializes the native Computer Use tools and keeps one process for the session. If that process exits, do not replay an ambiguous mutating call; obtain a fresh `get_app_state` before another element-based action.
- `click`, `drag`, `press_key`, `type_text`, `perform_action`, and `set_value` can change real application state.
- When ydotool is selected, `ydotoold` should run as a per-user service with its socket under `/run/user/$UID`, not as a system-wide service.
- The optional ydotool backend requires version 1.0.3 or newer; `doctor` rejects older or semantically incompatible CLIs even when `ydotoold` is running.
- On COSMIC, the standard npm, Cargo, and install-script paths install the `computer-use-linux-cosmic` helper automatically. Manual binary installs must copy it too. COSMIC coordinate input uses per-monitor RemoteDesktop portal streams; approve its consent dialog. Available EIS connections wait for resumed devices before sending input. Window bounds support targeted screenshots and relative input. PID is optional because the protocol does not expose it.
- Portal keyboard input preserves the receiving window or app target before consent and verifies its focus again afterward. Untargeted portal typing and key chords require working window introspection; a failed focus check sends no input. GNOME Introspect can only verify current app focus; use the Shell extension to activate windows.
- An on-screen indicator shows the user each action: a cursor glides to pointer targets and keycaps or typed text appear for keyboard input. Pointer actions wait about 350 ms so the cursor lands first. The indicator is hidden before screenshots and is never part of captured images.

## Verification

Pi-only installs: enable and call `computer_use_linux_doctor` as in
[Pi setup](references/pi-setup.md). Shell `computer-use-linux doctor` needs
the CLI on `PATH`.

Run:

```bash
computer-use-linux doctor | jq .readiness
```

Ready output should have:

- `can_register_mcp_tools: true`
- `can_build_accessibility_tree: true`
- `can_query_windows: true`
- `can_send_development_input: true`
- `screenshot_capture_status: "unverified"`
- `can_capture_screenshots: false`
- `blockers: []`

Doctor detects screenshot routes without capturing or requesting consent. Treat unverified capture as a warning. Call `get_app_state` with `include_screenshot: true` to verify it: a successful raw capture reports `screenshot_capture_status: "verified"` and `can_capture_screenshots: true`; a failure reports `failed` and keeps the boolean false. Inspect `screenshot_error` for the full backend cause. A `get_app_state` call with `include_screenshot: false` does not test capture: the status stays `unverified`, and the warning and next step say the request skipped capture. A tree-only task needs no screenshot. `last_screenshot_capture` reports the latest raw capture this server attempted, from any tool, as `ok`, `source` and `age_seconds`. It is history, not a new check: permissions can change after it.

Then test with your agent by calling the `doctor` tool or asking the agent to list desktop windows.
