use crate::command_runner;
use crate::screenshot_impl::{png_dimensions, RawScreenshotCapture, MAX_SCREENSHOT_SOURCE_BYTES};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    env,
    path::{Path, PathBuf},
    process::Command as StdCommand,
    time::Duration,
};
use tokio::process::Command;

pub const COSMIC_HELPER_BINARY: &str = "computer-use-linux-cosmic";
pub(crate) const WINDOW_CAPTURE_SOURCE: &str = "cosmic-wayland-toplevel";
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CosmicHelperProbe {
    pub ok: bool,
    pub can_list_windows: bool,
    pub can_activate_windows: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CosmicHelperActivation {
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CosmicMonitor {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
}

pub fn resolve_helper_binary() -> Result<PathBuf> {
    if let Some(path) = env_var("COMPUTER_USE_LINUX_COSMIC_HELPER") {
        let path = PathBuf::from(path);
        if path.exists() {
            return Ok(path);
        }
    }

    if let Ok(current_exe) = env::current_exe() {
        let sibling = current_exe.with_file_name(COSMIC_HELPER_BINARY);
        if sibling.exists() {
            return Ok(sibling);
        }
    }

    if let Some(path) = command_path(COSMIC_HELPER_BINARY) {
        return Ok(path);
    }

    bail!("COSMIC helper binary {COSMIC_HELPER_BINARY} not found")
}

fn env_var(key: &str) -> Option<String> {
    env::var(key).ok().filter(|value| !value.trim().is_empty())
}

pub fn probe() -> Result<CosmicHelperProbe> {
    run_json_command(["probe"])
}

pub async fn list_windows_json() -> Result<String> {
    run_text_command_async(["list-windows"]).await
}

pub async fn focused_window_json() -> Result<String> {
    run_text_command_async(["focused-window"]).await
}

pub async fn monitor_layout() -> Result<Vec<CosmicMonitor>> {
    run_json_command_async(["monitor-layout"]).await
}

pub async fn activate_window(window_id: u64) -> Result<CosmicHelperActivation> {
    run_json_command_async(["activate-window", "--window-id", &window_id.to_string()]).await
}

pub(crate) async fn capture_window(window_id: u64) -> Result<RawScreenshotCapture> {
    ensure_session_unlocked()?;
    let mut command = Command::new(resolve_helper_binary()?);
    command.args(["capture-window", "--window-id", &window_id.to_string()]);
    let output = command_runner::output_with_limit(
        command,
        "capture COSMIC window",
        Duration::from_secs(5),
        MAX_SCREENSHOT_SOURCE_BYTES as usize,
    )
    .await?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        bail!("COSMIC window capture failed: {}", error.trim());
    }
    ensure_session_unlocked()?;
    let (width, height) = png_dimensions(&output.stdout).context("invalid COSMIC window PNG")?;
    Ok(RawScreenshotCapture {
        mime_type: "image/png".to_string(),
        bytes: output.stdout,
        source: WINDOW_CAPTURE_SOURCE.to_string(),
        width,
        height,
    })
}

fn ensure_session_unlocked() -> Result<()> {
    // Toplevel capture bypasses the compositor's lock-screen display. A
    // greeter creates its marker before locking and removes it on unlock.
    // Check all markers in the per-user directory: the server can connect to
    // a graphical session that differs from the one that launched it.
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|runtime| runtime.is_absolute())
        .context("COSMIC window capture requires a valid XDG_RUNTIME_DIR")?;
    for entry in std::fs::read_dir(runtime)
        .context("could not read XDG_RUNTIME_DIR for COSMIC lock markers")?
    {
        let name = entry
            .context("could not read a COSMIC runtime directory entry")?
            .file_name();
        let name = name.as_encoded_bytes();
        if name.starts_with(b"cosmic-greeter-") && name.ends_with(b".lock") {
            bail!("COSMIC window capture is unavailable while a COSMIC session is locked");
        }
    }
    Ok(())
}

fn run_json_command<T, I, S>(args: I) -> Result<T>
where
    T: for<'de> Deserialize<'de>,
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let output = run_command(args)?;
    serde_json::from_str(&output)
        .with_context(|| format!("failed to parse {COSMIC_HELPER_BINARY} JSON output"))
}

async fn run_json_command_async<T, I, S>(args: I) -> Result<T>
where
    T: for<'de> Deserialize<'de>,
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let output = run_command_async(args).await?;
    serde_json::from_str(&output)
        .with_context(|| format!("failed to parse {COSMIC_HELPER_BINARY} JSON output"))
}

async fn run_text_command_async<I, S>(args: I) -> Result<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    run_command_async(args).await
}

fn run_command<I, S>(args: I) -> Result<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let helper = resolve_helper_binary()?;
    let args = args
        .into_iter()
        .map(|arg| arg.as_ref().to_string())
        .collect::<Vec<_>>();
    let mut command = StdCommand::new(&helper);
    command.args(&args);
    let output = command_runner::output_blocking_with_timeout(
        &mut command,
        &format!("run {}", helper.display()),
        PROBE_TIMEOUT,
    )?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        bail!(
            "{} {} failed{}",
            helper.display(),
            args.join(" "),
            if detail.is_empty() {
                String::new()
            } else {
                format!(": {detail}")
            }
        );
    }
    String::from_utf8(output.stdout)
        .map(|text| text.trim().to_string())
        .context("helper output was not valid UTF-8")
}

async fn run_command_async<I, S>(args: I) -> Result<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let helper = resolve_helper_binary()?;
    let args = args
        .into_iter()
        .map(|arg| arg.as_ref().to_string())
        .collect::<Vec<_>>();
    let mut command = Command::new(&helper);
    command.args(&args);
    let output = command_runner::output(command, &format!("run {}", helper.display())).await?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        bail!(
            "{} {} failed{}",
            helper.display(),
            args.join(" "),
            if detail.is_empty() {
                String::new()
            } else {
                format!(": {detail}")
            }
        );
    }
    String::from_utf8(output.stdout)
        .map(|text| text.trim().to_string())
        .context("helper output was not valid UTF-8")
}

fn command_path(binary: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|entry| entry.join(binary))
        .find(|candidate| candidate.is_file() && is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|metadata| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                metadata.permissions().mode() & 0o111 != 0
            }
            #[cfg(not(unix))]
            {
                metadata.is_file()
            }
        })
        .unwrap_or(false)
}
