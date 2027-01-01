# Contributing to computer-use-linux

## Development Setup

```bash
git clone https://github.com/agent-sh/computer-use-linux.git
cd computer-use-linux
cargo check --locked
cargo test --locked
```

Development and test builds keep file and line information for backtraces with
`debug = "line-tables-only"`. For a debugging session that needs local variables
and types, use `CARGO_PROFILE_DEV_DEBUG=2 cargo build --locked`. CI disables dev
debug information. Release settings are unchanged.

For npm wrapper work:

```bash
node --check npm/install.js
node --check npm/bin/computer-use-linux.js
npm pack --dry-run
```

## Before Opening a PR

Run the same gates CI runs:

```bash
cargo fmt --all -- --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --no-fail-fast
RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --document-private-items
cargo publish --dry-run --locked
cargo audit --deny warnings
bash -n install.sh scripts/install_sh_test.sh
scripts/install_sh_test.sh
cargo build --locked
scripts/mcp_safety_check.py --binary target/debug/computer-use-linux
scripts/check_plugins.sh --binary target/debug/computer-use-linux
scripts/check_release_published.sh
agnix .
node --check npm/install.js
node --check npm/bin/computer-use-linux.js
python3 scripts/indicator_packaging_test.py
npm run pack:check
npm run test:wrapper
npm ci --prefix scripts/zod-check --ignore-scripts --no-audit --no-fund
node scripts/zod-check/check.mjs --command target/debug/computer-use-linux
npm ci --prefix pi --ignore-scripts --no-audit --no-fund
npm run build:check --prefix pi
npm run typecheck --prefix pi
COMPUTER_USE_LINUX_TEST_BINARY="$PWD/target/debug/computer-use-linux" npm test --prefix pi
python3 scripts/generate_pi_tool_catalog.py --binary target/debug/computer-use-linux --check
```

`check_plugins.sh` also runs `scripts/check_env_forwarding.py`, which fails when
the server reads a variable the Pi extension or the Codex manifest does not
pass, unless the script lists it with a reason, and when Codex drops a variable
Pi passes. Without `--binary` it skips the launcher download test. CI also runs the
X11 pointer regression below, installs the npm wrapper against the local
binaries, and smoke-tests the installed Pi package, with and without its
install script.

A script that a Rust test runs, or that such a script imports, must be listed
in `Cargo.toml` `include`.
`cargo publish --dry-run` builds the packaged crate but does not run its tests,
so CI does not catch a missing one.

The COSMIC protocol and portal regressions use private fixture peers and send no
input to the host desktop. The portal fixture needs PyGObject (`python3-gi`) and
`dbus-run-session`:

```bash
python3 scripts/cosmic_focus_test.py target/debug/computer-use-linux-cosmic
/usr/bin/python3 scripts/cosmic_input_test.py target/debug/computer-use-linux
```

The GNOME indicator regressions also use PyGObject and `dbus-run-session` and
run automatically with `cargo test`. They exercise the real MCP server and
indicator on a private D-Bus session with fixture input and screenshot commands.
To run them directly:

```bash
/usr/bin/python3 scripts/gnome_indicator_test.py target/debug/computer-use-linux target/debug/computer-use-linux-indicator
```

The real MCP/GTK X11 pointer regression runs in CI's MCP safety contract job,
which also gates release artifacts. To run it locally after building the binary:

```bash
/usr/bin/python3 scripts/x11_pointer_test.py target/debug/computer-use-linux
/usr/bin/python3 scripts/tree_scope_test.py target/debug/computer-use-linux
```

The tree scope fixture requires Xvfb, openbox, wmctrl, `dbus-run-session`,
at-spi2-core and GTK 4 PyGObject.

The GTK 4 click regression starts its own Xvfb display and private D-Bus
session. It needs `dbus-run-session`, at-spi2-core and GTK 4 PyGObject:

```bash
/usr/bin/python3 scripts/gtk4_click_settle_test.py target/debug/computer-use-linux
```

The X11 fixture requires Xvfb, xdotool, bubblewrap, strace, `dbus-run-session`
and GTK 3 PyGObject (`python3-gi` and `gir1.2-gtk-3.0` on Debian/Ubuntu).
It uses two private displays and a private D-Bus session, hides uinput, and
denies global-input helpers. It checks repeated clicks, GTK drag payloads,
release after failure, missing xdotool, and isolation from the other display.

The Chromium accessibility-tree regressions run Chrome on a private Xvfb display
and D-Bus session. They need Xvfb, openbox, xdotool, xprop, `dbus-run-session`,
the AT-SPI registry, and google-chrome or chromium. `app_state_size_test.py`
opens two windows of one browser, checks window scoping, the compact encoding
and `interactive_only`, and prints bytes per node; `CUL_338_MEASURE_ONLY=1`
prints the numbers for an older binary without the checks:

```bash
/usr/bin/python3 scripts/app_state_size_test.py target/debug/computer-use-linux
/usr/bin/python3 scripts/contenteditable_focus_test.py target/debug/computer-use-linux
```

A Unix socket path must fit in 107 bytes. Tests that bind or connect to
sockets take their directory from `src/test_sockets.rs` or
`scripts/socket_fixture.py`: the temp dir (or the base a script names) when
the longest socket path fits, else `XDG_RUNTIME_DIR`. When neither fits, the
test fails and names the limit and the path. A long `TMPDIR` moves the
fixtures instead of breaking them.

A private D-Bus session listens in its fixture's own directory, so the
socket goes away with the fixture. dbus-daemon leaves its socket behind when
it is killed. Rust tests start `test_sockets::PrivateBus`, or write their own
config in a `bus_fixture` directory when they need the address before the bus
starts. Scripts write a config with `socket_fixture.private_bus_config` and
pass it to `dbus-run-session --config-file`. Its `services` names the only
services the bus may start, such as `ca.desrt.dconf` for gsettings and
`org.a11y.Bus` for AT-SPI. A bus socket's path must also need no escaping in
a D-Bus address, since zbus reads `%XX` escapes literally, so a `TMPDIR` with
a space moves bus fixtures to `XDG_RUNTIME_DIR`. A unit test fails on
`unix:tmpdir`, on the session config and on a bus started without a config
file.

## PR Guidelines

- Keep changes focused and explain the desktop/session you tested on.
- Include `computer-use-linux doctor` output for compositor, portal, or accessibility issues.
- Preserve the MCP safety annotations when adding or changing tools.
- Update `README.md` and `skills/computer-use-linux/SKILL.md` when user-facing commands change, and `npm/README.md` when install or host setup commands change. `npm/README.md` covers the npm install only and links to `README.md` for everything else.
- After editing `skills/computer-use-linux/`, copy it into `plugins/computer-use-linux/skills/`. `scripts/check_plugins.sh` fails while the copies differ.
- After changing a tool schema or description, rebuild and regenerate the Pi catalog: `python3 scripts/generate_pi_tool_catalog.py --binary target/debug/computer-use-linux`.
- Use conventional commit prefixes when practical (`fix:`, `feat:`, `docs:`, `chore:`).

## Releases

A release is one commit and a tag push. The marketplace serves `main` and every plugin start downloads the version the launcher pins, so `main` must never point the plugin at a version without published binaries; the tag's run moves the plugin itself once they are up.

1. The release commit, `release: vX.Y.Z`, changes five files:
   - `Cargo.toml` and `Cargo.lock`: the package version.
   - `package.json`: the npm version.
   - `pi/extension/generated-tools.ts`: rebuild, then regenerate it with `python3 scripts/generate_pi_tool_catalog.py --binary target/debug/computer-use-linux`.
   - `CHANGELOG.md`: the `[Unreleased]` entries become the version's section, with its compare link.

   Land it, then push the `vX.Y.Z` tag on it. Do not cancel the tag's run; if it fails or is cancelled, rerun it until the release is published.
2. The tag's run points the plugin at the release: once the release assets are uploaded, its `point the plugin at the release` job runs `scripts/bump_plugin_version.sh X.Y.Z` on `main` and pushes the result as `plugin: point at vX.Y.Z`. The script moves the launcher's `version=`, `plugins/computer-use-linux/.claude-plugin/plugin.json`, `plugins/computer-use-linux/.codex-plugin/plugin.json` and `.claude-plugin/marketplace.json`, and refuses while any release asset the launcher downloads, or its `.sha256`, is missing. Run it by hand only if that job failed.

`scripts/check_plugins.sh` fails when the plugin manifests and the launcher disagree or name a version newer than `Cargo.toml`; the `pinned release published` CI check (`scripts/check_release_published.sh`) fails on pull requests and on `main` while the plugin names an unpublished release. CI fails when `package.json` differs from `Cargo.toml`, the MCP safety check fails when the server version does, and the Pi catalog `--check` fails until the catalog is regenerated.

## Security

Do not open public issues for vulnerabilities. See [SECURITY.md](SECURITY.md).
