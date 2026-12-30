<div align="center">
  <h1>computer-use-linux</h1>
  <p><strong>Native Linux desktop control for AI agents over MCP, Pi native tools, and CLI.</strong></p>
  <p>
    <a href="https://github.com/agent-sh/computer-use-linux/actions/workflows/ci.yml"><img src="https://github.com/agent-sh/computer-use-linux/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="https://crates.io/crates/computer-use-linux"><img src="https://img.shields.io/crates/v/computer-use-linux.svg" alt="crates.io"></a>
    <a href="https://www.npmjs.com/package/@avifen/computer-use-linux"><img src="https://img.shields.io/npm/v/@avifen/computer-use-linux.svg" alt="npm"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow.svg" alt="License: MIT"></a>
  </p>
</div>

> Running open models for your company? [**Tiyuvta**](https://tiyuvta.ai/services/) helps with model choice, deployment and optimization, and fine-tuning on your hardware or cloud account.

<p align="center">
  <a href="https://github.com/sponsors/avifenesh"><img src="https://img.shields.io/badge/Sponsor-%E2%9D%A4-db61a2?style=for-the-badge&logo=githubsponsors&logoColor=white" alt="Sponsor"></a>
</p>
<p align="center"><b>Built and maintained with a lot of agent tokens and hours. If it saves you time, <a href="https://github.com/sponsors/avifenesh">sponsoring</a> helps keep it going.</b></p>

`computer-use-linux` gives AI agents real, structured control of a local Linux desktop: semantic AT-SPI accessibility trees, bounded screenshots, compositor-aware window targeting, Wayland/X11 input synthesis, and single-round-trip post-action verification across **GNOME, KDE Plasma/KWin, Hyprland, niri, COSMIC, i3, Sway, labwc and other wlroots compositors, and X11/EWMH**, plus a click-through on-screen activity indicator on GNOME and on Wayland compositors with wlr-layer-shell.

## Quick start

Pick the setup that matches your agent or shell workflow. The npm package is `@avifen/computer-use-linux`; `@agent-sh/computer-use-linux` stays at 0.7.64 and gets no further releases for now.

| Host / workflow | Install command |
| --- | --- |
| **Claude Code** (plugin + skill) | `claude plugin marketplace add agent-sh/computer-use-linux && claude plugin install computer-use-linux@computer-use-linux` |
| **Codex CLI** (plugin + skill) | `codex plugin marketplace add agent-sh/computer-use-linux && codex plugin add computer-use-linux@computer-use-linux` |
| **Pi Coding Agent** (native lazy-loaded tools) | `pi install npm:@avifen/computer-use-linux` |
| **Hermes Agent** (CLI + skill + MCP server) | `npm install -g @avifen/computer-use-linux && hermes skills tap add agent-sh/computer-use-linux && hermes skills install agent-sh/computer-use-linux/computer-use-linux && hermes mcp add computer-use-linux --command computer-use-linux --args mcp` |
| **CLI + any stdio MCP client** (npm) | `npm install -g @avifen/computer-use-linux` |
| **CLI + system setup from source** | `git clone https://github.com/agent-sh/computer-use-linux && cd computer-use-linux && ./install.sh` |
| **Rust crate (`crates.io`)** | `cargo install computer-use-linux` |

Verify desktop readiness from the shell (after installing the CLI on `PATH` via `npm install -g @avifen/computer-use-linux`, `./install.sh`, or `cargo install computer-use-linux`):

```bash
computer-use-linux doctor | jq .readiness
computer-use-linux setup                      # enable AT-SPI accessibility bridge if needed
computer-use-linux setup-window-targeting     # install GNOME Wayland window-control extension if needed
```

> **Plugin-only or Pi-only installs:** The Claude Code / Codex plugin launcher and `pi install` manage private cached binaries and do not add `computer-use-linux` to `PATH`. Either run the MCP `doctor` / `setup_accessibility` / `setup_window_targeting` tools (or `computer_use_linux_doctor` in Pi) directly from your agent, or also install the CLI above when you want shell subcommands on `PATH`.

The Rust crate is published as [`computer-use-linux`](https://crates.io/crates/computer-use-linux) and the npm package as [`@avifen/computer-use-linux`](https://www.npmjs.com/package/@avifen/computer-use-linux). Prebuilt `x86_64` and `aarch64` Linux binaries ship with the [latest release](https://github.com/agent-sh/computer-use-linux/releases/latest). They need glibc 2.28 or newer: RHEL 8 and its rebuilds, Debian 10, Ubuntu 20.04, and anything later. On an older system, build from source with `cargo install computer-use-linux`.

> Need an **isolated** desktop where the agent never touches your real mouse, keyboard, or focused window? Use the sibling project [**`agent-workspace-linux`**](https://github.com/agent-sh/agent-workspace-linux) alongside this one.

## See it in use: Softfall

[**Softfall**](https://github.com/avifenesh/softfall) is a small voice orb built on this project. Say what you want and it opens apps, clicks, types and scrolls with its own cursor, starting while you are still talking. Speech is recognized on your machine, and it plans with the model you choose: Claude Code, Codex, any compatible API or a local server. It runs on Linux and, through [`computer-use-mac`](https://github.com/agent-sh/computer-use-mac), on Mac.

<p align="center">
  <a href="https://github.com/avifenesh/softfall"><img src="https://raw.githubusercontent.com/avifenesh/softfall/main/docs/demo.webp" width="720" alt="Softfall searches Wikipedia, opens an article and scrolls, all by voice"></a>
</p>

```bash
npm install -g softfall && softfall setup
```

## What this is

`computer-use-linux` is a Rust MCP server and CLI for Linux desktop control. It ships three binaries: the main `computer-use-linux` server/CLI, the `computer-use-linux-cosmic` Wayland toplevel helper for COSMIC, and the `computer-use-linux-indicator` click-through activity overlay. Any MCP host (Claude Code, Codex CLI, Codex Desktop's Linux build, [Pi Coding Agent](#pi-coding-agent), [Hermes Agent](https://github.com/NousResearch/hermes-agent), Claude Desktop, or your own client) can spawn it to inspect accessibility trees, list and focus windows, take screenshots, click, drag, scroll, type, and invoke semantic accessibility actions.

Most computer-use MCP servers are macOS-only (they lean on AppKit, AXUIElement, CGEvent). The few that target Linux either drive `xdotool` against an X11 root window or shell out to OCR over screenshots. It differs in five ways:

- **Wayland actually works.** On Wayland, pointer actions use `/dev/uinput` or `org.freedesktop.portal.RemoteDesktop`. ydotool sends only untargeted wheel events there, and a coordinate action with neither route is refused. Literal text prefers KDE clipboard integration on Plasma, `wtype` on compatible Wayland compositors, and portal keysyms on other Wayland sessions, including GNOME with ydotool installed. Portal text startup or conversion errors fail the call without replaying text through ydotool. Raw ydotool text accepts printable ASCII, tab and newline only, and its physical US key positions can produce different text under the active layout. Screenshots come from `grim` where the compositor implements wlr-screencopy (Sway, Hyprland, niri, river, labwc) and grim is installed: no consent dialog, nothing written to disk. Otherwise they use the GNOME Shell DBus screenshot method when present, `org.freedesktop.portal.Screenshot` otherwise, then on a native X11 session a root-window `GetImage` (device pixels, no toolkit scaling), and finally spawn `gnome-screenshot` for background/systemd contexts where the DBus paths are denied.
- **Window targeting is compositor-aware.** The window registry tries GNOME Shell extension, GNOME Shell Introspect, AT-SPI on GNOME, COSMIC Wayland helper, KWin DBus scripting, Hyprland `hyprctl`, the niri IPC socket, the `umbriel` CLI, i3 IPC, labwc's `labwc.sock`, wlr-foreign-toplevel-management, and generic X11/EWMH in order, then reports exactly which backend won or why each backend failed. Terminal windows are enriched with their controlling TTY and foreground process so agents can target "the terminal running `pytest`" directly. Every `window_id` fits JavaScript's exact integer range (at most 2^53-1), so JSON clients can pass it back unchanged; a larger value is rejected with a prompt to re-run `list_windows`.
- **Semantic selectors first, pixel coordinates when needed.** Tools like `click`, `perform_action`, and `set_value` accept `role` / `name` / `text` / `states` selectors or `element_index` values backed by AT-SPI, and every mutating tool can return a post-action screenshot and updated accessibility tree in the same round trip. Pixel coordinates remain available for rendering-only surfaces (canvas, games, X clients without ATK).
- **Visible to humans, invisible to screenshots.** While an agent acts, `computer-use-linux-indicator` renders a click-through overlay with a per-agent cursor glide, click ripple, keycaps/typing banner, screen-edge glow, and status pill, and hides automatically under a shared capture lock before any screenshot is read.
- **One JSON readiness report.** `computer-use-linux doctor` returns a structured document covering platform, portals, AT-SPI, windowing, input, and a `readiness` summary with explicit blockers and a recommended next step. MCP hosts can render or surface that to the user without parsing prose.

The crate was extracted from [`codex-desktop-linux`](https://github.com/avifenesh/codex-desktop-linux) (the Linux distribution of Codex Desktop), which bundles this backend for its native Computer Use feature. This standalone repo is the upstream.

## MCP tools & features

| Category | Tool | What it does |
| --- | --- | --- |
| **Diagnostics & setup** | `doctor` | Single-shot JSON readiness report (platform, portals, accessibility, windowing, input, readiness summary, and capability map). |
| | `setup_accessibility` | Enables and verifies GNOME's `org.gnome.desktop.interface toolkit-accessibility` setting so toolkit apps expose AT-SPI trees. |
| | `setup_window_targeting` | Installs and enables the bundled GNOME Shell extension. GNOME Wayland needs it for exact window activation and move/resize; every GNOME session needs it for the on-screen indicator. |
| | `reset_portal_session` | Closes the RemoteDesktop portal session and deletes its saved grant, so the next action through the portal opens a new dialog. Use it when the session shares only some monitors. `devices`: `pointer` (default), `keyboard` or `all`. |
| **Discovery & observation** | `get_app_state` | Combined screenshot + compacted AT-SPI accessibility tree with stable `element_index` handles. Scope with `app_name_or_bundle_identifier` or a window target (`window_id`, `pid`, `app_id`, `wm_class`, `title`). |
| | `get_tree_page` | Page through the latest cached tree by node offset, for trees too large to return inline when the host cannot read the spill file. Pass `snapshot_id` to refuse a page from a tree a later snapshot replaced. Search the snapshot instead of paging all of it with `query` (text in a node's name, text or description), `role` and `within` (an `element_index` subtree). |
| | `screenshot` | Bounded PNG or JPEG capture of the full desktop (`full_screen: true` or no target), a raised and cropped target window (`window_id`, `pid`, `app_id`, `wm_class`, `title`, `raise_window`), or one monitor (`monitor`, a 0-based index in reading order: rows of monitors top to bottom, each row left to right) at its own resolution, with its origin in the caption for click coordinates. |
| | `list_windows` | Compositor windows with `window_id`, title, `app_id`, `wm_class`, PID, focus state, client type (`wayland`/`x11`), bounds, and terminal TTY/process metadata. |
| | `focused_window` | The window currently holding keyboard focus. |
| | `list_apps` | Running desktop applications visible to the AT-SPI registry. |
| **Input** | `click` | Click by `element_index`, semantic selector (`role`/`name`/`text`/`states`), or desktop/window-relative coordinates (`left`/`right`/`middle`, `click_count`). |
| | `drag` | Desktop coordinate drag from `(start_x, start_y)` to `(end_x, end_y)`. A window target is focused first. |
| | `scroll` | Page-based vertical/horizontal scroll on an element, window, or pixel coordinate. |
| | `press_key` | Single keys or chords (`Ctrl+L`, `Alt+F4`, `Return`), optionally focusing a target window or terminal first, or with `delivery: "background"` to an element, browser tab or terminal without moving keyboard focus. |
| | `type_text` | Literal text entry, optionally targeted at a window or terminal (`tty`, `terminal_pid`, `terminal_command`, `terminal_cwd`), or with `delivery: "background"` to an element, browser tab or terminal without moving keyboard focus. |
| **Semantic actions** | `perform_action` | Invoke any AT-SPI action exposed by an element (`Press`, `Activate`, `Toggle`, `Jump`, …); defaults to the primary action. |
| | `set_value` | Write directly to a settable accessibility element (text fields, sliders, spinners). |
| **Batching** | `run_batch` | Run 1 to 100 desktop tool calls (and `sleep_ms` pauses) in order in one call, passing the latest `snapshot_id` along. It cannot call `run_shell`, `js`, `complete_interaction` or itself. |
| **Window management** | `activate_window` | Focus a window by `window_id`, `pid`, `app_id`, `wm_class`, `title`, or terminal selectors. |
| | `move_window` / `resize_window` | Reposition or resize a window in desktop coordinates (GNOME Shell extension and X11/EWMH backends). |
| **Opt-in host tools** | `complete_interaction` | Parameter-free desktop completion notification (`notify-send`); registered only when `COMPUTER_USE_LINUX_NOTIFY_ON_COMPLETE=1`. |
| | `run_shell` | Bounded non-login `/bin/sh -c` execution; registered only when `COMPUTER_USE_LINUX_ENABLE_SHELL=1` (absent by default). |
| | `js` / `js_reset` | A persistent Node.js REPL with a `desktop` API over the tools above, for multi-step scripts in one call. Registered only on stdio with `COMPUTER_USE_LINUX_ENABLE_REPL=1`, or alone with `COMPUTER_USE_LINUX_REPL_ONLY=1`; never over HTTP. Needs Node.js. |

Every tree result carries a `snapshot_id`: `get_app_state`, an `include_tree` observation, and `get_tree_page`. The server caches one tree, and each new tree replaces it. Pass the `snapshot_id` with an `element_index` (or a selector, except on `scroll`) to `click`, `scroll`, `perform_action` or `set_value`, and to `get_tree_page`: if a later tree replaced that snapshot, the call is refused before any window is raised or input is sent, since the index could name another element by then. A full capture-space `x`/`y` point does not come from the tree, so it is not checked. A `coordinate_space: "atspi"` click maps through its element, so it is checked. Without `snapshot_id`, the element resolves in the latest tree. An `element_identifier` names the AT-SPI object itself and is not checked against a snapshot. Ids differ between server processes, so an id from before a restart is refused.

`click`, `scroll`, `perform_action`, and `set_value` take an optional app target (`pid`, `window_id`, `app_id`, `wm_class`, `window_title`). With one, an `element_index` (or a selector, where the tool takes one) from another app's `get_app_state` snapshot is refused; call `get_app_state` for the target app first. When the window backend reports no pid for a target window (i3 without `xprop`, COSMIC, other wlroots compositors), the snapshot must have been taken for that window, or the call is refused. `perform_action` and `set_value` do not focus the target window. An `element_identifier` is refused when its owner on the accessibility bus is a different pid than the target; it is not checked when either pid is unknown.

### Low-token trees and searching the snapshot

For long sessions, such as web research, keep the tree out of the result and ask the snapshot for what you need:

- `tree_detail` on `get_app_state`, on `get_tree_page` and on post-action `include_tree` picks the node encoding: `"minimal"` (index, role, name, text that differs from the name, a value, and states other than routine ones such as `enabled`, `visible` and `showing`), `"compact"` (the default) or `"full"`. `element_index` values are the same in every encoding.
- `max_tree_bytes` on `get_app_state` and post-action `include_tree` caps the inline tree in bytes (default and ceiling 32000). `0` returns no nodes: the call still reads the desktop, caches the whole tree under a new `snapshot_id` and writes the spill file, and errors, warnings, truncation and the readiness block are returned as usual. The message says how many nodes were kept and where the tree is.
- `get_tree_page` takes `query`, `role` and `within` to return only matching nodes of the cached snapshot, in tree order, without reading the desktop again. `within` is applied to the whole tree first, so a plain container (a results list, an article) bounds the search even when the interactive view leaves it out.
- `interactive_only` on `get_app_state` keeps the whole tree beside the interactive view it returns. Actions are unchanged: `element_index` values and selectors resolve against the interactive view, as before. `get_tree_page` pages and searches that view by default; pass `interactive_only: false` to page or search (`query`, `role`, `within`) the whole tree, including page text and containers the view leaves out. `within` may name a container the view leaves out. A hit on a node outside the view (a price, say) is evidence to read, not a target: act on interactive nodes such as the link next to it.
- `visible_only` on `get_app_state` reads, below a web page, only the controls and headings that are on screen and the page's text fields, in one query instead of a walk over the whole page. Use it to act on what shows; leave it out to read page text or to find something further down. Buttons with the AT-SPI role `push button menu` are left out too: the query cannot ask for them. Pages of apps without that query are walked as before.
- `wake_page` on `get_app_state` asks a Chrome, Chromium or Electron window that shows no page for it, the way a screen reader does. The app's accessibility then stays on until it exits and slows pages that change a lot, so use it only when the page is missing from the tree.

A research step is then a refresh and a search, for example `get_app_state {app_name_or_bundle_identifier, include_screenshot: false, interactive_only: true, tree_detail: "minimal", max_tree_bytes: 0}` followed by `get_tree_page {snapshot_id, query: "£", interactive_only: false, tree_detail: "minimal"}`. On an eBay search and listing sequence (find the search box, search, read titles and prices, open a listing, read its title and price) this moved about 41 KB of tool results instead of about 404 KB with `get_app_state` and `get_tree_page` paging.

### Post-action observation in one round trip

All mutating tools (`click`, `drag`, `scroll`, `press_key`, `type_text`, `perform_action`, `set_value`, `activate_window`, `move_window`, and `resize_window`) accept optional post-action observation parameters so an action and its verification complete in a single MCP tool call:

- `screenshot_after: true | "screen" | "window" | false`: capture after the action is dispatched and the indicator overlay is hidden (`true` or `"screen"` for full desktop, `"window"` cropped to the action's target window or the focused window when untargeted)
- `format`, `quality`, `scale`, `max_width`, `max_height`, `max_bytes`: same screenshot payload controls as `screenshot` and `get_app_state`
- `screenshot_file_path`: save the post-action screenshot to this new file instead of returning it as image content (see [Screenshot files](#screenshot-files))
- `include_tree: true`: include a fresh compacted AT-SPI accessibility tree and its `snapshot_id`; it replaces the cached tree, so later `element_index` values come from it
- `tree_detail`, `max_tree_bytes`: encoding and inline byte cap of that tree; `max_tree_bytes: 0` caches it without returning nodes (see [Low-token trees](#low-token-trees-and-searching-the-snapshot))

On niri, `screenshot_after: "window"` and targeted `screenshot` use `screenshot-window` when bounds are unusable and no screenshot backend is forced. Each capture shows a desktop notification and puts the PNG on the clipboard. Clipboard managers may keep it in history. The server saves the previous selection through `wlr-data-control` before capture and restores it only if the clipboard holds the captured PNG. niri can write the file before it sets the clipboard, so the server waits up to 500 ms for the PNG to appear there. When the restore is skipped, the `screenshot` result has a `clipboard_note` and a post-action screenshot adds the same text to `notes`. Reading a one-time selection (such as `wl-copy --paste-once`) can consume it even if capture is refused. If niri fails to save the PNG, the clipboard may still contain the screenshot.

When post-action screenshot capture succeeds, the image is returned as the first MCP `image` content block alongside the JSON action summary and `screenshot` metadata. If the action succeeds (`ok: true`) and only the post-action screenshot or tree capture fails, `ok` remains `true` and the error is reported in `screenshot_error` / `accessibility_error` and appended to `message`.

### Screenshot sizing & coordinate scaling

Screenshot payloads are size-bounded by default before they are returned to the MCP host: max 1920 px width/height and 2 MiB image bytes, with hard caps even when callers request more. Agents that need more detail can pass `max_width`, `max_height`, `max_bytes`, `scale`, `format: "jpeg"`, or `quality`, preferably with a window target or crop. PNG remains the default; JPEG lets callers trade lossless pixels for a smaller payload before the byte cap forces further resizing. Returned screenshot metadata includes `coordinate_width`, `coordinate_height`, `scale`, `format`, and `quality` so callers can convert from a downscaled preview to desktop coordinate pixels.

### Screenshot files

`screenshot`, `get_app_state` and the `screenshot_after` capture of mutating tools take `screenshot_file_path`. With it, the image is saved to that file and no MCP image content is returned, so a capture costs no image tokens until the agent reads the file. The metadata stays the same (`width`, `height`, `coordinate_width`, `coordinate_height`, `scale`, `format`, `quality`, `bytes`) plus `file_path`: in the `screenshot` caption, and in `screenshot.file_path` for the other tools.

- The path must be absolute, and its parent directory must exist. Directories are not created.
- The extension must match `format`: `.png` for png (the default), `.jpg` or `.jpeg` for jpeg.
- The path must end with the file name, so a trailing `/` or `/.` is refused.
- File output creates a new file and never replaces one. Any existing entry at the path is refused: a file, a directory or a symlink.
- The image is written to a temp file in the same directory, then moved into place with a step that fails if anything exists at the path (`renameat2` with `RENAME_NOREPLACE`, or `link` where that is unsupported). A reader never sees a partial file, and an entry created meanwhile is neither followed nor replaced. The file is created with mode 0600.
- A bad path is refused before anything is captured or any input is sent.
- A failed write is never answered with the image inline. `screenshot` returns an error, `get_app_state` sets `screenshot_error`, and a mutating tool sets `screenshot_error` and keeps the action's `ok`.
- Over stdio the path is on the machine that runs the server. Over HTTP (`mcp --listen`) the parameter is refused, so a remote client gets no way to write files on the host.

### Input & semantic targeting contracts

For a plain left `click` by element index or selector, the element's first
AT-SPI action takes precedence over bounds when it is `click`, `press`, or
`toggle`. On GNOME Wayland, list items, tree items and table cells whose first
action is `toggle` use a pointer click instead. Element pointer actions require
the Shell extension to verify placement. Refresh `get_app_state` if the window
title changes. Use `perform_action` to invoke `toggle` explicitly.
Entry `activate` and slider `jump` must be requested explicitly
with `perform_action`; they are never a substitute for a pointer click, even
when bounds are missing.
This avoids pointer conversion for GTK3 HiDPI
extents and GTK4 zero-origin bounds when the element exposes such an action.
The preference does not substitute an arbitrary action name for a coordinate
click. Explicit `x`/`y`, right clicks, and double/multiple clicks retain pointer
semantics. Re-check application state after either kind of activation.

On KDE Wayland, element clicks that need pointer dispatch match the cached AT-SPI frame to a coherent KWin window/output snapshot, then map the target separately to physical capture pixels (uinput) and logical desktop coordinates (portal). Client-local and decorated frames, actual decoration offsets, and nonzero or negative output origins are supported when the geometry and uniform output scale can be verified. Ambiguous windows, mixed or unknown scales, overlapping outputs, or stale pointer geometry fail before input. These clicks get no off-screen or monitor-gap warning, since KWin maps the point onto an output; the uinput route still reports a clamp.

Explicit `x`/`y` defaults to `coordinate_space: "capture"` (raw screenshot pixels). To click a global AT-SPI screen point, pass `coordinate_space: "atspi"` together with its `element_index` or semantic selector; KDE Wayland then applies the same native KWin decoration and scale conversion as an element-bounds click, including when the AT-SPI window frame is client-local. This mode requires both coordinates and element identity and cannot be combined with `relative: true`. Other calls keep their existing coordinate behavior.

For coordinate `click` or `scroll` with `relative: true`, select a target window
and measure from its clipped screenshot crop origin. Divide preview `x` and
`y` by the returned screenshot `scale` before passing them. These are not raw
GDK surface or widget-local coordinates; decorations and clipping can change
the origin. A missing window target is rejected.

**GNOME clipboard fallback:** Pass `paste_fallback: true` when portal keysyms cannot deliver text, such as CJK characters or text transformed by an active input method. GNOME first tries verified AT-SPI insertion, then uses the Remote Desktop clipboard only when no AT-SPI edit is possible. The previous clipboard is restored with every offered MIME type; a newer clipboard owner is left unchanged. Clipboard paste confirms dispatch, not field contents, and is never retried after an uncertain AT-SPI edit. The default is `false`, which preserves the existing keyboard routes.

**X11 text fidelity:** `xdotool`/XTEST can silently substitute symbols under non-US XKB layouts (reported with Brazilian `br`/ABNT2) or changing keymap state, even when `type_text` returns `ok: true`. Every successful xdotool text dispatch includes a layout warning. XKB layout replacement events, persistent mapping/group changes, and keyboard focus/grab transitions detected across a call return an error after dispatch, without replaying the text. Keyboard grabs can divert characters without changing the polled focused-window ID. If monitoring cannot start, xdotool still dispatches and the response explicitly warns that layout-change and keyboard interception detection were unavailable. PointerRoot focus is unsupported because pointer motion can redirect input without a detectable focus event. This also detects a `setxkbmap` layout changed and restored during one call. Temporary raw remaps or group switches restored within a call and dropped text with a stable map remain unverified. Re-observe the actual text before pressing Enter, submitting it, or treating it as delivered. Use `include_tree: true` for AT-SPI readback when the application exposes the text, or `screenshot_after: true` to inspect it. These observations do not automatically compare the field to the requested text. Do not retry blindly.

Targeted `press_key`/`type_text` results append focused-element feedback from AT-SPI (role, name, editable); `type_text` also warns when a concrete non-terminal focus is not editable. Terminals accept keyboard input without an EditableText interface; re-observe the contents to confirm input. Click/screenshot/input results warn when the target window or coordinate is partially or fully off-screen. A click, scroll or drag coordinate between monitors, where monitors of different sizes or offset rows leave part of the screenshot uncovered, gets a warning too: the server reads the monitor layout once per screenshot (from the portal session, KWin, the GNOME Shell extension, Hyprland, kscreen, Sway, COSMIC, niri or wlr-output-management, and from RandR on X11 only) and checks the point in screenshot pixels. Without a layout that fits the screenshot, only its outer rectangle is checked. The warning says what the route did. The portal sends nothing. X11 keeps the pointer on the screen, so a point off the screenshot lands at an edge. On X11 and the uinput pointer, a point between monitors lands at a monitor edge or on no visible pixel. A failed X11 click or scroll gets no warning, since nothing was sent. A failed drag gets none either, though it may have pressed and released before it failed. A drag checks its start and end points, and each warning names the endpoint. On the uinput pointer, a drag result also says where an off-screen endpoint was clamped to, as a click result does. Points along the path are not checked: the portal moves them onto the nearest shared monitor, and on X11 and uinput the drop goes to the end point. `get_app_state` returns a compact readiness block by default; pass `verbose: true` for the full diagnostics report. `typing` names the focused text field, a browser's address bar, the page's fields, and the `target` that text belongs in when no field was named. Focus `target` first when it is not `focused`. It is absent when several fields could be meant, the tree was truncated or a browser window shows no page, and it is never the address bar or an unfocused password field. Tree nodes use a compact encoding: null, empty, zero and false fields are left out, containers do not carry the U+FFFC placeholder text Chromium gives them, and `actions` lists action names (pass one as `perform_action`'s `action`). `verbose: true` returns the full encoding, with every field and action descriptions and keybindings. `interactive_only: true` returns only nodes with an action, editable text or a value, plus headings, status and live regions, windows and dialogs; containers are collapsed, so `parent_index` names the nearest kept ancestor. Its `element_index` values are the same as in the full tree. When `title` or `window_id` names one of several windows under one AT-SPI application root (Chromium puts every browser window under one), the tree covers that window plus the app's popups and dialogs, and drops its other named windows; `message` says so. It also reports `tree_scoped` (false when no app target narrowed the AT-SPI tree, with a warning in `message`) and `accessibility_tree_truncated` (true when the node, depth, read, or time budget stopped traversal with unread elements left). When a result would pass 32,000 bytes, the tree comes back as its leading nodes plus `accessibility_tree_spill` (`path`, `node_count`, `bytes`, `inline_node_count`). `path` is a private JSON file holding the whole tree with the same `element_index` values, in `$XDG_RUNTIME_DIR/computer-use-linux/trees` when that runtime directory is private, otherwise under `~/.cache` (directories 0700, file 0600). Search the file instead of requesting the tree again; hosts that cannot read files page through the same tree with `get_tree_page`. `accessibility_tree_partial` is `true` whenever the result holds only part of the tree, also when the file could not be written and `accessibility_tree_spill` is absent; `get_tree_page` still pages the cached tree then. The file lasts until the next snapshot or until the server exits; after a crash it is swept at the next start or after an hour.

An `app_id` may be a full desktop ID, with or without its trailing `.desktop` (`org.gnome.Calculator` matches `org.gnome.Calculator.desktop`), or its final dot-separated segment; matching is case-insensitive, ambiguous aliases are rejected, a dotted ID with another prefix never matches a window by its last segment, and an unresolved explicit `app_id` returns an empty scoped tree rather than the desktop.

`set_value` on editable text reads the full contents back after dispatch. `verified: true` means an exact match; mismatches and readback failures return `ok: false` without replaying the mutation. Password fields return `verified: false` because masked content cannot prove the write. Re-observe after any mismatch; the contents may have changed.

On X11, text input sends LF and CRLF line endings as Return, with one newline per CRLF pair.

On GNOME, a read-only keymap preflight rejects the whole string before input if a character is absent or requires a modifier level Mutter cannot synthesize. The background reader cannot establish the active layout group, so every configured group must support the text. This can reject text that works in one of several groups. Then the text goes into the focused editable field of the verified target window through AT-SPI EditableText: it is inserted at the caret, replaces a selection, and counts as typed (`ok: true`) only when the field reads it back with the rest of its text unchanged (in a field over 4096 characters, the 32 on each side of the insert). The field must be in the AT-SPI window that matches the target and that window must be active, so a field left focused in another window of the app is not used. A password field, focus outside an editable field, and text with a newline, tab or other control character keep the refusal; send keys with `press_key`, or fill the field with `set_value`. The check parses the keymap in pure Rust, with no system XKB library, and stops after a two-second keymap read deadline. It does not cover held modifiers or a keymap changed concurrently with typing.

### Background keyboard delivery

`type_text` and `press_key` take `delivery: "background"` to reach a target without moving the user's keyboard focus ([#480](https://github.com/agent-sh/computer-use-linux/issues/480)). The target picks the route. Naming an element or a `browser_tab` selects background delivery on its own, and `delivery: "focus"` with one is refused. The result's `background` field says what happened: `{"requested": true, "used": true, "route": "..."}` when a background route delivered it.

When no route serves the target because the desktop or app lacks one (below, "no route"), the call is not blocked. The first such call in a server session sends nothing and returns a notice: `ok: false` without `isError`, `background: {"requested": true, "used": false, "delivered": false, "reason": "...", "retry_to_continue": true}`, and a message with the reason (and the setting that would open a route, where there is one), that normal input moves the user's keyboard focus and pointer, and that [agent-workspace-linux](https://github.com/agent-sh/agent-workspace-linux) gives the agent its own session. Repeating the call sends it through normal focused input, as without `delivery`, and so does every later call with no route, with only `background: {"requested": true, "used": false}` in the result. For an element, focused input first gives the element keyboard focus with AT-SPI `GrabFocus` and then types into its window (the target fields, or the snapshot's window); for a `browser_tab`, it targets the one window whose title contains the tab's name (with window fields, that window must show it). With Hyprland background mode on, normal input to a window is the same sendkeystate route, so a call with no route there stays an error. A wrong, ambiguous or stale target (an unmatched or ambiguous element, tab, tty or window, a replaced snapshot, a terminal whose pty belongs to another devpts instance, a point outside the target window or screen), the X server's Ctrl+Alt+F-key and Ctrl+Alt+BackSpace chords on the agent seat, and a failure after input started stay errors.

- **Element (AT-SPI).** Pass `element_index` with `snapshot_id`, `element_identifier`, or `role`/`name`/`states`, plus the app target to check the snapshot against, as for `set_value`. `type_text` inserts through EditableText at the element's caret, or at its end when the caret is not in it, and succeeds only when the field reads the text back with the rest unchanged. A selection is left alone and the caret is not moved. A line feed or tab goes in only on a multi-line element; other control characters have no route. A password field takes the text but cannot be read back, and the result says so, as with `set_value`. `press_key` runs the AT-SPI action the key means: Enter or space on a button or menu item, space on a check box, radio button or toggle, Enter on a link, and Enter on a single-line field that has an `activate` action. Other keys and chords with modifiers have no route there.
- **Browser tab (DevTools).** Start Chrome, Chromium or an Electron app yourself with `--remote-debugging-port` and its own `--user-data-dir`, and set `COMPUTER_USE_LINUX_DEVTOOLS` to the port or to the path of its `DevToolsActivePort` file. The server connects only to that port on 127.0.0.1, only when its listener belongs to the same user, and never starts or restarts a browser. `browser_tab` names the tab: a target id, or text in one tab's URL or title. Text goes in with `Input.insertText` at the tab's focused element, as typing would, and an input or textarea must read it back. Keys go with `Input.dispatchKeyEvent`. The tab needs a focused field for text. Shortcuts the browser handles outside the page, such as Ctrl+T, do not run this way. A field inside a frame from another origin is refused.
- **Terminal.** Pass `tty`, `terminal_pid`, `terminal_command`, `terminal_cwd`, or a terminal window. The server finds the program on that tty and tries, in order: kitty remote control (the `KITTY_LISTEN_ON` socket kitty gives its shells; needs `allow_remote_control` and `listen_on` in kitty.conf), `wezterm cli`, tmux (a pane on the tty, or the active pane of a client attached on it), GNU screen (the current window of a client on the tty, when no other client may be attached to its session; a screen window's own tty is refused, since window numbers can be swapped), TIOCSTI where `dev.tty.legacy_tiocsti` is 1 and the server has CAP_SYS_ADMIN, and the terminal's pty master through `pidfd_getfd` where ptrace rules allow it. The result names the channel it used. Text reaches kitty, wezterm and tmux on stdin and screen through a private file and its `^_` register, which is cleared after the paste, never as a process argument. A tty taken from a window must have its pty master held by that window's terminal, so a container's pts with the same number is refused. When nothing works, there is no route, and the reason names the terminal found and the setting that would open one. GNOME Terminal, Ptyxis and other VTE terminals and Ghostty have no remote input command, and Konsole's D-Bus route is not supported yet, so a program in them needs tmux or screen. Writing to `/dev/pts/N` only prints on the screen, so the server never does it.

On Hyprland with `COMPUTER_USE_LINUX_HYPRLAND_BACKGROUND=1`, a window target with `delivery: "background"` goes through `send_key_state` as in background mode, and so does a terminal window that no terminal channel reaches.

- **Whole window (agent seat).** A window target that is not an element, a browser tab or a terminal some channel above reaches goes through the agent's own keyboard focus, on desktops that ship one. On X11 the server adds an XInput 2 master pointer and keyboard named `computer-use-linux agent <pid>`, focuses the target with `XISetFocus` for that keyboard only, and types through its XTEST device; the user's master keeps its focus and cursor. Keys come from the user's keymap (first two levels), so a character it lacks has no route, and neither does a key or chord another client grabs on the root window (a window manager shortcut such as openbox's Alt+F4), since through the agent seat the grab would act on the user's session. The check takes and drops a passive grab of each key back to back; a key the user presses in that instant goes nowhere. On sway 1.10 and later the server creates an `ext-transient-seat-v1` seat, focuses the target on it with `zwlr_foreign_toplevel_handle_v1.activate`, and types through a virtual keyboard with its own keymap; `seat0` keeps its focus and its workspace (a target on a workspace the user is not viewing still gets the keys), and sway removes the seat when the server disconnects. Xwayland windows have no route, because Xwayland feeds every seat into one X keyboard that follows the X focus, and neither do scratchpad windows, because activating one shows it on the user's workspace; if seat0's focus moves anyway, no keys are sent. Alt and Super chords, and chords the sway config binds (its included files too), have no route, because sway runs its bindings for the agent seat too. The agent keymap uses keycodes above any real keyboard's, so `bindcode` and `bindsym --to-code` bindings never match an agent key. On Hyprland the route is `sendkeystate`, as in Hyprland background mode below, without the environment variable. On X11 the master appears on first use and goes away after ten idle minutes or when the server exits. On sway the transient seat lives for one call (each call waits 100 ms after creating it, so clients can bind the new seat before input arrives; a client busy for longer misses the input), so no other program sees it between calls: wtype, for one, binds the last seat it sees, and a password or autotype helper using it would otherwise type into the agent's window. The X11 master's name carries a window owned by the server's X connection, so a master left by a killed server is removed by the next one. When input fails partway, the result says it may have been partly delivered and the seat is rebuilt.

`click` and `scroll` take `delivery: "background"` too, with `x` and `y` and a window target: the agent seat's pointer moves and clicks, and the user's pointer stays. `x` and `y` are screenshot capture pixels, or with `relative: true` measured from the window screenshot's crop origin, as in a focused relative click; the server maps them through the target window's bounds and the capture scale, so a client that works in window coordinates does not convert them itself. An `element_index`, a semantic selector and `coordinate_space: "atspi"` have no background route. The point must be over that window (on sway, on a visible workspace), or nothing is pressed. On X11 this needs a session with no window manager, because a window manager answers a click from any pointer by focusing that window for the user (openbox did); with one running, background clicks have no route and background keys still work. On sway the click also focuses the window on the agent seat only.

| Desktop | Agent seat | Why |
| --- | --- | --- |
| X11 (EWMH window managers) | Keys; pointer only without a window manager | XInput 2 multi-pointer is part of the X server. Checked with xterm, GTK 3 and Chrome under openbox, and the pointer without a window manager. |
| sway 1.10+ | Keys and pointer | [ext-transient-seat-v1](https://wayland.app/protocols/ext-transient-seat-v1) plus foreign-toplevel activation on a named seat ([sway view.c](https://github.com/swaywm/sway/blob/master/sway/tree/view.c)). GTK 3, GTK 4 and Chromium bind only the seats that exist when they start ([gdkdisplay-wayland.c](https://gitlab.gnome.org/GNOME/gtk/-/blob/gtk-3-24/gdk/wayland/gdkdisplay-wayland.c), [wayland_seat.cc](https://source.chromium.org/chromium/chromium/src/+/main:ui/ozone/platform/wayland/host/wayland_seat.cc)), so they never see the agent seat and have no route; foot and other clients that bind new seats get the keys. Xwayland windows have no route. Older sway has no transient seats. |
| Hyprland | Keys (`sendkeystate`, US layout) | One seat; `sendkeystate` is its per-window key dispatcher. No second pointer. |
| GNOME | Pointer through a virtual pen (below); no keys | One seat, and Mutter has no per-window input request. A tablet has its own cursor. |
| KDE Plasma (KWin) | None | One `SeatInterface` and no per-window input request. KWin 6.2+ gives a tablet its own cursor too, but maps a tablet with no configured output to the active output, which follows the user's pointer. |
| COSMIC | None | cosmic-comp creates one seat and has no transient-seat protocol. |
| niri | None | One seat and no transient-seat protocol. |
| labwc, river-classic, other wlroots compositors | None | One seat (labwc activates foreign toplevels on it; river-classic lists multiple seats as a TODO). |

Where there is no agent seat, a window-targeted background call has no route (the notice, then focused input); element, browser tab and terminal targets still work. For full isolation, with its own keyboard and pointer, run the app in an [agent-workspace-linux](https://github.com/agent-sh/agent-workspace-linux) workspace; the notice points there. `doctor` lists the routes this machine has in `capabilities.background_input` (`seat` when the agent seat is available) and the seat's route, pointer support or the reason it has none in `capabilities.background_seat`. `capabilities.background_pointer` shows the GNOME pen route and its limits, or why there is none.

On GNOME Wayland (and KDE Plasma, below), background `click`, `drag` and `scroll` go through a virtual pen and a virtual touchscreen instead of the user's pointer ([#480](https://github.com/agent-sh/computer-use-linux/issues/480); the idea and the tested approach are [@Ondra-Zik](https://github.com/Ondra-Zik)'s). Mutter gives a tablet tool its own cursor and sends its events through the tablet protocol, not `wl_pointer`, so the user's mouse stays where it is. Clicks are pen taps (left), the upper barrel button (right) and the lower one (middle); `click_count` repeats them. GNOME 48 and later default the lower button to a right click and the upper one to a middle click, so before each action the server sets its own pen's button actions to match the buttons it presses, and resets them when the pen goes away. A drag is the pen tip pressed at the start, moved and lifted at the end. The pen leaves proximity after each action: libinput pairs a pen with a touchscreen and ignores that screen's touches while the pen is near, and that screen can be the user's. A scroll is a one-finger touch pan, 60 logical pixels per wheel notch (5 notches per page), split into strokes that stay inside the window and 48 pixels from the monitor's edges, where GNOME Shell starts its edge swipes; the finger rests before it lifts, so the app does not fling further. A window-relative point (`relative: true`) is mapped to capture pixels first. Before any input, the server checks through the GNOME Shell extension that the point is on the target window, on the workspace the user sees, and that no window stacked above it covers the point; both ends of a drag and every pan stroke must be on the window, and a pan always starts at the point. The results report the route as `gnome-pen` or `gnome-touch`. The devices need write access to `/dev/uinput`, as the uinput pointer does; without it, or without the extension, the call gets the notice and then focused input.

Limits:

- A pen tap or a touch focuses the window it lands on, as a click does, so the user's typing goes there after it. The result says when the keyboard focus moved.
- The window check sees windows, not GNOME Shell's own UI. The call is refused while the screen is locked, while no window has focus (the overview may be open), and when the target is not on the workspace of the focused window, but a Shell dialog, notification banner or open menu over the point is not seen.
- Mutter sends tablet events only to clients that support the tablet protocol (GTK 3 and 4, Qt, Chromium, Firefox and Xwayland do). Other clients never see the pen, and the call cannot tell: re-observe the window. This is also why the pen is not the default route: the uinput pointer reaches every client.
- A drag stays inside one window. A touch pan scrolls only where the app pans on touch.
- A rotated or flipped monitor turns a touchscreen's input with it, so the pan's device values undo that monitor's transform (mutter's `meta_monitor_manager_get_monitor_matrix`). Mutter also turns by a built-in panel's mounting quirk, which `DisplayConfig` does not report, so on such a panel (some tablets and convertibles) a pan can land off the point.
- The pen leaves proximity right after each action, so hover effects such as tooltips end with it.
- Mutter maps an unconfigured tablet across the whole layout, and an unconfigured touchscreen to the builtin panel. When a device maps elsewhere than the point needs, the server writes that device's `output` setting (`org.gnome.desktop.peripherals.tablet` or `.touchscreen`, at the path keyed by the devices' own vendor and product ids, `6375:7065` and `6375:7463`), waits for mutter's `org.gnome.Mutter.InputMapping` to confirm the new mapping, and resets the setting when the device goes away. No other device's setting is touched.
- The devices appear on first use and go away after ten idle minutes or when the server exits.

On KDE Plasma Wayland with KWin 6.3 or later the same route runs as `kwin-pen` and `kwin-touch`. KWin gives a tablet its own cursor from 6.3 (it tracks the tablet cursor itself and moves it whether or not the client under it supports tablets). KWin maps a tablet with no setting to the active output, which follows the user's pointer, and a touchscreen to the internal panel or the first output. So before input the server sets the pen's `mapToWorkspace` and the touchscreen's `outputName` (the output under the point) through `org.kde.KWin.InputDevice`, reads them back, and once the devices are gone removes what KWin wrote for them into `kcminputrc` (the groups keyed by these devices' vendor, product and name) with `kwriteconfig6`. The window check goes through KWin scripting: the point must be on the target, on the desktop and activity the user sees, not minimized or hidden, with no window, panel, popup or notification stacked above it. The call is refused while KWin shows the desktop or runs a full-screen effect such as the Overview (`org.kde.kwin.Effects.activeEffects`), and when another setting for the device moves where input lands (calibration, input or output area, rotation). A scroll reads the output's rotation with `kscreen-doctor` and undoes KWin's turn of the touchscreen (KWin turns by the rotation and leaves out a flip); without `kscreen-doctor`, or when its output cannot be read, there is no touch route. There is no route at all when KWin's `SyncWithMouse` tablet option (`kcminputrc` `[Tablet]`) is on, since it moves the user's pointer to where the pen was, when KWin runs with `KWIN_WAYLAND_EMULATE_TABLET`, which sends pen input over apps without tablet support through the user's pointer, or without `kreadconfig6` and `kwriteconfig6`.

Some clients mishandle a second `wl_seat` (Zed, [zed-industries/zed#66735](https://github.com/zed-industries/zed/issues/66735)); that is one more reason the sway seat exists only during a call. A menu the agent opens on sway closes when its call ends, since the seat that opened it goes away. While sway is in a binding mode other than `default`, background keys have no route, since the mode's bindings would take them.

### On-screen indicator

While an agent acts, the server drives `computer-use-linux-indicator`, a click-through overlay that shows what it is doing: a software cursor tinted per agent that glides to each coordinate `click`, `drag`, or `scroll` target and ripples on click (AT-SPI actions such as `perform_action`, `set_value`, and element clicks show in the pill without moving it, since no pointer moves); keycaps for `press_key` and a typing line for `type_text`; a glow along every screen edge; and a status pill such as *Claude is using your computer · click*. Pointer actions wait 350 ms so the cursor lands before the real input. While `screenshot` or `get_app_state` captures the screen, the overlay draws nothing, so agents never see it: not their own, not one shown for another agent, and not one that another agent starts mid-capture. This holds with `COMPUTER_USE_LINUX_INDICATOR=0` too, which only stops a server from showing its own actions. The capture waits for the compositor only when something was on screen. The agent name comes from the MCP client's `clientInfo`.

The server starts the indicator on the first action and it exits after ten idle minutes. It stays hidden between bursts of activity. Compositors with `wlr-layer-shell` use the shared-memory overlay. GNOME uses native Shell actors through the bundled extension. X11 sessions other than GNOME show no indicator. Run `setup_window_targeting` once, then log out and back in after installing or updating the extension. Both renderers use the same capture lock and acknowledgement protocol. Set `COMPUTER_USE_LINUX_INDICATOR=0` to turn it off.

Screenshot processing uses one blocking worker per server. Captures enter one pipeline before reading pixels, so concurrent requests do not queue decoded full-screen images. A source can contain up to 134,217,728 pixels; serial processing bounds decoded-image memory while letting MCP answer other requests during resizing and encoding. Session discovery is reused after a successful probe and refreshed when session variables change. Failed discovery is retried.

Captures require the shared capture lock and, when an overlay is running, its acknowledgement that it has hidden. A missing or invalid acknowledgement, a stalled socket, or a failed lock returns a capture error. Concurrent captures keep separate holds; their acknowledgements are exchanged in order.

### MCP safety contract

`computer-use-linux` is not a read-only data source. It can observe the local desktop and, when a mutating tool is called, can change real application state. The `tools/list` response includes MCP `ToolAnnotations` so hosts can surface this distinction before invocation:

| Class | Tools | Contract |
| --- | --- | --- |
| Read-only observation | `doctor`, `list_apps`, `list_windows`, `focused_window`, `get_app_state`, `get_tree_page` | `readOnlyHint=true`; may reveal app, window, accessibility, and screenshot contents. `get_app_state` may trigger the desktop screenshot portal prompt. Its `screenshot_file_path` file output creates a new file and never replaces one. |
| Local setup mutators | `setup_accessibility`, `setup_window_targeting`, `reset_portal_session` | `readOnlyHint=false`, `destructiveHint=false`, `idempotentHint=true`; modifies user desktop configuration by enabling accessibility or installing/enabling the GNOME window-targeting extension, or closes the RemoteDesktop portal session and deletes its saved grant. Sends no input. |
| UI state mutators | `activate_window`, `move_window`, `resize_window`, `scroll`, `screenshot` | `readOnlyHint=false`, `destructiveHint=false`; changes focus, geometry, or scroll position in the live desktop, or raises a window to capture it. `screenshot_file_path` file output creates a new file and never replaces one. |
| Desktop action mutators | `click`, `drag`, `press_key`, `type_text`, `perform_action`, `set_value`, `run_batch` | `readOnlyHint=false`, `destructiveHint=true`, `openWorldHint=true`; can trigger arbitrary actions in whatever local application is targeted. |
| Conditional notification | `complete_interaction` | Absent unless `COMPUTER_USE_LINUX_NOTIFY_ON_COMPLETE=1`; when enabled, `readOnlyHint=false`, `destructiveHint=false`, `idempotentHint=false`, `openWorldHint=true`. Sends a desktop notification. |
| Conditional host-code execution | `run_shell` | Absent unless `COMPUTER_USE_LINUX_ENABLE_SHELL=1`; when enabled, `readOnlyHint=false`, `destructiveHint=true`, `idempotentHint=false`, `openWorldHint=true`. Runs with the MCP server user's host permissions. |
| Conditional host-code execution | `js`, `js_reset` | Absent unless `COMPUTER_USE_LINUX_ENABLE_REPL=1` or `COMPUTER_USE_LINUX_REPL_ONLY=1`, and never registered over HTTP. `js` is `destructiveHint=true`, `openWorldHint=true`; `js_reset` is idempotent. Runs code as the MCP server user. |

Annotations are safety hints, not an authorization system. MCP hosts should still ask the user before calls that could submit, delete, send, purchase, overwrite, or otherwise commit state.

`run_shell` is an explicit trust-boundary opt-in, not a restricted command runner. Enabling it grants an approved MCP call the same file and network authority as the user running the server. The tool clears the ambient environment and inherits only a small desktop/runtime allowlist (`PATH`, home/user/locale fields, display/session-bus fields); additional variables must be supplied in the visible call payload. Commands use a fixed non-login `/bin/sh`, an existing canonical working directory, a 30-second default / 120-second hard timeout, process-group cleanup, and stderr audit records keyed by the command SHA-256 rather than command text. Collected streams up to 8 MiB are returned with a 512 KiB per-stream response cap and truncation flag; exceeding 8 MiB on either stream fails the call without partial output. These controls bound accidental leakage and runaway work; they do not make arbitrary shell code safe.

`js` is host code execution at the same trust level as `run_shell`. Enabling it lets the model run code as the user running the server. The worker starts with an empty environment, refuses code generation from strings, and passes Node's permission flag when the installed Node supports it. These are defence in depth, not a sandbox: Node's `vm` module is not a security mechanism. A cancelled or timed-out call kills the worker, and the next call starts a fresh one.

The binary also exposes the same capabilities from the CLI for scripting and debugging:

```
computer-use-linux mcp                                  # stdio MCP server
computer-use-linux mcp --listen 127.0.0.1:5200         # streamable HTTP MCP; needs COMPUTER_USE_LINUX_MCP_TOKEN
computer-use-linux doctor                               # JSON readiness report
computer-use-linux setup                                # enable AT-SPI
computer-use-linux guard-accessibility                  # explicit foreground GNOME accessibility guard
computer-use-linux setup-window-targeting               # install GNOME Shell extension
computer-use-linux apps
computer-use-linux state [APP_NAME]
computer-use-linux screenshot                           # JSON screenshot summary
computer-use-linux windows
```

## Support matrix

Validated manually on Ubuntu 25.10 (GNOME Shell 50.1, Wayland). niri window listing and exact focus were also validated on Ubuntu 26.10 (development), niri 26.04, with a single 2x output, through both CLI and direct IPC. Other compositor backends are implemented and covered by parser / contract tests, but real desktop behavior still depends on each session exposing its expected control API.

| Desktop/session | Window backend | Notes |
| --- | --- | --- |
| GNOME Wayland | GNOME Shell extension first, `org.gnome.Shell.Introspect` fallback, then AT-SPI | Full target. The extension provides exact window activation when GNOME blocks native introspection; Introspect can list windows and verify the current app; AT-SPI only lists windows and names the focused one, without positions, sizes or workspaces, and misses apps without accessibility support; activating a window requires the extension., or Alt+Tab when you turn it on (see [GNOME without the extension](#gnome-without-the-extension)). |
| GNOME X11 | `org.gnome.Shell.Introspect`, then generic X11/EWMH | AT-SPI works; keyboard input prefers `xdotool`/XTEST so the live XKB layout resolves keys correctly. Scroll uses xdotool wheel buttons so GTK 3 does not drop the event after a pointer warp. |
| KDE Plasma / KWin | temporary KWin DBus scripting | Lists and focuses windows through Plasma 5 or 6 `org.kde.KWin` scripting APIs when the session bus exposes them. IDs are derived from the KWin window UUID, stay the same for a window across calls, and fit JavaScript integers. |
| Hyprland | `hyprctl clients -j`, with the focused window from `activewindow -j`; focus through the Lua `hl.dsp.focus` dispatcher, then `focuswindow` | Requires `hyprctl` in the desktop session. With `COMPUTER_USE_LINUX_HYPRLAND_BACKGROUND=1`, targeted keyboard input uses `send_key_state` and targeted capture uses `grim -T`, so neither focuses the window. |
| niri | `niri msg` with a direct JSON IPC fallback | Lists toplevels and focuses exact window IDs. When the host does not pass `NIRI_SOCKET`, the server reads it from its parent processes or the systemd user environment; without it, discovery requires an unambiguous socket matching `WAYLAND_DISPLAY`. The fallback works without the `niri` binary. Missing positions remain `null`; bounds are omitted if output scaling is unknown or mixed. When no screenshot backend is forced, the `screenshot` tool and `screenshot_after="window"` use niri's `screenshot-window` action by window id without usable bounds; each capture shows a desktop notification and replaces the clipboard, which is restored only if it still holds the captured PNG. Read-only `get_app_state` keeps refusing without bounds. |
| Umbriel | `umbriel windows --json` and `umbriel msg window-focus` | Lists toplevels with pids and focuses exact window IDs through the `umbriel` CLI, which needs `UMBRIEL_SOCKET` (passed by the host, read from the session's environment, or found as `umbriel-$WAYLAND_DISPLAY.sock` in `XDG_RUNTIME_DIR`). IDs are the first 52 bits of Umbriel's window id, so they fit JavaScript integers. Windows on a workspace that is not shown are `hidden`. Screenshots use `dms screenshot all` when the DMS shell is installed, or `grim -` (scaling the whole logical layout by the greatest output scale factor, clamped to at least 1.0) so every output is captured, including mixed-DPI layouts; without either, the portal captures one output and uinput pointer coordinates are placed inside the whole layout. With `raise_window=false` and `grim` installed (and no screenshot backend forced), unfocused, occluded, or hidden-workspace windows are captured directly via `grim -T` (`umbriel-grim-toplevel`) and scaled to capture-space bounds when available. Bounds are scaled to capture pixels with `umbriel outputs --json`: always with one enabled output, and with several while captures cover every output (omitted in the single-output portal fallback). Validated on Umbriel 0.1.0 (two stacked 2880x1800 outputs at 1.8) and Umbriel 1.1.0 (mixed-DPI 2560x1440 at 1.0 beside 2048x1280 at 1.25). |
| i3, Sway | `i3-msg`, or `swaymsg` when i3 is not installed; on i3, optional `xprop` for PID hydration | Lists and focuses windows over the active i3 or Sway IPC socket. On Sway this covers native Wayland and Xwayland windows, with pids from the tree, and bounds scaled to capture pixels when every output has the same scale (left out with mixed scales). The socket is the first of `I3SOCK` and `SWAYSOCK` that names a socket file, then the newest i3 socket, then the newest Sway socket in `XDG_RUNTIME_DIR`. X11 windows keep their X11 id; a native Wayland window on Sway gets 2^32 plus its container id, so the two never collide. |
| labwc with Selkies IPC | `$XDG_RUNTIME_DIR/labwc.sock` | Requires the Selkies IPC patch; stock labwc has no such socket. Lists windows and focuses unique app-id/title matches through `wlr-foreign-toplevel-management`. IDs include pid, app id and title, fit JavaScript integers, and change when the title changes. Ambiguous windows are rejected. Bounds are omitted because the IPC does not expose output scaling. |
| COSMIC Wayland | `computer-use-linux-cosmic` helper | Installed automatically by `./install.sh`, `cargo install`, and npm. For custom/manual layouts, put the helper next to the main binary, on `PATH`, or point `COMPUTER_USE_LINUX_COSMIC_HELPER` at it. The on-screen indicator was validated here (three outputs, mixed fractional scaling). |
| Other wlroots compositors (stock labwc, phoc, river-classic) | `zwlr_foreign_toplevel_manager_v1` on `WAYLAND_DISPLAY` | Lists toplevels with title, app id, and activated/minimized state, and focuses unique app-id/title matches. The protocol reports no pids or bounds. IDs derive from the app id and title, fit JavaScript integers, and change when the title changes; windows sharing both are rejected for exact focus. On Sway it answers only when the i3 backend does not: when neither `i3-msg` nor `swaymsg` is installed, the IPC socket cannot be reached, or it lists no windows. Compositors that do not advertise the protocol, such as Cage, are not supported. |
| Generic X11 / XFCE / other EWMH WMs | `wmctrl` plus `xprop` | Lists, focuses, moves, and resizes windows; keyboard input prefers `xdotool`/XTEST, and scroll uses xdotool wheel buttons. Window origins are read from the X server, since `wmctrl -lG` counts the frame offset twice. |

### GNOME without the extension

Without the bundled extension the server can list windows but not activate one, because GNOME Shell gives other programs no call for it. With `COMPUTER_USE_LINUX_GNOME_ALT_TAB=1` it does what a person does: it presses Alt+Tab through the RemoteDesktop portal until AT-SPI reports the target as the active window. The first activation of each server process shows the portal's permission dialog. When it can't confirm the target, no input is sent and the error names the window that is active. With the extension running, this is never used.

- It is slower, and other windows come to the front on the way. It starts only when nothing was touched for a second, and the server's own last input counts too.
- It can't reach every window: Alt+Tab leaves out other workspaces when `current-workspace-only` is set, and does nothing when its shortcut was changed or the focused app takes it. It gives up after 20 seconds, at a dialog of the target's app that keeps the focus, or when two Alt+Tabs in a row focus no window in the list.
- A target that fits several windows is refused with the id, `app_id` and pid of each.
- It stops when the user touches the mouse or keyboard, when the screen is locked, or when GNOME doesn't answer about either. A key pressed while Alt is down still goes to GNOME's switcher, where `q` quits the selected app and `w` or `F4` can close a window. A single tapped key often goes unnoticed; typing on does stop it.
- Input goes only to a window that this server saw become active with its own portal keyboard connected. So the first use of a window that is already active switches away from it and back.
- Apps without accessibility support aren't listed, so `press_key` and `type_text` still need a window target. Background input, window screenshots, window-relative coordinates, `move_window` and `resize_window` need the extension.

If you run on a desktop not covered above, or a covered backend does not come up cleanly, please open an issue with the output of `computer-use-linux doctor`.

## Install

`./install.sh`, `cargo install`, the npm wrapper, and the Claude/Codex plugin launcher all install `computer-use-linux`, `computer-use-linux-cosmic` (COSMIC Wayland helper), and `computer-use-linux-indicator` (on-screen activity overlay) together automatically. Only manual prebuilt-binary installs need you to download all three release assets.

### Option A: `./install.sh` from a clone

Installs system packages on Debian/Ubuntu, Fedora/RHEL-like, Arch-like, or Artix systems; installs Rust if needed; builds all three release binaries (`computer-use-linux`, `computer-use-linux-cosmic`, and `computer-use-linux-indicator`); installs them to `~/.local/bin`; configures `ydotoold` as a systemd user service when available; enables GNOME AT-SPI settings when running under GNOME; and installs the bundled GNOME Shell extension on GNOME Wayland.

```bash
git clone https://github.com/agent-sh/computer-use-linux
cd computer-use-linux
./install.sh
# log out and back in if the GNOME extension was newly installed
computer-use-linux doctor | jq .readiness
```

`ydotool` is an optional fallback. On X11, the installer includes `xdotool` as the required keyboard backend. If ydotool is unavailable from the configured repositories, the installer continues, but `doctor` still requires a keyboard-capable RemoteDesktop portal or `wtype` (on compatible compositors) on Wayland, or xdotool on X11; direct uinput provides absolute pointer input only. On non-systemd hosts, automatic `ydotoold` service setup is skipped and the installer prints a command suitable for a per-user supervisor. For an unrecognized distro, pass `--package-manager apt|dnf|pacman`; `--force-unknown-distro` auto-selects only when exactly one of those managers is available.

### Option B: `cargo install` (Rust binaries, no system setup)

Installs all three Rust binaries from crates.io. You still handle the system-level pieces yourself: AT-SPI, desktop portals, the optional `ydotoold` fallback, and the GNOME extension if you need the GNOME Wayland exact-focus backend.

```bash
cargo install computer-use-linux
computer-use-linux doctor
```

For unreleased changes from `main`, install directly from Git:

```bash
cargo install --git https://github.com/agent-sh/computer-use-linux
```

Then, as needed:

```bash
sudo apt install ydotool at-spi2-core         # ydotool 1.0.3+ when using this fallback
sudo apt install wtype                        # optional Unicode typing on wlroots/Hyprland Wayland
systemctl --user enable --now ydotool          # only when doctor selects ydotool (Ubuntu's unit name)
computer-use-linux setup                      # gsettings AT-SPI bridge
computer-use-linux setup-window-targeting     # GNOME Shell extension
```

### Option C: npm wrapper (binary download)

Good for users who already have Node.js and want a no-Rust install. The package is `@avifen/computer-use-linux`; `@agent-sh/computer-use-linux` stays at 0.7.64 and gets no further releases for now. The npm package downloads and verifies the matching `computer-use-linux`, `computer-use-linux-cosmic`, and `computer-use-linux-indicator` binaries during install, or on first launch when npm skipped the install script (npm 12 does for scripts it was not told to allow). The wrapper wires `COMPUTER_USE_LINUX_COSMIC_HELPER` and `COMPUTER_USE_LINUX_INDICATOR_BIN` to the bundled helpers automatically.

```bash
npm install -g @avifen/computer-use-linux
computer-use-linux doctor
```

You will still need AT-SPI enabled (`computer-use-linux setup`) and one input backend reported ready by `doctor`. Start `ydotoold` only when using the ydotool fallback.

### Option D: prebuilt binaries

Linux x86_64 / aarch64 builds are published with each tag. Each binary ships a `.sha256` next to it.
The `-gnu` builds need glibc 2.28 or newer; the `-musl` builds (`target=x86_64-unknown-linux-musl`) are statically linked for musl distributions such as Alpine.

- Latest release: <https://github.com/agent-sh/computer-use-linux/releases/latest>

```bash
(
  set -e
  target=x86_64-unknown-linux-gnu
  base=https://github.com/agent-sh/computer-use-linux/releases/download/v0.7.67
  for binary in computer-use-linux computer-use-linux-cosmic computer-use-linux-indicator; do
    asset="$binary-$target"
    curl -fsSLO "$base/$asset"
    curl -fsSLO "$base/$asset.sha256"
    sha256sum -c "$asset.sha256"
  done
  for binary in computer-use-linux computer-use-linux-cosmic computer-use-linux-indicator; do
    install -D -m 0755 "$binary-$target" "$HOME/.local/bin/$binary"
  done
)
```

You will still need AT-SPI enabled (`computer-use-linux setup`) and one input backend reported ready by `doctor` (start `ydotoold` only when using the ydotool fallback).

## Wire it into your MCP host

The binary speaks MCP over stdio through `rmcp` 3.5, or over streamable HTTP with `mcp --listen` (see [Generic MCP client](#generic-mcp-client)). It answers `initialize` with the client's protocol version when that is 2024-11-05, 2025-03-26, 2025-06-18 or 2025-11-25, and with 2025-11-25 for any other. 2026-07-28 clients skip `initialize`: they send `server/discover` and carry the version in each request's `_meta`, on stdio or HTTP. For stdio, pass `mcp` as the only argument; everything else is configured through MCP tool calls.

### Claude Code and Codex plugin

This repo is a plugin marketplace for both Claude Code and Codex. The plugin
registers the MCP server and ships the `computer-use-linux` skill. On first
start it downloads the release binaries pinned to the plugin version, checks
each against its published `.sha256`, and caches them under
`~/.cache/computer-use-linux/plugin/`. The download runs in a detached
process, main binary first: the server starts once its own binary is verified,
and the COSMIC helper and the indicator follow in the background. A start that
times out on a slow link leaves the download running, and an interrupted
download resumes where it stopped at the next start. After a plugin update, a
start whose new version cannot be downloaded, or is not ready within
`COMPUTER_USE_LINUX_PLUGIN_UPDATE_WAIT` seconds (default 5), runs the newest
cached version, and a later start picks up the new one. Until a version is
complete, its download log is
`~/.cache/computer-use-linux/plugin/.partial-v<version>/fetch.log`. It needs
`curl` or `wget`, and nothing else is installed.

Claude Code:

```bash
claude plugin marketplace add agent-sh/computer-use-linux
claude plugin install computer-use-linux@computer-use-linux
```

Codex CLI:

```bash
codex plugin marketplace add agent-sh/computer-use-linux
codex plugin add computer-use-linux@computer-use-linux
```

Start a new session afterwards. To run your own build instead of the pinned
release, set `COMPUTER_USE_LINUX_BIN` to its path in the host's environment.
System setup (`computer-use-linux setup`, `setup-window-targeting`, ydotoold)
still applies; ask the agent to run the `doctor` tool to see what is missing.
Codex passes only a short allowlist of environment variables to MCP servers,
so the Codex manifest forwards the desktop session variables, the
[server settings](#environment-variables), and every variable the Pi extension
passes, such as the GLib and loader paths `gsettings` reads. Codex Desktop's
Linux build already bundles Computer Use; do not install both there.

### Codex Desktop (Linux build)

[`codex-desktop-linux`](https://github.com/avifenesh/codex-desktop-linux) includes a native `computer-use-linux` feature that embeds and stages this backend inside the app's unified Computer Use plugin. Enable `computer-use-linux` via `make setup-native` (or in `linux-features/features.json` followed by `make install-native`), then toggle **Settings → Computer use → Any App** in the desktop app. Do not register a second standalone `computer-use-linux` MCP server inside Codex Desktop when the native feature is enabled.

### Claude Code (CLI)

The plugin above is the simplest route. To wire a binary you installed yourself, use the `claude mcp add` command to register the binary as a stdio MCP server. Pick a scope:

- `--scope user`: available across all projects for your user.
- `--scope project`: written to `.mcp.json` at the project root for team sharing.
- `--scope local` (default): only the current project, stored in `~/.claude.json`.

```bash
# User-wide install (recommended for desktop control)
claude mcp add --scope user computer-use-linux -- computer-use-linux mcp

# Verify the server is registered and reachable
claude mcp list
```

If `computer-use-linux` is not on `PATH`, pass the absolute path (e.g. `~/.local/bin/computer-use-linux`). Inside a Claude Code session, run `/mcp` to confirm the tools are loaded.

### GitHub Copilot CLI

Install the binary first using one of the methods above, then register it with
Copilot CLI from your logged-in Linux desktop session:

```bash
copilot mcp add computer-use-linux \
  --env COMPUTER_USE_LINUX_ENABLE_SHELL=0 \
  -- computer-use-linux mcp
copilot mcp get computer-use-linux
```

This adds a user-scoped MCP entry; it does not install the backend or configure
desktop permissions. If the binary is not on `PATH`, use its absolute path
after `--`. Avoid registering a second controller if a plugin already supplies
this server.

Start a new Copilot session and use `/mcp` to confirm that the server's tools
are loaded. Ask for the `doctor` tool first, then test one non-sensitive app
with a specific target and visible-result check. Complete portal permission
dialogs yourself. A ready doctor report is not capture/control permission;
screenshots and app text can enter the model's context.

To remove only this registration:

```bash
copilot mcp remove computer-use-linux
```

These commands were checked with Copilot CLI 1.0.112. For other clients, use the
generic stdio configuration below.

### Claude Desktop

Edit `~/.config/Claude/claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "computer-use-linux": {
      "command": "computer-use-linux",
      "args": ["mcp"]
    }
  }
}
```

Restart Claude Desktop. The tools should appear in the tools list.

### Pi Coding Agent

```bash
pi install npm:@avifen/computer-use-linux
```

To migrate an existing Pi package from the old name, run `pi remove npm:@agent-sh/computer-use-linux`, then `pi install npm:@avifen/computer-use-linux`. Restart Pi or run `/reload`. The package exposes one small loader initially;
the real tools keep their upstream schemas and are enabled only when Computer
Use is needed:

Native tools require Pi 0.84.4 or newer (Node.js 22.19 or newer). The
standalone npm CLI wrapper continues to support Node.js 18 or newer.

```
computer_use_linux_tools({ tools: ["doctor", "list_windows"] })
computer_use_linux_doctor({})
computer_use_linux_list_windows({})
```

You can also search by capability:

```
computer_use_linux_tools({ query: "observe a window and click a control" })
```

Codemode scripts receive `{ text, images, isError }`. Each image is an MCP image
block that can be passed directly to `image()`:

```js
const result = await tools.computer_use_linux_screenshot({});
if (result.isError) throw new Error(result.text);
text(result.text);
for (const block of result.images) image(block);
```

With `codemode.mode` set to `"only"`, Pi hides active tools from the model and
lists them in the codemode section of the prompt. Tools the loader enables are
hidden from the call that enables them, not only from the next prompt, so call
them from codemode scripts. This keeps the history that Pi sends unchanged, so
Anthropic keeps the earlier thinking blocks.

No separate MCP adapter or manual MCP configuration is required. When npm
skipped the package's install script (npm 12 does for scripts it was not told
to allow), the first real tool call downloads the binary. Pi starts one
computer-use-linux process lazily on the first real tool call, reuses it for the
session so accessibility snapshots remain valid, serializes desktop actions,
and closes it on reload, session switch, or exit. See the
[Pi setup guide](skills/computer-use-linux/references/pi-setup.md) for migration
from older adapter-based installs.

### Hermes Agent

Install the companion Hermes skill so Hermes has the desktop-specific runbook:

```bash
hermes skills tap add agent-sh/computer-use-linux
hermes skills install agent-sh/computer-use-linux/computer-use-linux
```

The skill is optional but recommended for Hermes users. It teaches Hermes how to install, configure, verify, and call the Linux desktop MCP safely. It follows the same `skills/<name>/SKILL.md` tap layout used by Hermes community skills.

Then add the stdio MCP server:

```bash
hermes mcp add computer-use-linux --command computer-use-linux --args mcp
hermes mcp test computer-use-linux
hermes mcp configure computer-use-linux
```

`configure` opens Hermes' tool-selection UI for the server. The generated config holds `command`, `args` and `enabled`, plus `tools.include` when you pick a subset of tools. Hermes defaults to a 300-second tool-call timeout and a 60-second connect timeout; add `timeout` or `connect_timeout` under the server to change them.

```yaml
mcp_servers:
  computer-use-linux:
    command: computer-use-linux
    args: ["mcp"]
    enabled: true
```

Subagents keep the parent's MCP tools by default (`delegation.inherit_mcp_toolsets`).

If you installed the binary somewhere that is not on `PATH`, pass the absolute path as `--command`.

Restart Hermes after editing the config. Hermes registers the tools as `mcp_computer_use_linux_<tool>` and creates the `mcp-computer-use-linux` runtime toolset.

You can verify both sides before asking Hermes to use the desktop:

```bash
computer-use-linux doctor | jq .readiness
hermes skills inspect agent-sh/computer-use-linux/computer-use-linux
hermes chat --toolsets mcp-computer-use-linux -q "List the current desktop windows."
```

For one-off installs without adding the tap first, Hermes also accepts `hermes skills install agent-sh/computer-use-linux/skills/computer-use-linux`.

### Generic MCP client

Spawn the binary with `["mcp"]` as the argv tail. It speaks MCP (JSON-RPC over stdio) through rmcp, with the protocol versions [listed above](#wire-it-into-your-mcp-host); capability discovery happens through `tools/list` and the `doctor` tool. `mcp --listen ADDR:PORT` serves the same protocol over streamable HTTP at `/mcp` instead; without `--listen` no socket is opened. It needs a bearer token from the file named by `COMPUTER_USE_LINUX_MCP_TOKEN_FILE` (for example a mounted Kubernetes Secret) or from `COMPUTER_USE_LINUX_MCP_TOKEN`. Prefer the file, because a token in `COMPUTER_USE_LINUX_MCP_TOKEN` stays readable in `/proc/<pid>/environ` while the server runs, even though child processes do not inherit it. Clients send `Authorization: Bearer <token>`; a missing or wrong token gets 401. `localhost`, `127.0.0.1` and `::1` are always accepted as the `Host`. A bind that is not loopback, including `0.0.0.0` and `[::]`, needs each name clients use as `--allowed-host NAME` (repeatable, any port, case-insensitive); another `Host` gets 403. Any request with an `Origin` header gets 403, because browser clients are not supported. `--listen` refuses to start while `COMPUTER_USE_LINUX_ENABLE_SHELL=1`. Over HTTP, every `get_tree_page` call, and `click`, `scroll`, `set_value` and `perform_action` calls that pick an element by `element_index` or selector, must pass the `snapshot_id` of the caller's latest `get_app_state` or `include_tree` result; calls by `element_identifier` or capture-space `x`/`y` do not. Clients share one cached tree, so two clients that alternate `get_app_state` refuse each other's ids; call `get_app_state` again after a refusal. `screenshot_file_path` is refused over HTTP, so remote clients always get screenshots inline. Responses may be SSE (`text/event-stream`). 2024-11-05 and 2025 clients get sessions; 2026-07-28 requests run stateless. SIGTERM and SIGINT stop the listener cleanly with exit status 128 plus the signal number, and a connection that does not send its request headers within 10 seconds is closed. The port is plain HTTP: put TLS in front (service mesh, ingress or sidecar) when it leaves the host. The server normally needs no other MCP-specific configuration, but desktop runtime environment still matters (`DBUS_SESSION_BUS_ADDRESS`, `XDG_RUNTIME_DIR`, portals, AT-SPI, `ydotoold`, and optionally `COMPUTER_USE_LINUX_COSMIC_HELPER`). Idle sessions expire after an hour. A `404 Session not found` means the session expired, so initialize again; the cached tree and its `snapshot_id` survive re-initializing.

### Selkies containers (linuxserver.io)

linuxserver.io's Selkies desktop images (`webtop`, `chrome`, and others) can run the server inside the container, with the host's MCP client connecting over stdio through `docker exec`. Start the container with `PELORUS=true` so pixelflux serves screenshots and input. A small launcher joins the desktop session, because `docker exec` starts outside it. See the [Selkies container guide](skills/computer-use-linux/references/selkies-setup.md).

## First-run checklist

1. **Run `doctor`.**

   ```bash
   computer-use-linux doctor | jq .readiness
   ```

   Aim for `can_register_mcp_tools`, `can_build_accessibility_tree`, `can_send_development_input`, and `can_query_windows` all `true`, with an empty `blockers` array. Doctor lists detected screenshot routes in `capabilities.screenshot`, but does not take a screenshot or request consent. Detected routes are always `screenshot_capture_status: "unverified"` and `can_capture_screenshots: false` in a doctor report. `get_app_state` records the result of its requested raw capture as `verified` or `failed`; only `verified` sets `can_capture_screenshots: true` in that response. If no route is detected, the status is `unavailable`. An unverified capture is a warning, not an installation blocker. A `get_app_state` call with `include_screenshot: false` does not test capture: the status stays `unverified`, and the warning and next step say the request skipped capture, so a tree-only task needs no screenshot. `last_screenshot_capture` in the readiness block reports the latest raw capture the server attempted, from any tool, as `ok`, `source` and `age_seconds`. It is history, not a new check: permissions can change after it.

2. **If `accessibility.at_spi_bus.ok = false`**, run `computer-use-linux setup` (or call the `setup_accessibility` MCP tool). This sets:
   - `org.gnome.desktop.interface toolkit-accessibility true`

   You may need to restart toolkit-using apps for the change to take effect.

3. **If `windowing.can_list_windows = false`**, inspect `doctor.windowing.backends`. On GNOME Wayland, run `computer-use-linux setup-window-targeting` (or call `setup_window_targeting`) to install the bundled `computer-use-linux@avifenesh.dev` Shell extension, then log out and back in so GNOME Shell loads it. On KDE, Hyprland, niri, i3, Sway, COSMIC, labwc and other wlroots compositors, or generic X11, install or expose the matching compositor tool/helper shown in the backend details.

4. **Verify screenshot capture.** Call `get_app_state` or run `computer-use-linux screenshot`. The Screenshot portal may request consent for the caller's app ID. On GNOME, that dialog can be rejected when the app ID does not match the focused app. A detected portal interface alone does not prove capture permission. Inspect the full backend error and the desktop portal logs if capture fails; `gnome-screenshot` is an optional fallback when GNOME Shell or portal calls are denied; on Sway, Hyprland, niri, river and labwc, `grim` is tried first when installed.

5. **If doctor selects ydotool, confirm ydotool 1.0.3+ and `ydotoold` are running.**

   ```bash
   systemctl --user status ydotoold   # install.sh's unit; Ubuntu's package names it ydotool
   ```

   Its socket should appear at `/run/user/$UID/.ydotool_socket`.

## Environment variables

Most setups need none of these: the server and installers detect backends and paths. They exist for overriding auto-detected paths and input backends.

**Server runtime** (set in the MCP host's environment):

| Variable | Effect |
| --- | --- |
| `COMPUTER_USE_LINUX_NOTIFY_ON_COMPLETE` | Set exactly to `1` to expose the optional `complete_interaction` notification tool. Requires `notify-send` and a desktop notification service; disabled by default. |
| `COMPUTER_USE_LINUX_COSMIC_HELPER` | Path to the `computer-use-linux-cosmic` helper when it isn't next to the binary or on `PATH`. |
| `COMPUTER_USE_LINUX_INDICATOR` | Set to `0` (or `false`/`off`/`no`) to turn off the on-screen indicator. On by default. |
| `COMPUTER_USE_LINUX_INDICATOR_BIN` | Path to the `computer-use-linux-indicator` overlay when it isn't next to the binary or on `PATH`. |
| `COMPUTER_USE_LINUX_INDICATOR_HIDE_TEXT` | Set exactly to `1` to mask all typed text and keycaps in the indicator. `set_value` values are always masked. |
| `COMPUTER_USE_LINUX_AGENT_NAME` | Name shown in the indicator instead of the one derived from the MCP client's `clientInfo`. |
| `CU_DISABLE_ABS_POINTER` | Set exactly to `1` to disable the uinput absolute pointer. Wayland coordinate actions then need the RemoteDesktop portal; they refuse input rather than use ydotool's relative-motion approximation. Native X11 fallback is unchanged. |
| `COMPUTER_USE_LINUX_FORCE_PORTAL_POINTER` / `…_KEYBOARD` | Set exactly to `1` to prefer the RemoteDesktop portal on Wayland, skipping auto-detection. Pointer forcing skips the absolute uinput backend. Forced ydotool or XTEST keyboard overrides take precedence; KDE literal text keeps its clipboard route. Portal startup and text conversion failures return errors without replaying through ydotool. |
| `COMPUTER_USE_LINUX_PORTAL_SCROLL_INVERT` | Set to `1` to reverse vertical scrolling through the RemoteDesktop portal. Defaults to normal direction on both GNOME and KDE Plasma; horizontal direction is unchanged. |
| `COMPUTER_USE_LINUX_DEVTOOLS` | The loopback DevTools port of a browser you started with `--remote-debugging-port`, or the absolute path of its `DevToolsActivePort` file. With it, `type_text` and `press_key` with `browser_tab` type into that browser's tabs without focusing it. The server connects only to 127.0.0.1 and never starts a browser. Unset, `browser_tab` calls are refused. See [Background keyboard delivery](#background-keyboard-delivery). |
| `COMPUTER_USE_LINUX_GNOME_ALT_TAB` | Set exactly to `1` to let the server switch windows with Alt+Tab on GNOME Wayland without the Shell extension. Off by default: it raises other windows on the way and holds Alt. See [GNOME without the extension](#gnome-without-the-extension). |
| `COMPUTER_USE_LINUX_HYPRLAND_BACKGROUND` | Set exactly to `1` on Hyprland to work on a window without focusing it. `type_text` and `press_key` calls that name a target window send keys to it through Hyprland's `send_key_state` dispatcher instead of focusing it and typing, and `get_app_state` and `screenshot` capture an unfocused target alone with `grim -T` instead of raising it or using the portal. So does `screenshot_after: "window"` when the call names the target by `window_id`. The user's focus, cursor and workspace do not change, so the target can sit on a hidden workspace. Text is mapped for a US layout: other keymaps and characters outside printable ASCII, tab and newline are refused before any key is sent. Browser accelerators such as Ctrl+R are ignored by an unfocused Chromium. Unset, input focuses the target as before. |
| `COMPUTER_USE_LINUX_PERSIST_REMOTE_DESKTOP` | Set exactly to `1` to ask the RemoteDesktop portal to remember pointer and keyboard grants across processes. The first dialog still appears (on GNOME the remember box starts checked). Later processes reuse the single-use restore token from `Start`, stored mode `0600` under `$XDG_STATE_HOME/computer-use-linux/` (or `~/.local/state/computer-use-linux/`). Pointer, keyboard, and keyboard+clipboard tokens are separate. `reset_portal_session` deletes them (the pointer token by default). Needs interface version 2. Unset, every new process is prompted. No effect when input is not using the portal. |
| `COMPUTER_USE_LINUX_FORCE_YDOTOOL_POINTER` / `…_KEYBOARD` | Set exactly to `1` to always route pointer / keyboard through `ydotool`, skipping the portal and KDE clipboard paths; pointer forcing also skips the absolute uinput backend and native-X11 `xdotool` clicks, scrolls and drags. Coordinate pointer actions on Wayland then refuse input because ydotool cannot position them accurately; scrolling at the current pointer remains available. |
| `YDOTOOL_SOCKET` | Explicit ydotool socket path. When unset, only an owner-only `.ydotool_socket` in the user's private runtime directory is accepted; the legacy shared `/tmp/.ydotool_socket` is never selected automatically. Setting this variable is an operator trust override for custom layouts. |
| `COMPUTER_USE_LINUX_FORCE_XDOTOOL_KEYBOARD` | Set exactly to `1` to prefer `xdotool`/XTEST keyboard input when `DISPLAY` is available. `COMPUTER_USE_LINUX_FORCE_YDOTOOL_KEYBOARD=1` takes precedence. |
| `COMPUTER_USE_LINUX_XDOTOOL_TYPE_DELAY_MS` | Per-character delay for `xdotool type` in milliseconds (default `12`). `0` is faster but can deliver characters out of order on some X servers. |
| `COMPUTER_USE_LINUX_SCREENSHOT_BACKEND` | Force a single screenshot backend, skipping the fallback chain. Accepts `gnome-extension` (silent: no shutter sound or flash, needs the bundled GNOME Shell extension), `gnome-shell`, `portal`, `x11`, `gnome-screenshot`, `grim`, or `pixelflux`. `x11` works only on a native X11 session. `grim` works on Wayland compositors that implement wlr-screencopy (Sway, Hyprland, niri, river, labwc), where it is also tried ahead of the DBus routes when installed. `pixelflux` needs `PIXELFLUX_CU` and `PIXELFLUX_CU_TOKEN`. Pin `gnome-screenshot` for background/systemd contexts where the GNOME Shell and portal DBus paths are denied. |
| `PIXELFLUX_CU` | Loopback port of a Selkies pixelflux computer-use server (`5000` or `127.0.0.1:5000`). With `PIXELFLUX_CU_TOKEN`, screenshots try pixelflux before the other backends, and click, scroll, drag, press_key, and type_text go there without a portal prompt. A closed port falls through. A server error does not. Anything other than loopback is ignored. |
| `PIXELFLUX_CU_TOKEN` | Bearer token for `PIXELFLUX_CU`. Never logged. Both variables must be set. |
| `COMPUTER_USE_LINUX_MCP_TOKEN_FILE` | Path of a file holding the `mcp --listen` bearer token, such as a mounted Kubernetes Secret. Surrounding whitespace is trimmed. Setting both this and `COMPUTER_USE_LINUX_MCP_TOKEN` is an error. |
| `COMPUTER_USE_LINUX_MCP_TOKEN` | The `mcp --listen` bearer token, when no token file is used. Clients send `Authorization: Bearer <token>`. The token is never logged, and both variables are removed from the environment so child processes do not inherit them. Prefer `COMPUTER_USE_LINUX_MCP_TOKEN_FILE`: a token passed here stays readable in `/proc/<pid>/environ` for the server's lifetime. |
| `COMPUTER_USE_LINUX_ENABLE_SHELL` | Set exactly to `1` before starting the MCP server to register the destructive `run_shell` tool. Unset by default. Do not enable for untrusted or unattended MCP hosts. |
| `COMPUTER_USE_LINUX_ENABLE_REPL` | Set exactly to `1` to register `js` and `js_reset` next to the other tools on stdio. Unset by default. This lets the model run code as you, like `COMPUTER_USE_LINUX_ENABLE_SHELL=1`. Ignored over HTTP. |
| `COMPUTER_USE_LINUX_REPL_ONLY` | Set exactly to `1` to register only `js` and `js_reset` on stdio; every other tool stays reachable through the `desktop` API. Same trust as `COMPUTER_USE_LINUX_ENABLE_REPL`. Ignored over HTTP. |
| `COMPUTER_USE_LINUX_NODE_BIN` | Node.js binary for the `js` worker. Default: the first `node` on `PATH`, then `~/.local/bin`, Linuxbrew, `/usr/local/bin` and `/usr/bin`. |

**Build-time identity overrides** (set while compiling a downstream embedded
bundle): `CUL_GNOME_EXTENSION_UUID`, `CUL_DBUS_SERVICE`, and
`CUL_DBUS_OBJECT_PATH` replace the default standalone GNOME Shell extension
UUID and DBus endpoint in both the Rust probes and the generated extension
files. `CUL_CALLER_EXECUTABLE_PREFIX` replaces `computer-use-linux`, the
file name prefix of the executables the generated extension serves, for a
bundle that renames its binaries.

**npm wrapper** (set during `npm install`, or before running). The package's install script downloads the release binaries. When npm skipped it (npm 12 runs only install scripts it is told to allow), the wrapper runs the same download on first launch, with its output on stderr. A download that receives no data for 30 s fails:

| Variable | Effect |
| --- | --- |
| `COMPUTER_USE_LINUX_BIN` | Run this binary instead of the bundled one. The CLI wrapper and the plugin launcher use the path as given and fail if it does not exist. The Pi extension uses it only when it is an absolute path to an executable. |
| `COMPUTER_USE_LINUX_TIMEOUT_MS` | Pi native tools only: per-call timeout in milliseconds (default `60000`). Raise it for `run_shell` calls with `timeout_seconds` above 60. |
| `COMPUTER_USE_LINUX_PLUGIN_UPDATE_WAIT` | Seconds the Claude Code and Codex plugin launcher waits for a newly pinned version to download before it starts the newest cached version instead (default 5). With no cached version it waits for the download. |
| `COMPUTER_USE_LINUX_DOWNLOAD_BASE` | Override the GitHub release base URL the installer downloads from (mirrors, air-gapped hosts). |
| `COMPUTER_USE_LINUX_SKIP_DOWNLOAD=1` | Skip the binary download entirely, at install and at first launch. |
| `COMPUTER_USE_LINUX_LOCAL_BINARY` / `…_LOCAL_COSMIC_HELPER` / `…_LOCAL_INDICATOR` | Install from a local build instead of downloading (used by CI and local testing). |

## Architecture

- **Accessibility tree**: [`atspi`](https://crates.io/crates/atspi) crate (tokio backend) talks to the AT-SPI registry on the user session bus. The tree is flattened to `(role, name, text, states, bounds)` tuples and indexed; element indices are stable for the duration of a `get_app_state` snapshot. A new snapshot is published only between input operations. `click`, `scroll`, `perform_action`, and `set_value` hold the input lock while they check and resolve an index, so a checked element cannot turn into another app's node mid-action.
- **DBus where desktops expose it**: [`zbus`](https://crates.io/crates/zbus) for portal calls (`org.freedesktop.portal.Screenshot`, `…RemoteDesktop`, `…ScreenCast`), GNOME Shell screenshots (`org.gnome.Shell.Screenshot`), the bundled GNOME extension's `dev.avifenesh.ComputerUseLinux.WindowControl` service, and temporary KWin scripting.
- **MCP transport**: [`rmcp`](https://crates.io/crates/rmcp) with the `transport-io` feature for stdio, and its streamable HTTP server on `axum` for `mcp --listen`. No socket is opened without `--listen`.
- **Input fallback**: on X11, keyboard input prefers `xdotool`/XTEST and falls back only when xdotool cannot launch. On Wayland, literal text uses `wtype` when it is installed on a compatible compositor (not GNOME, KDE or COSMIC), unless `COMPUTER_USE_LINUX_FORCE_PORTAL_KEYBOARD=1`; `wtype` supports Unicode through the virtual-keyboard protocol. Otherwise KDE uses its clipboard route and other Wayland sessions use portal keysyms, which never fall back to ydotool. ydotool 1.0.3+ with its `ydotoold` socket types only when the selected wtype is missing or cannot start, when KDE cannot read the Klipper clipboard, or when ydotool is forced. A wtype that started and failed is returned without replaying the text. `press_key` chords use the portal when ydotool is absent; on a session whose bus answers that it has no RemoteDesktop portal (wlroots compositors such as Sway, labwc, river or cage), they go through `wtype` instead. The route is chosen before any input is sent, and a request the user cancels in the portal dialog is never replayed. A portal that answers `CreateSession` with response code 2 before any consent dialog (a portal without a RemoteDesktop backend, as with `xdg-desktop-portal-gnome` or `-gtk` on niri) sends the chord through `wtype` instead unless `COMPUTER_USE_LINUX_FORCE_PORTAL_KEYBOARD=1`. `install.sh` can configure `ydotoold`; the `setup` command only enables the GNOME AT-SPI bridge.
- **Hyprland background mode**: with `COMPUTER_USE_LINUX_HYPRLAND_BACKGROUND=1`, a targeted `type_text` or `press_key` is sent as `hl.dsp.send_key_state` down/up pairs for the target's address, written straight to Hyprland's control socket in one `[[BATCH]]` request per 64 key presses (never through `hyprctl` arguments, so typed text cannot be read from `/proc/<pid>/cmdline`), and the window is never focused. Hyprland answers each dispatch, so when every dispatch in a failed batch was answered the error states how many key presses were delivered (and whether a key was left down), and the caller can send only the remainder. An empty or incomplete reply, a timeout, or an ok after an error proves nothing about what ran, so the error gives the confirmed count and says the rest may have been delivered. The action indicator shows the input; it is masked unless an AT-SPI probe of the target app finds a non-secret editable field or a terminal. The dispatcher resolves a key name to its unshifted physical key and applies only the modifiers it is given, so text goes through a US-layout table (shifted symbols become SHIFT plus the base key); unmappable characters or a non-US main keymap refuse the whole call. An unfocused target is captured with `grim -T <stableId>` (ext-foreign-toplevel image capture). Hyprland stops sending frame callbacks to windows on hidden workspaces, under a fullscreen or maximized window and in inactive group tabs, so their buffer holds the last frame drawn on screen; each capture makes the client repaint, so such a target is captured every 150 ms until two consecutive frames match (at most 8 captures) and the result's `source` says whether it settled.
- **Hyprland/Electron text**: for classified nonsecret fields on Hyprland, wtype passes one literal argument after `--` to avoid stdin keymap-refresh corruption. Argument text is visible in process listings; confirmed password fields are rejected. Terminals and ambiguous fields (with or without AT-SPI) use private stdin for at most 100 Unicode characters per call; split larger input into smaller calls or expose accessibility. The input probe has its own 1.5-second budget; the 250 ms indicator probe only masks text. Other compatible compositors retain their existing stdin path. NUL and text over 131,071 UTF-8 bytes are rejected before focus or indicators. Success confirms dispatch only; re-observe the field before retrying.
- **Limited accessibility feedback**: when exact window focus was verified before input but AT-SPI reports no focused element, the result describes the missing feedback without claiming the input was lost. It still does not verify the field contents. A complete scoped tree containing only application/window containers adds an Electron/Chromium hint to use `wake_page` or `--force-renderer-accessibility`; a truncated tree instead retains its traversal-limit guidance.
- **Focused containers**: Chromium can mark a `document web` focused alongside its contenteditable editor. The focus probe keeps searching that document and reports the editor; a document that holds focus itself still gets a warning, which no longer claims the text was lost. An editor can carry the `editable` state without the EditableText interface (`supports_editable_text: false`): `type_text` can reach it, `set_value` cannot. Verify its text or a screenshot before submitting or retrying.
- **Large embedded browser trees**: an app-scoped snapshot includes embedded browser documents, which can use up the node budget before the app's own controls. When `accessibility_tree_truncated` is true, a missing editor proves nothing: raise `max_nodes` (default 1000, hard cap 10000) and, if needed, `max_depth` (hard cap 64). A busy renderer may give only a few thousand nodes before the deadline. A snapshot stops reading at 10 seconds and returns what it read, marked truncated; if the editor is still missing, hide the embedded browser pane for the snapshot.
- **Selkies pixelflux**: when `PIXELFLUX_CU` and `PIXELFLUX_CU_TOKEN` are set, screenshots and pointer/keyboard actions use the container's loopback computer-use server first. Element clicks scale AT-SPI bounds by the latest screenshot size over the logical layout (`wlr-output-management` on labwc, the existing desktop layout elsewhere). Coordinate clicks use screenshot pixels. A connection failure falls through to the backends below; an HTTP error does not.
- **Wayland coordinate input.** Coordinate clicks, drags, and targeted scrolls require the absolute uinput pointer or an approved RemoteDesktop portal session. Targeted scroll sends the move and the wheel through the same uinput device, so the compositor routes the wheel to the point the move set, and it needs no ydotool daemon. If accurate positioning is unavailable, the call returns `ok: false` before sending coordinate input. The absolute pointer still requires a successful full-desktop capture when first created; an existing device does not need another capture. A device sized for an earlier screenshot is replaced at the next coordinate action. If that fails, the action is not sent, and the result says where a retry goes: a new device from a fresh screenshot, then the RemoteDesktop portal, ydotool, or a refusal on Wayland. Scrolling without a point or window/element target keeps using the current pointer position. Portal keyboard input preserves the receiving window or app target before consent, then restores and verifies its focus after consent. If focus cannot be verified, no text or key chord is sent. Untargeted portal keyboard calls therefore require working window introspection. GNOME Introspect only verifies an already focused app; if consent changes focus, refocus the app manually or install the Shell extension.
- **Native X11 coordinate clicks.** Eligible native X11 sessions use one supervised `xdotool mousemove -- X Y click --repeat N BUTTON` command for left, middle, and right clicks; native X11 does not initialize the system-wide uinput device. Missing or failed xdotool commands return an error without routing input to another display. `COMPUTER_USE_LINUX_FORCE_YDOTOOL_POINTER=1` skips this xdotool path.
- **Native X11 scroll.** The same sessions send one `xdotool` command, `mousemove -- X Y click --delay 12 --repeat N BUTTON` when a point is set, or `click` alone when it is not. Buttons are 4 up, 5 down, 6 left, and 7 right, and `N` is the same notch count ydotool would pass to `mousemove --wheel` (five per page). ydotool's absolute move warps through (0, 0); GTK 3 then drops the single following wheel event because re-entry resets its XI2 scroll valuators. XTEST has no scroll valuators, so GTK takes the button path. Missing or failed xdotool commands return an error without a system-wide fallback. `COMPUTER_USE_LINUX_FORCE_YDOTOOL_POINTER=1` skips this path.
- **Drag motion.** XTEST, uinput and portal drags use intermediate points paced 30 ms apart. Native X11 uses XTEST on `DISPLAY`; uinput and portal paths use the same trajectory. A failed press or motion still attempts button release, and the gesture is not replayed through another backend. Portal paths require shared endpoints and clamp intermediate points to the nearest shared monitor when the trajectory crosses a monitor gap. Verify the destination after dispatch.
- **Native X11 transport.** Native X11 queries (window origins, root screenshots, `doctor`) connect and read replies under one shared 2-second deadline enforced in the transport itself, including the handshake and every reply. A stalled X server closes the query connection instead of leaving a blocked worker behind. Unix sockets, literal IP addresses, and `localhost` need no resolver. A remote hostname in `DISPLAY` needs `getent ahosts` for bounded name resolution; if it is missing or fails, the X11 route is reported as unavailable.
- **Window registry**: `list_windows`, `focused_window`, `activate_window`, `press_key`, and `type_text` share a backend registry. It tries GNOME extension, GNOME Introspect, AT-SPI on GNOME, COSMIC helper, KWin scripting, Hyprland `hyprctl`, the niri IPC socket, the `umbriel` CLI, i3 IPC, labwc's `labwc.sock`, wlr-foreign-toplevel-management, and generic X11/EWMH in that order, skipping empty or failed backends so another compositor backend can answer.
- **niri backend**: prefers `niri msg`, falling back to direct JSON IPC over the same session socket. `is_minimized` maps to `hidden`. Bounds use `layout.window_size` (or `tile_size`) and, when available, the tile position plus the window's offset and the output's logical origin. Uniform output scaling converts these to device pixels; unknown or mixed scaling omits bounds. Missing window positions stay `null`, so listing and focusing still work without enabling coordinate targeting. An accepted focus action is verified by querying the focused window again.
- **Umbriel backend**: runs the `umbriel` CLI. `active` maps to `focused` (Umbriel's own `focused` marks one window per workspace), and a minimized window or one on a workspace that is not shown maps to `hidden`. xdg-desktop-portal-umbriel answers a non-interactive screenshot with its first output by name, so the server captures every output with `dms screenshot all` or `grim -` (at the greatest enabled output scale, clamped to at least 1.0) when available; when neither is available and the portal captures one output of several, the uinput pointer is sized to the whole layout and offset by that output's position. A capture that matches neither the whole layout nor the first output, within a pixel per output, creates no uinput device, so the other pointer routes are tried instead of scaling every point. `doctor` lists `dms` and `grim` in `capabilities.screenshot` and warns on multi-output Umbriel sessions when only the portal route is available. With one enabled output, logical window geometry is scaled by its scale from its origin. With several, geometry is scaled from the layout's top-left corner by the greatest output scale while the capture covers every output (covering both uniform and mixed-DPI layouts): the size of the latest capture decides, and before the first capture, whether `dms` or `grim` is expected with no other screenshot backend forced. In the single-output portal fallback bounds are omitted while listing and exact focus still work. With `raise_window=false` and `grim` installed (and no backend forced), unfocused, occluded, or hidden-workspace windows are captured directly via `grim -T` (`umbriel-grim-toplevel`) and scaled to their capture-space bounds when available so `relative=true` input stays aligned. Because a target is resolved before its capture is taken, the server reads an Umbriel window's bounds again for the frame in hand before it crops or maps window-relative coordinates, so bounds for one capture space are never applied to another.
- **GNOME extension fallback**: recent GNOME builds deny `org.gnome.Shell.Introspect.GetWindows` to non-blessed clients. The bundled Shell extension exposes window data and exact activation under `dev.avifenesh.ComputerUseLinux.WindowControl`. `setup-window-targeting` and `install.sh` install it in `$XDG_DATA_HOME/gnome-shell/extensions` (`~/.local/share/gnome-shell/extensions` when `XDG_DATA_HOME` is unset or empty), where GNOME Shell loads user extensions. When the Shell already loaded a user copy, `setup-window-targeting` updates the copy the Shell reports. When the extension is already enabled, both ask for a new login after an upgrade that GNOME Shell would run: a changed `extension.js`, or a changed `metadata.json` field the Shell acts on, such as `shell-version`. The Shell only checks that `name` and `description` are present, and only displays them, `url`, `version-name` and `donations`, so a change to those alone needs none. `install.sh` checks the four string fields and asks for a login when `donations` changes.
- **COSMIC helper**: `computer-use-linux-cosmic` talks to COSMIC toplevel protocols and is resolved from `COMPUTER_USE_LINUX_COSMIC_HELPER`, next to the running binary, or from `PATH`. COSMIC pointer coordinates use per-monitor RemoteDesktop portal streams because its uinput absolute axes map onto the active monitor. Approve the portal dialog before continuing. When ConnectToEIS is available, COSMIC input waits for resumed EIS devices before sending the first event, so portal startup cannot discard the text prefix. The helper returns logical window bounds from COSMIC geometry and xdg-output events; targeted screenshots and relative clicks map these into capture pixels. Window IDs fit JavaScript's exact integer range. PID remains optional because the toplevel protocol does not expose it. Like `computer-use-linux`, the helper checks its command line first: `-h` or `--help` prints help and exits 0, and a command, flag or argument it does not take exits 2 before it connects to the compositor.
- **Indicator overlay**: the server sends one JSON datagram per action (`{"agent","tool","x","y","space","keys","text"}`, where `x`/`y` are screenshot pixels and `space` is the capture size; or `{"capture":"begin"}`/`{"capture":"end"}` around captures; `begin` is answered with `shown` or `empty` when the sender's socket is bound) to `$XDG_RUNTIME_DIR/computer-use-linux-indicator.sock`. `computer-use-linux-indicator` (resolved like the COSMIC helper, via `COMPUTER_USE_LINUX_INDICATOR_BIN`) draws nothing while any server holds a shared `flock` on `computer-use-linux-indicator.capture` next to the socket (held for the length of each capture and released by the kernel if a server dies), and otherwise draws on small `wlr-layer-shell` surfaces with [`tiny-skia`](https://crates.io/crates/tiny-skia) into shared-memory buffers, honouring fractional scaling through `wp_fractional_scale_v1` and `wp_viewporter`. The cursor surface moves by changing its margins, so a glide redraws nothing. On GNOME the helper relays events to the verified Shell extension, which draws non-interactive actors. The helper still owns the shared socket and probes the capture lock. If the helper exits, the extension hides its actors when its D-Bus connection disappears. Captures also hide residual GNOME actors when no helper is listening. The indicator takes no arguments: `-h` or `--help` prints help, and any other argument exits 2 before it takes a lock or connects to the compositor.
- **Terminal enrichment**: `list_windows` cross-references each terminal window with its controlling TTY and the foreground process on that TTY, so `type_text` / `press_key` can target "the terminal where `pytest` is running" without the host ever knowing the window id.

## Security

Computer-use tooling is, by definition, a privilege-escalation surface. The threat model:

- **`ydotoold` runs as a per-user service** with read/write access to `/dev/uinput`. `install.sh` automates this for systemd user sessions and prints manual supervisor guidance elsewhere. Any process that can connect to its socket (`/run/user/$UID/.ydotool_socket`, mode `0600` by default) can synthesize arbitrary input: keypresses, clicks, anything. Keep the socket in the user runtime dir (the default), not in `/tmp` or any world-readable location. Do not run `ydotoold` as root or as a system service.
- **Screenshot consent depends on the portal and caller's app ID.** A saved permission can apply to multiple processes with that identity. Doctor only detects the available routes and does not request consent. Use `get_app_state` with `include_screenshot: false` to skip capture.
- **Persisted remote control is opt-in.** `COMPUTER_USE_LINUX_PERSIST_REMOTE_DESKTOP=1` stores the portal's single-use restore token in the user state directory, mode `0600`. A same-user process that can read that file can restore remote control without a new prompt until the desktop revokes the grant. Leave the variable unset to keep a prompt on every new process.
- **AT-SPI exposes window contents to any client on your session bus.** Enabling the AT-SPI bridge (`setup_accessibility`) is a prerequisite for this binary; it's also what screen readers use, and it shares the same trust boundary.
- **The GNOME Shell extension** is loaded only into your user's GNOME Shell, runs in the Shell's JS sandbox, and exposes a single DBus interface on the user session bus. It does not request any extra permissions. It answers only callers of your own user whose executable file name starts with `computer-use-linux` (the server, the indicator and the npm wrapper's binary), and refuses others, such as `gdbus`, with `AccessDenied`. It reads the caller's executable from `/proc/PID/exe` and, where the bus passes a pidfd, checks that the process is still the one that connected. This is defense in depth: any process of your user can still run or copy one of those binaries, so the Unix account is the boundary. Set `COMPUTER_USE_LINUX_BIN` only to a file whose name keeps that prefix.
- **The indicator shows what agents type.** `type_text` text (its last 64 characters) and `press_key` keycaps are drawn on screen unless the target is, or might be, a password field: both are replaced by a fixed mask when the focused element's AT-SPI role is a password role or cannot be read within 250 ms. Generic text boxes and terminal focus are also masked because their roles do not establish whether input is obscured. `set_value` values are always masked, because an app can change a field to a password after its accessibility snapshot. The text also travels over a socket in the user's private runtime directory. Set `COMPUTER_USE_LINUX_INDICATOR_HIDE_TEXT=1` to mask all typed text and keycaps, or `COMPUTER_USE_LINUX_INDICATOR=0` to turn the indicator off.
- **No network by default.** This binary opens no TCP/UDP listener unless `mcp --listen` is passed, makes no outbound Internet connections, and ships no telemetry. It does use local session transports such as DBus and the per-user `ydotoold` Unix socket. With `PIXELFLUX_CU` and `PIXELFLUX_CU_TOKEN` set, it also connects to that loopback TCP port, and a `DISPLAY` that names a host makes X11 queries connect to that X server.
- **HTTP MCP is opt-in and unencrypted.** `mcp --listen` opens a plain HTTP streamable MCP endpoint. It requires a bearer token from `COMPUTER_USE_LINUX_MCP_TOKEN_FILE` or `COMPUTER_USE_LINUX_MCP_TOKEN` and answers 401 to any other `Authorization` value. It answers 403 to a `Host` not on its allow list and to any request with an `Origin` header, and it refuses to start with `COMPUTER_USE_LINUX_ENABLE_SHELL=1`. Bind it to `127.0.0.1` or a private address, and put TLS in front (service mesh, ingress or sidecar) before it crosses a trust boundary. Stdio remains the default and opens no port.
- **Mutating tools are explicit.** The MCP tool list annotates read-only versus mutating tools, and CI fails if the published tool annotations drift from the table above. Treat those annotations as hints; the host is still responsible for user approval and policy.

If you're running this on a shared workstation, set `ydotoold`'s socket permissions to `0600` (the default) and audit which processes on your user can `connect()` to it.

## Troubleshooting

To receive an explicit completion cue, start the MCP server with
`COMPUTER_USE_LINUX_NOTIFY_ON_COMPLETE=1`. This exposes `complete_interaction`,
a parameter-free tool the agent calls once after finishing its desktop work.
It submits a notification through `notify-send` with a two-second execution
limit and bounded process cleanup. Missing services, errors, or timeouts return
`cue: "skipped"`; notification settings may suppress a submitted cue. This does
not reserve the desktop or prove that other clients have stopped sending input.
No sound or additional desktop settings are enabled by this option.
This option currently applies only to directly spawned MCP hosts. The native Pi
extension does not forward the flag or include this optional tool in its catalog.

`setup` and `setup_accessibility` write and read back GNOME's
`org.gnome.desktop.interface toolkit-accessibility` setting, even if AT-SPI
is already enabled at runtime. A runtime-only success is reported as a warning:
newly launched GTK apps may still have no tree. Enabling the saved key may
require restarting target apps. Other accessibility tools can change that key
later; setup does not continuously override user settings.

For an explicit foreground guard while using desktop automation, run:

```bash
computer-use-linux guard-accessibility
```

The guard registers a passive AT-SPI window-activation listener and watches
GNOME's saved `toolkit-accessibility` key. It re-enables the key after a reset
and verifies it by readback, with periodic checks as well as change monitoring.
This affects all applications using the current user's GNOME setting, not just
the target app. It does not start a screen reader or change focus.

`mcp`, `setup`, `setup_accessibility`, and `get_app_state` never start this guard.
Stop it with Ctrl-C or SIGTERM **before** intentionally disabling accessibility.
Stopping ends setting writes and removes its listener without disabling other
accessibility clients or restoring an old saved value. A reset and reassertion
are not atomic: an app launched in that interval may still need restarting.
This is an opt-in mitigation, not a guarantee that every GNOME toggle sequence
preserves application accessibility trees.

`computer-use-linux doctor` is the source of truth. Common failure modes and fixes:

- **`accessibility.at_spi_bus.ok = false`**: the AT-SPI registry isn't running or the toolkit bridge is off. Fix: `computer-use-linux setup` (or call the `setup_accessibility` MCP tool). Restart the apps you want to drive.
- **`windowing.gnome_shell_introspect.ok = false` and `windowing.computer_use_linux_gnome_shell_extension.ok = false`**: GNOME blocks introspection and the extension isn't installed. Fix: `computer-use-linux setup-window-targeting`, then log out and log back in.
- **`input.ydotool_socket.ok = false` while ydotool is the selected fallback**: the daemon isn't running. On systemd, run `systemctl --user enable --now ydotoold` after `./install.sh`, or `systemctl --user enable --now ydotool` with Ubuntu's package. On other init systems, rerun `./install.sh` and configure your per-user supervisor with the command it prints. If `ydotool` is not packaged for your distro, use another input backend or install a compatible ydotool release manually.
- **`input.ydotool.ok = false` with an unsupported CLI message**: install ydotool 1.0.3 or newer. A running daemon or socket alone is not enough; `doctor` verifies the raw key, wheel, stdin typing, and absolute-movement command family before advertising the backend.
- **`input.uinput.ok = false`**: `/dev/uinput` isn't accessible to your user. Fix: add yourself to the `input` group (`sudo usermod -aG input $USER`) and re-login. On distros that ship `uinput` as a kernel module without auto-loading it, add `uinput` to `/etc/modules-load.d/`. Direct uinput supplies absolute pointer input only, so `doctor` also requires a keyboard-capable portal, wtype (on compatible Wayland compositors), xdotool, or ydotool backend.
- **Portal calls hang or time out**: `xdg-desktop-portal` or its backend (`-gnome`, `-gtk`, `-kde`, `-wlr`) crashed. Fix: check `journalctl --user -u xdg-desktop-portal -u xdg-desktop-portal-gnome --since '5 min ago'` and restart the relevant unit.
- **KWin / Hyprland / niri / Umbriel / i3 / Sway / COSMIC / X11 windowing is unavailable**: check `doctor.windowing.backends`. KWin needs session-bus scripting; Hyprland needs `hyprctl`; niri needs `NIRI_SOCKET` (passed by the host, or read from the server's parent processes or the systemd user environment), or an unambiguous matching `niri.*.sock` in `XDG_RUNTIME_DIR`; Umbriel needs the `umbriel` binary and `UMBRIEL_SOCKET`, or `umbriel-$WAYLAND_DISPLAY.sock` in `XDG_RUNTIME_DIR`; i3 and Sway need `i3-msg` or `swaymsg` and the IPC socket; generic X11 needs `wmctrl` and `xprop`. COSMIC needs `computer-use-linux-cosmic`, which the standard installers provide automatically; if you copied binaries by hand, copy the helper too or set `COMPUTER_USE_LINUX_COSMIC_HELPER`.
- **niri windows list correctly but relative clicks fail**: niri may omit window positions, leaving `bounds.x`/`bounds.y` as `null`. Unknown or mixed output scaling also leaves bounds unavailable. When no screenshot backend is forced, the `screenshot` tool and `screenshot_after="window"` fall back to niri's `screenshot-window` action when bounds are unusable; each capture shows a desktop notification and replaces the clipboard, which is restored only if it still holds the captured PNG. Read-only `get_app_state` still refuses, and relative clicks still need positions, so focus the window first (`activate_window`) and use full-screen coordinates after checking a fresh screenshot.
- **Screenshots fail or open a consent dialog on Sway, Hyprland, niri, river or labwc**: install `grim`. Where the compositor implements wlr-screencopy, screenshots come from grim ahead of the DBus routes, with no consent dialog and no file written to disk; `doctor` lists `grim` in `capabilities.screenshot` when it is in use.
- **Screenshots return black frames on multi-monitor setups**: a known portal / compositor edge case. Use `get_app_state` with `include_screenshot: false` and rely on AT-SPI until the portal backend is healthy.
- **`type_text` types into the wrong window**: pass an explicit target (`window_id`, `pid`, `wm_class`, `title`, or for terminals `tty` / `terminal_pid` / `terminal_command` / `terminal_cwd`). Without a target, input goes to whatever window currently has compositor focus.
- **Wayland pointer actions miss an unfocused window**: injected pointer input is subject to the compositor's input-focus rules. Call `activate_window` for the target before `click`, `drag`, or coordinate `scroll`; a pointer can land at the requested coordinate without the unfocused surface receiving the action.

If `doctor` is green and a specific tool still misbehaves, file an issue with the JSON output of `doctor` and the failing tool's request payload.

For coordinate calibration, launch [the GTK4 probe](examples/coordinate_probe.py)
in your test desktop and take a targeted screenshot. Choose the center of its
green 10x10 square from that screenshot, convert by `scale`, and click relative
to the same target window. The probe's delivered-event `hit: true` is the
acceptance condition. Do not pass its widget-local `(85, 85)` directly as a
window-relative click: margins and decorations belong to different spaces.

[The semantic-click regression](scripts/semantic_click_test.py) runs against a
built binary in an isolated graphical display and checks actual GTK3 button
activation through MCP at scales 1 and 2. This does not establish correctness
of Mutter 46 EWMH move/resize, all mixed-output layouts, or GNOME 50.4 pointer
clicks.

Native Wayland qualification on GNOME 50.1 at 133.3% display scale used the
same green target for both modes: crop-relative `(122, 145)` and desktop
`(2140, 193)` both delivered widget coordinates approximately `(84.81, 84.78)`
with `hit: true` through uinput. These are one capture's measured coordinates,
not reusable offsets. Raw surface coordinates must still be transformed before
comparing them with a widget-local target.

## Related

- [agent-workspace-linux](https://github.com/agent-sh/agent-workspace-linux): the sibling MCP that gives an agent its **own** isolated Linux desktop (a hidden Xvfb display with its own apps and browser) instead of driving yours. It is the inverse of this project: `computer-use-linux` automates the desktop you are already on; `agent-workspace-linux` sandboxes the agent in a separate one. Use them together.
- [Softfall](https://github.com/avifenesh/softfall): a voice orb for Linux and Mac that sees and uses the desktop through this project.
- [computer-use-mac](https://github.com/agent-sh/computer-use-mac): the same tool names and results for macOS.

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the local development workflow, CI gates, and PR expectations. Report security vulnerabilities through [SECURITY.md](SECURITY.md), not public issues.

## Credits

Extracted from [`codex-desktop-linux`](https://github.com/avifenesh/codex-desktop-linux), the Linux distribution of Codex Desktop, which continues to ship this same binary as a bundled plugin. Maintained by [Avi Fenesh](https://github.com/avifenesh).

Built on top of:

- [`atspi`](https://crates.io/crates/atspi): AT-SPI bindings
- [`zbus`](https://crates.io/crates/zbus): async DBus
- [`rmcp`](https://crates.io/crates/rmcp): MCP runtime
- [`ydotool`](https://github.com/ReimuNotMoe/ydotool): Wayland-friendly uinput driver
- [`cosmic-protocols`](https://crates.io/crates/cosmic-protocols): COSMIC Wayland toplevel protocol bindings

## Publishing

Publishing is tag-driven from GitHub Actions. The repository needs these Actions secrets:

```bash
gh secret set CARGO_REGISTRY_TOKEN -R agent-sh/computer-use-linux
gh secret set NPM_TOKEN -R agent-sh/computer-use-linux
```

`NPM_TOKEN` publishes `@avifen/computer-use-linux`. npm sets a trusted publisher only on a package that exists, so the first release under this name needs the token. After it, `npm trust github @avifen/computer-use-linux --repo agent-sh/computer-use-linux --file ci.yml --allow-publish` lets the publish job use its OIDC identity, which npm tries before the token.

Then bump the version in the release files listed in [CONTRIBUTING.md](CONTRIBUTING.md#releases), and push a `vX.Y.Z` tag. CI runs the full Rust and MCP safety gates, builds release assets for both architectures, publishes `computer-use-linux` to crates.io, and publishes the npm wrapper after the GitHub release binaries are available.

## License

MIT. See [LICENSE](LICENSE).
