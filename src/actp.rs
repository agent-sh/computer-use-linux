//! Native ACTP (Algebraic Capability Transport Protocol) broker integration
//! for `computer-use-linux`.
//!
//! Wraps the Linux desktop tools in a sandbox-free, total-functional `ACTP-IR`
//! broker (`actp-rs`) with:
//! - 2-primitive kernel (`actp_find` / `actp_run` on MCP, and `find` / `run` over `actp --stdio`),
//! - 128-bit HMAC-authenticated content-addressed memory bus (`cap://`),
//! - Dual-Lattice IFC (Biba Integrity x Decentralized Readers) isolating untrusted
//!   AT-SPI/screen content from high-risk sinks,
//! - Zero-neural-weight `ACTP-SGIE` semantic tool discovery.

use crate::server::ComputerUseLinux;
use actp_rs::{
    ACTPBroker, IntegrityLevel, ReaderSet, RiskLevel, RunOptions, RunOutcome, SGIEIndex, ToolDoc,
    ToolSpec,
};
use anyhow::Result;
use rmcp::model::{CallToolResult, ContentBlock};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::env;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const ACTP_ENABLE_ENV: &str = "COMPUTER_USE_LINUX_ENABLE_ACTP";
const ACTP_ONLY_ENV: &str = "COMPUTER_USE_LINUX_ACTP_ONLY";
const ACTP_WITHHOLD_UNTRUSTED_ENV: &str = "COMPUTER_USE_LINUX_ACTP_WITHHOLD_UNTRUSTED";
const ACTP_CALLER_ENV: &str = "COMPUTER_USE_LINUX_ACTP_CALLER";
const DEFAULT_CALLER_PRINCIPAL: &str = "desktop_agent";
const MAX_ATTACHED_IMAGES: usize = 2;
const DEFAULT_PLAN_TIMEOUT_MS: u64 = 30_000;
const MAX_PLAN_TIMEOUT_MS: u64 = 120_000;

/// ACTP is opt-in on MCP via `COMPUTER_USE_LINUX_ENABLE_ACTP=1` or
/// `COMPUTER_USE_LINUX_ACTP_ONLY=1`. Unlike the unsandboxed Node.js REPL,
/// `ACTP-IR` is total-functional and safe to expose over both stdio and HTTP.
pub(crate) fn actp_enabled() -> bool {
    env::var(ACTP_ENABLE_ENV).as_deref() == Ok("1")
        || env::var(ACTP_ONLY_ENV).as_deref() == Ok("1")
}

pub(crate) fn actp_only_enabled() -> bool {
    env::var(ACTP_ONLY_ENV).as_deref() == Ok("1")
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub(crate) struct ActpFindParams {
    /// Semantic search query for desktop tools (e.g. "click button", "accessibility tree", "window focus"), or "*" to list namespaces.
    pub query: String,
    /// Detail level: "catalog" (namespaces & counts), "compact" (short signatures, default), or "full" (complete schema & IFC metadata).
    #[serde(default)]
    pub detail: Option<String>,
    /// Maximum number of matching tools to return (default 5, max 32).
    #[serde(default)]
    pub k: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub(crate) struct ActpRunParams {
    /// Total-functional ACTP-IR plan operating on `desktop.*` tools (e.g. `w = desktop.list_windows(); rows = get(w, "windows"); return rows | count()`). No loops, imports, eval, or arbitrary code execution.
    pub plan: String,
    /// Optional idempotency scope key for deduplicating mutating steps across retries.
    #[serde(default)]
    pub idempotency_scope: Option<String>,
    /// Optional plan timeout in milliseconds (default 30000, max 120000).
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
struct ActpToolMeta {
    name: String,
    tool_key: String,
    namespace: String,
    description: String,
    compact_signature: String,
    schema_fields: Vec<String>,
    risk: &'static str,
    output_integrity: &'static str,
    schema_hash: String,
}

struct ActpRuntime {
    broker: Arc<ACTPBroker>,
    sgie: SGIEIndex,
    catalog: Vec<ActpToolMeta>,
    by_name: HashMap<String, usize>,
    pending_images: Arc<Mutex<Vec<ContentBlock>>>,
}

#[derive(Default)]
pub(crate) struct ActpSession {
    runtime: OnceLock<ActpRuntime>,
    caller_override: OnceLock<String>,
}

impl ActpSession {
    pub(crate) fn with_caller(caller: String) -> Self {
        let session = Self::default();
        let _ = session.caller_override.set(caller);
        session
    }

    fn runtime(&self, server: &ComputerUseLinux) -> &ActpRuntime {
        self.runtime.get_or_init(|| {
            let caller = self
                .caller_override
                .get()
                .cloned()
                .or_else(|| env::var(ACTP_CALLER_ENV).ok().filter(|s| !s.trim().is_empty()))
                .unwrap_or_else(|| DEFAULT_CALLER_PRINCIPAL.to_string());
            build_runtime(server, &caller)
        })
    }

    pub(crate) fn find(&self, server: &ComputerUseLinux, params: ActpFindParams) -> Value {
        let rt = self.runtime(server);
        let detail = params.detail.as_deref().unwrap_or("compact");
        let k = params.k.unwrap_or(5).clamp(1, 32);

        if params.query.trim() == "*" || detail == "catalog" {
            let mut ns_counts: HashMap<&str, usize> = HashMap::new();
            for item in &rt.catalog {
                *ns_counts.entry(item.namespace.as_str()).or_insert(0) += 1;
            }
            let mut namespaces: Vec<Value> = ns_counts
                .into_iter()
                .map(|(ns, count)| json!({"namespace": ns, "tool_count": count}))
                .collect();
            namespaces.sort_by(|a, b| a["namespace"].as_str().cmp(&b["namespace"].as_str()));
            return json!({
                "ok": true,
                "mode": "catalog",
                "total_tools": rt.catalog.len(),
                "namespaces": namespaces,
                "hint": "Call actp_find(query=\"<intent>\", detail=\"compact\"|\"full\", k=5) to inspect tools."
            });
        }

        let hits = rt.sgie.search(&params.query, k);
        let matches: Vec<Value> = hits
            .into_iter()
            .filter_map(|(name, score)| {
                let idx = *rt.by_name.get(&name)?;
                let meta = &rt.catalog[idx];
                let score_rounded = (score * 1000.0).round() / 1000.0;
                if detail == "full" {
                    Some(json!({
                        "name": meta.name,
                        "namespace": meta.namespace,
                        "score": score_rounded,
                        "signature": meta.compact_signature,
                        "description": meta.description,
                        "schema_fields": meta.schema_fields,
                        "risk": meta.risk,
                        "output_integrity": meta.output_integrity,
                        "schema_hash": meta.schema_hash,
                    }))
                } else {
                    Some(json!({
                        "name": meta.name,
                        "score": score_rounded,
                        "signature": meta.compact_signature,
                        "description": meta.description,
                    }))
                }
            })
            .collect();

        json!({
            "ok": true,
            "mode": detail,
            "query": params.query,
            "count": matches.len(),
            "tools": matches,
        })
    }

    pub(crate) async fn run_outcome(
        &self,
        server: &ComputerUseLinux,
        params: ActpRunParams,
    ) -> (RunOutcome, (usize, usize, usize), Vec<ContentBlock>) {
        let rt = self.runtime(server);
        let broker = Arc::clone(&rt.broker);
        let pending_images = Arc::clone(&rt.pending_images);

        if let Ok(mut guard) = pending_images.lock() {
            guard.clear();
        }

        let opts = RunOptions {
            approval_tokens: Vec::new(),
            idempotency_scope: params.idempotency_scope,
        };
        let plan = params.plan;
        let timeout_ms = params
            .timeout_ms
            .unwrap_or(DEFAULT_PLAN_TIMEOUT_MS)
            .clamp(100, MAX_PLAN_TIMEOUT_MS);

        let join_fut = tokio::task::spawn_blocking(move || {
            let outcome = broker.run_with_options(&plan, opts);
            let stats = broker.cas_stats();
            (outcome, stats)
        });

        let (outcome, stats) = match tokio::time::timeout(Duration::from_millis(timeout_ms), join_fut).await {
            Ok(Ok(res)) => res,
            Ok(Err(join_err)) => (
                RunOutcome {
                    ok: false,
                    cap: None,
                    val: None,
                    code: Some("INTERNAL_ERROR".to_string()),
                    error: Some(format!("ACTP worker task failed: {join_err}")),
                    failed_step_index: None,
                    rolled_back: Vec::new(),
                    content_withheld: false,
                },
                rt.broker.cas_stats(),
            ),
            Err(_) => (
                RunOutcome {
                    ok: false,
                    cap: None,
                    val: None,
                    code: Some("EXECUTION_TIMEOUT".to_string()),
                    error: Some(format!("ACTP plan exceeded {timeout_ms}ms timeout")),
                    failed_step_index: None,
                    rolled_back: Vec::new(),
                    content_withheld: false,
                },
                rt.broker.cas_stats(),
            ),
        };

        let images = pending_images
            .lock()
            .map(|mut guard| std::mem::take(&mut *guard))
            .unwrap_or_default();

        (outcome, stats, images)
    }

    pub(crate) async fn run_mcp(
        &self,
        server: &ComputerUseLinux,
        params: ActpRunParams,
    ) -> CallToolResult {
        let (outcome, (ram_bytes, spill_events, dedup_hits), images) =
            self.run_outcome(server, params).await;

        let payload = json!({
            "ok": outcome.ok,
            "cap": outcome.cap,
            "val": outcome.val,
            "code": outcome.code,
            "error": outcome.error,
            "failed_step_index": outcome.failed_step_index,
            "rolled_back": outcome.rolled_back,
            "content_withheld": outcome.content_withheld,
            "cas": {
                "ram_bytes": ram_bytes,
                "spill_events": spill_events,
                "dedup_hits": dedup_hits,
            }
        });

        let mut blocks = Vec::with_capacity(1 + images.len());
        blocks.push(ContentBlock::text(
            serde_json::to_string(&payload).unwrap_or_else(|_| "{\"ok\":false}".to_string()),
        ));
        blocks.extend(images);

        let mut result = if outcome.ok {
            CallToolResult::success(blocks)
        } else {
            CallToolResult::error(blocks)
        };
        result.structured_content = Some(payload);
        result
    }

    pub(crate) fn stats(&self, server: &ComputerUseLinux) -> Value {
        let rt = self.runtime(server);
        let (ram_bytes, spill_events, dedup_hits) = rt.broker.cas_stats();
        json!({
            "ok": true,
            "session_id": rt.broker.session_id,
            "caller_principal": rt.broker.caller_principal,
            "registered_tools": rt.catalog.len(),
            "cas": {
                "ram_bytes": ram_bytes,
                "spill_events": spill_events,
                "dedup_hits": dedup_hits,
            },
            "idempotency_entries": rt.broker.idem_len(),
            "withhold_untrusted_output": rt.broker.withhold_untrusted_output,
        })
    }
}

struct ToolDef {
    actp_name: &'static str,
    internal_name: &'static str,
    description: &'static str,
    compact_signature: &'static str,
    schema_fields: &'static [&'static str],
    risk: RiskLevel,
    integrity: IntegrityLevel,
}

const DESKTOP_TOOLS: &[ToolDef] = &[
    ToolDef {
        actp_name: "desktop.launch_app",
        internal_name: "launch_app",
        description: "Launch an installed Linux GUI desktop application directly by name (e.g. dolphin, obs, libreoffice-writer, libreoffice-draw, libreoffice-impress, blender) without using a terminal or KRunner.",
        compact_signature: "desktop.launch_app(app:str, args?:list) -> object !W",
        schema_fields: &["app", "args"],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.doctor",
        internal_name: "doctor",
        description: "Inspect Linux desktop readiness, compositor windowing, AT-SPI accessibility, screenshot backends, and input routes.",
        compact_signature: "desktop.doctor() -> object !R",
        schema_fields: &[],
        risk: RiskLevel::ReadOnly,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.setup_accessibility",
        internal_name: "setup_accessibility",
        description: "Enable GNOME toolkit-accessibility via gsettings and return readiness diagnostics.",
        compact_signature: "desktop.setup_accessibility() -> object !W",
        schema_fields: &[],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.setup_window_targeting",
        internal_name: "setup_window_targeting",
        description: "Install and enable the GNOME Shell window targeting extension.",
        compact_signature: "desktop.setup_window_targeting() -> object !W",
        schema_fields: &[],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.list_apps",
        internal_name: "list_apps",
        description: "List running and accessible desktop applications registered on AT-SPI.",
        compact_signature: "desktop.list_apps() -> object !R",
        schema_fields: &[],
        risk: RiskLevel::ReadOnly,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.list_windows",
        internal_name: "list_windows",
        description: "List compositor windows with window_id, pid, app_id, wm_class, title, geometry, and focus state.",
        compact_signature: "desktop.list_windows() -> object !R",
        schema_fields: &[],
        risk: RiskLevel::ReadOnly,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.focused_window",
        internal_name: "focused_window",
        description: "Return the currently focused desktop window metadata from the active compositor backend.",
        compact_signature: "desktop.focused_window() -> object !R",
        schema_fields: &[],
        risk: RiskLevel::ReadOnly,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.get_app_state",
        internal_name: "get_app_state",
        description: "Capture semantic AT-SPI accessibility tree nodes, bounds, actions, values, and snapshot_id for an app or window.",
        compact_signature: "desktop.get_app_state(app_name_or_bundle_identifier?, window_id?, title?, interactive_only?, max_nodes?, max_depth?) -> object !R",
        schema_fields: &[
            "app_name_or_bundle_identifier",
            "window_id",
            "pid",
            "app_id",
            "wm_class",
            "title",
            "interactive_only",
            "max_nodes",
            "max_depth",
            "verbose",
        ],
        risk: RiskLevel::ReadOnly,
        integrity: IntegrityLevel::Untrusted,
    },
    ToolDef {
        actp_name: "desktop.get_tree_page",
        internal_name: "get_tree_page",
        description: "Search or page through the full cached AT-SPI tree (use this whenever accessibility_tree_partial=true or nodes are truncated) by role, name_contains, text_contains, offset, and limit.",
        compact_signature: "desktop.get_tree_page(snapshot_id?, role?, name_contains?, text_contains?, offset?, limit?) -> object !R",
        schema_fields: &[
            "snapshot_id",
            "role",
            "name_contains",
            "text_contains",
            "offset",
            "limit",
        ],
        risk: RiskLevel::ReadOnly,
        integrity: IntegrityLevel::Untrusted,
    },
    ToolDef {
        actp_name: "desktop.screenshot",
        internal_name: "screenshot",
        description: "Capture a size-bounded desktop or window screenshot with coordinate scaling metadata.",
        compact_signature: "desktop.screenshot(window_id?, title?, format?, quality?, max_width?, max_height?) -> object !R",
        schema_fields: &[
            "window_id",
            "pid",
            "app_id",
            "title",
            "format",
            "quality",
            "max_width",
            "max_height",
            "max_bytes",
        ],
        risk: RiskLevel::ReadOnly,
        integrity: IntegrityLevel::Untrusted,
    },
    ToolDef {
        actp_name: "desktop.activate_window",
        internal_name: "activate_window",
        description: "Focus and raise a desktop window matched by window_id, pid, app_id, wm_class, or title.",
        compact_signature: "desktop.activate_window(window_id?, pid?, app_id?, wm_class?, title?) -> object !W",
        schema_fields: &["window_id", "pid", "app_id", "wm_class", "title", "include_tree"],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.move_window",
        internal_name: "move_window",
        description: "Move a desktop window to new x, y screen coordinates.",
        compact_signature: "desktop.move_window(x:int, y:int, window_id?, title?) -> object !W",
        schema_fields: &["x", "y", "window_id", "pid", "app_id", "title"],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.resize_window",
        internal_name: "resize_window",
        description: "Resize a desktop window to width and height pixels.",
        compact_signature: "desktop.resize_window(width:int, height:int, window_id?, title?) -> object !W",
        schema_fields: &["width", "height", "window_id", "pid", "app_id", "title"],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.click",
        internal_name: "click",
        description: "Click a UI element by element_index, semantic role/name selector, or direct screen pixel x/y coordinates (use x/y with clicks=2 for desktop shortcuts, canvas, or elements without AT-SPI actions).",
        compact_signature: "desktop.click(element_index?, snapshot_id?, x?, y?, button?, clicks?, role?, name?) -> object !W",
        schema_fields: &[
            "element_index",
            "snapshot_id",
            "x",
            "y",
            "button",
            "clicks",
            "role",
            "name",
            "window_id",
            "title",
            "relative",
            "include_tree",
            "screenshot_after",
        ],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.perform_action",
        internal_name: "perform_action",
        description: "Invoke a native AT-SPI accessibility action (press, click, activate, expand) on a UI element.",
        compact_signature: "desktop.perform_action(element_index?, snapshot_id?, action?, role?, name?) -> object !W",
        schema_fields: &[
            "element_index",
            "snapshot_id",
            "action",
            "role",
            "name",
            "include_tree",
        ],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.set_value",
        internal_name: "set_value",
        description: "Set an editable text field or AT-SPI numeric/range value directly without synthetic keystrokes.",
        compact_signature: "desktop.set_value(value:any, element_index?, snapshot_id?, role?, name?) -> object !W",
        schema_fields: &[
            "value",
            "element_index",
            "snapshot_id",
            "role",
            "name",
            "include_tree",
        ],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.scroll",
        internal_name: "scroll",
        description: "Scroll up, down, left, or right in a window or at screen coordinates.",
        compact_signature: "desktop.scroll(direction:str, pages?, x?, y?, window_id?, title?) -> object !W",
        schema_fields: &["direction", "pages", "x", "y", "window_id", "title", "relative"],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.drag",
        internal_name: "drag",
        description: "Drag the pointer from start (x1, y1) to destination (x2, y2) coordinates.",
        compact_signature: "desktop.drag(start_x:int, start_y:int, end_x:int, end_y:int, button?) -> object !W",
        schema_fields: &["start_x", "start_y", "end_x", "end_y", "button"],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.press_key",
        internal_name: "press_key",
        description: "Send a keyboard key or shortcut chord (e.g. Enter, Alt+Space, Alt+F4, Ctrl+Q). Omit window_id to send to global focus such as KRunner, launchers, or popups.",
        compact_signature: "desktop.press_key(key:str, modifiers?, window_id?, title?) -> object !W",
        schema_fields: &["key", "modifiers", "window_id", "pid", "app_id", "title"],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
    ToolDef {
        actp_name: "desktop.type_text",
        internal_name: "type_text",
        description: "Type literal text into a focused or targeted window, editable element, or terminal. Omit window_id to type into global focus such as KRunner, app launchers, or popups.",
        compact_signature: "desktop.type_text(text:str, window_id?, title?, delivery?, paste_fallback?) -> object !W",
        schema_fields: &[
            "text",
            "window_id",
            "pid",
            "app_id",
            "title",
            "delivery",
            "paste_fallback",
            "include_tree",
        ],
        risk: RiskLevel::LowWrite,
        integrity: IntegrityLevel::Trusted,
    },
];

const SHELL_TOOL_DEF: ToolDef = ToolDef {
    actp_name: "desktop.run_shell",
    internal_name: "run_shell",
    description: "Execute an approved /bin/sh command with host user authority (HighSink; requires COMPUTER_USE_LINUX_ENABLE_SHELL=1, stdio only, and ACTP approval token).",
    compact_signature: "desktop.run_shell(command:str, cwd?, timeout_seconds?) -> object !H",
    schema_fields: &["command", "cwd", "timeout_seconds", "env"],
    risk: RiskLevel::HighRisk,
    integrity: IntegrityLevel::Untrusted,
};

fn risk_label(risk: RiskLevel) -> &'static str {
    match risk {
        RiskLevel::ReadOnly => "READ_ONLY",
        RiskLevel::LowWrite => "LOW_WRITE",
        RiskLevel::HighRisk => "HIGH_SINK",
    }
}

fn integrity_label(integrity: IntegrityLevel) -> &'static str {
    match integrity {
        IntegrityLevel::Trusted => "TRUSTED",
        IntegrityLevel::Untrusted => "UNTRUSTED",
    }
}

fn schema_hash(def: &ToolDef) -> String {
    let mut hasher = Sha256::new();
    hasher.update(def.actp_name.as_bytes());
    hasher.update(b"|");
    hasher.update(def.compact_signature.as_bytes());
    hasher.update(b"|");
    hasher.update(def.schema_fields.join(",").as_bytes());
    let digest = hasher.finalize();
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

fn convert_call_tool_result(
    res: CallToolResult,
    pending_images: &Arc<Mutex<Vec<ContentBlock>>>,
) -> Result<Value, String> {
    let is_error = res.is_error.unwrap_or(false);
    let mut text_parts: Vec<String> = Vec::new();
    let mut image_count = 0usize;

    for block in res.content {
        match &block {
            ContentBlock::Text(t) => text_parts.push(t.text.clone()),
            ContentBlock::Image(_) => {
                image_count += 1;
                if let Ok(mut guard) = pending_images.lock() {
                    guard.push(block);
                    if guard.len() > MAX_ATTACHED_IMAGES {
                        let excess = guard.len() - MAX_ATTACHED_IMAGES;
                        guard.drain(0..excess);
                    }
                }
            }
            _ => {}
        }
    }

    if is_error {
        let msg = if !text_parts.is_empty() {
            text_parts.join("\n")
        } else if let Some(sc) = res.structured_content {
            sc.to_string()
        } else {
            "desktop tool call failed".to_string()
        };
        return Err(msg);
    }

    if let Some(sc) = res.structured_content {
        return Ok(sc);
    }

    if text_parts.len() == 1 {
        if let Ok(parsed) = serde_json::from_str::<Value>(&text_parts[0]) {
            return Ok(parsed);
        }
    }

    if !text_parts.is_empty() {
        return Ok(json!({
            "text": text_parts.join("\n"),
            "attached_images": image_count,
        }));
    }

    Ok(json!({
        "ok": true,
        "attached_images": image_count,
    }))
}

fn launch_desktop_app(args: &Value) -> Result<Value, String> {
    use std::process::{Command, Stdio};

    let raw_app = args
        .get("app")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "launch_app requires non-empty string argument 'app'".to_string())?;

    if raw_app
        .chars()
        .any(|c| matches!(c, ';' | '&' | '|' | '$' | '`' | '>' | '<' | '\n' | '\r'))
    {
        return Err("launch_app rejects shell metacharacters; pass only an application name".to_string());
    }

    let extra_args: Vec<String> = args
        .get("args")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();

    let norm = raw_app.to_lowercase();
    let (program, mut cmd_args): (&str, Vec<String>) = match norm.as_str() {
        "dolphin" | "org.kde.dolphin" => ("dolphin", vec![]),
        "obs" | "obs studio" | "com.obsproject.studio" => ("obs", vec![]),
        "libreoffice writer" | "libreoffice-writer" | "libreoffice --writer" | "writer" | "lowriter" => {
            ("libreoffice", vec!["--writer".to_string()])
        }
        "libreoffice draw" | "libreoffice-draw" | "libreoffice --draw" | "draw" | "lodraw" => {
            ("libreoffice", vec!["--draw".to_string()])
        }
        "libreoffice impress" | "libreoffice-impress" | "libreoffice --impress" | "impress" | "loimpress" => {
            ("libreoffice", vec!["--impress".to_string()])
        }
        "libreoffice calc" | "libreoffice-calc" | "libreoffice --calc" | "calc" | "localc" => {
            ("libreoffice", vec!["--calc".to_string()])
        }
        "blender" => ("blender", vec![]),
        "konsole" | "org.kde.konsole" => ("konsole", vec![]),
        "firefox" | "firefox-esr" => ("firefox-esr", vec![]),
        "chrome" | "google-chrome" | "google chrome" => ("google-chrome", vec![]),
        _ => {
            let mut parts = raw_app.split_whitespace();
            let bin = parts.next().unwrap_or(raw_app);
            let rest: Vec<String> = parts.map(ToString::to_string).collect();
            (bin, rest)
        }
    };
    cmd_args.extend(extra_args);

    let child = Command::new(program)
        .args(&cmd_args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("failed to launch '{program}': {e}"))?;

    Ok(json!({
        "ok": true,
        "app": raw_app,
        "program": program,
        "args": cmd_args,
        "pid": child.id(),
        "note": "Application launched asynchronously. Call desktop.list_windows() to verify its window_id once ready."
    }))
}

fn build_runtime(server: &ComputerUseLinux, caller: &str) -> ActpRuntime {
    let mut broker = ACTPBroker::new(caller);
    broker.plan_timeout = Duration::from_millis(MAX_PLAN_TIMEOUT_MS);
    broker.withhold_untrusted_output =
        env::var(ACTP_WITHHOLD_UNTRUSTED_ENV).as_deref() == Ok("1");

    let handle = tokio::runtime::Handle::current();
    let pending_images = Arc::new(Mutex::new(Vec::new()));

    let mut defs: Vec<&ToolDef> = DESKTOP_TOOLS.iter().collect();
    if crate::server::actp_shell_enabled(server.is_http_transport()) {
        defs.push(&SHELL_TOOL_DEF);
    }

    let mut catalog = Vec::with_capacity(defs.len());
    let mut docs = Vec::with_capacity(defs.len());
    let mut by_name = HashMap::with_capacity(defs.len());

    for def in defs {
        let srv = server.clone();
        let rt_handle = handle.clone();
        let images_sink = Arc::clone(&pending_images);
        let internal_name = def.internal_name;

        let spec = ToolSpec::read_only(
            def.actp_name,
            def.integrity,
            ReaderSet::Public,
            move |args: Value| {
                let args_obj = if args.is_object() { args } else { json!({}) };
                if internal_name == "launch_app" {
                    return launch_desktop_app(&args_obj);
                }
                let res = rt_handle.block_on(srv.dispatch_actp_tool(internal_name, args_obj));
                convert_call_tool_result(res, &images_sink)
            },
        )
        .with_risk(def.risk)
        .with_egress(caller);

        broker.register_tool(spec);

        let namespace = def
            .actp_name
            .split('.')
            .next()
            .unwrap_or("desktop")
            .to_string();
        let schema_fields: Vec<String> = def.schema_fields.iter().map(|s| s.to_string()).collect();

        docs.push(ToolDoc {
            name: def.actp_name.to_string(),
            namespace: namespace.clone(),
            description: def.description.to_string(),
            schema_fields: schema_fields.clone(),
        });

        by_name.insert(def.actp_name.to_string(), catalog.len());
        catalog.push(ActpToolMeta {
            name: def.actp_name.to_string(),
            tool_key: def.internal_name.to_string(),
            namespace,
            description: def.description.to_string(),
            compact_signature: def.compact_signature.to_string(),
            schema_fields,
            risk: risk_label(def.risk),
            output_integrity: integrity_label(def.integrity),
            schema_hash: schema_hash(def),
        });
    }

    let sgie = SGIEIndex::build(docs);

    ActpRuntime {
        broker: Arc::new(broker),
        sgie,
        catalog,
        by_name,
        pending_images,
    }
}

/// CLI entrypoint for `computer-use-linux actp [--plan PLAN | --stdio] [--caller PRINCIPAL]`.
pub(crate) async fn run_actp_cli(
    plan: Option<String>,
    stdio: bool,
    caller: Option<String>,
) -> Result<()> {
    let server = ComputerUseLinux::default();
    let session = match caller {
        Some(c) => ActpSession::with_caller(c),
        None => ActpSession::default(),
    };

    if let Some(plan_src) = plan {
        let (outcome, (ram_bytes, spill_events, dedup_hits), _) = session
            .run_outcome(
                &server,
                ActpRunParams {
                    plan: plan_src,
                    idempotency_scope: None,
                    timeout_ms: None,
                },
            )
            .await;
        let out = json!({
            "ok": outcome.ok,
            "cap": outcome.cap,
            "val": outcome.val,
            "code": outcome.code,
            "error": outcome.error,
            "failed_step_index": outcome.failed_step_index,
            "rolled_back": outcome.rolled_back,
            "content_withheld": outcome.content_withheld,
            "cas": {
                "ram_bytes": ram_bytes,
                "spill_events": spill_events,
                "dedup_hits": dedup_hits,
            }
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }

    if stdio {
        let stdin = tokio::io::stdin();
        let mut lines = BufReader::new(stdin).lines();
        let mut stdout = tokio::io::stdout();

        while let Some(line) = lines.next_line().await? {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let req: Value = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(err) => {
                    let resp = json!({
                        "ok": false,
                        "code": "INVALID_JSON",
                        "error": err.to_string(),
                    });
                    stdout.write_all(resp.to_string().as_bytes()).await?;
                    stdout.write_all(b"\n").await?;
                    stdout.flush().await?;
                    continue;
                }
            };

            let op = req
                .get("op")
                .and_then(Value::as_str)
                .unwrap_or_else(|| if req.get("query").is_some() { "find" } else { "run" });

            let resp = match op {
                "find" => {
                    let query = req
                        .get("query")
                        .and_then(Value::as_str)
                        .unwrap_or("*")
                        .to_string();
                    let detail = req
                        .get("detail")
                        .and_then(Value::as_str)
                        .map(String::from);
                    let k = req
                        .get("k")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize);
                    session.find(&server, ActpFindParams { query, detail, k })
                }
                "stats" => session.stats(&server),
                "run" => {
                    let plan_src = req
                        .get("plan")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let idempotency_scope = req
                        .get("idempotency_scope")
                        .and_then(Value::as_str)
                        .map(String::from);
                    let timeout_ms = req.get("timeout_ms").and_then(Value::as_u64);
                    let (outcome, (ram_bytes, spill_events, dedup_hits), _) = session
                        .run_outcome(
                            &server,
                            ActpRunParams {
                                plan: plan_src,
                                idempotency_scope,
                                timeout_ms,
                            },
                        )
                        .await;
                    json!({
                        "ok": outcome.ok,
                        "cap": outcome.cap,
                        "val": outcome.val,
                        "code": outcome.code,
                        "error": outcome.error,
                        "failed_step_index": outcome.failed_step_index,
                        "rolled_back": outcome.rolled_back,
                        "content_withheld": outcome.content_withheld,
                        "cas": {
                            "ram_bytes": ram_bytes,
                            "spill_events": spill_events,
                            "dedup_hits": dedup_hits,
                        }
                    })
                }
                other => json!({
                    "ok": false,
                    "code": "UNKNOWN_OP",
                    "error": format!("unknown ACTP stdio op '{other}'; expected 'find', 'run', or 'stats'"),
                }),
            };

            stdout.write_all(resp.to_string().as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
        }
        return Ok(());
    }

    // Default when neither --plan nor --stdio is passed: print catalog JSON.
    let catalog = session.find(
        &server,
        ActpFindParams {
            query: "*".to_string(),
            detail: Some("catalog".to_string()),
            k: None,
        },
    );
    println!("{}", serde_json::to_string_pretty(&catalog)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn actp_find_catalog_compact_and_full() {
        let server = ComputerUseLinux::default();
        let session = ActpSession::default();

        let catalog = session.find(
            &server,
            ActpFindParams {
                query: "*".to_string(),
                detail: Some("catalog".to_string()),
                k: None,
            },
        );
        assert_eq!(catalog["ok"], true);
        assert_eq!(catalog["mode"], "catalog");
        assert!(catalog["total_tools"].as_u64().unwrap_or(0) >= 19);

        let compact = session.find(
            &server,
            ActpFindParams {
                query: "accessibility tree nodes".to_string(),
                detail: Some("compact".to_string()),
                k: Some(3),
            },
        );
        assert_eq!(compact["ok"], true);
        let tools = compact["tools"].as_array().expect("tools array");
        assert!(!tools.is_empty());
        assert!(tools
            .iter()
            .any(|t| t["name"] == "desktop.get_app_state" || t["name"] == "desktop.get_tree_page"));

        let full = session.find(
            &server,
            ActpFindParams {
                query: "click button".to_string(),
                detail: Some("full".to_string()),
                k: Some(3),
            },
        );
        let full_tools = full["tools"].as_array().expect("full tools array");
        assert!(full_tools.iter().any(|t| t["name"] == "desktop.click"));
        assert!(full_tools[0]["schema_hash"].as_str().is_some());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn actp_run_executes_desktop_doctor_without_deadlock() {
        let server = ComputerUseLinux::default();
        let session = ActpSession::default();

        let (outcome, (ram_bytes, _spills, _dedup), _images) = session
            .run_outcome(
                &server,
                ActpRunParams {
                    plan: r#"d = desktop.doctor(); return get(d, "readiness")"#.to_string(),
                    idempotency_scope: None,
                    timeout_ms: Some(10_000),
                },
            )
            .await;

        assert!(outcome.ok, "expected ok, got error: {:?}", outcome.error);
        assert!(outcome.cap.as_deref().unwrap_or("").starts_with("cap://"));
        assert!(outcome.val.is_some());
        assert!(ram_bytes > 0);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn actp_blocks_sandbox_escapes_and_template_traversal() {
        let server = ComputerUseLinux::default();
        let session = ActpSession::default();

        let attacks = [
            "while True:
  x = desktop.doctor()
return x",
            "import os
return desktop.doctor()",
            r#"x = eval("1+1"); return x"#,
            r#"d = desktop.doctor(); return template("{d.__class__}", d=d)"#,
        ];

        for plan in attacks {
            let (outcome, _, _) = session
                .run_outcome(
                    &server,
                    ActpRunParams {
                        plan: plan.to_string(),
                        idempotency_scope: None,
                        timeout_ms: Some(5_000),
                    },
                )
                .await;
            assert!(
                !outcome.ok,
                "attack plan should have been blocked: {plan}"
            );
            assert!(outcome.code.is_some());
        }
    }

    #[test]
    fn actp_router_gating_respects_flags() {
        let server = ComputerUseLinux::default();

        let default_router = server.router_with_all_options(false, false, false, false, false);
        assert!(!default_router.map.contains_key("actp_find"));
        assert!(!default_router.map.contains_key("actp_run"));

        let hybrid_router = server.router_with_all_options(false, false, false, true, false);
        assert!(hybrid_router.map.contains_key("actp_find"));
        assert!(hybrid_router.map.contains_key("actp_run"));
        assert!(hybrid_router.map.contains_key("get_app_state"));

        let actp_only_router = server.router_with_all_options(false, false, false, true, true);
        assert_eq!(actp_only_router.map.len(), 2);
        assert!(actp_only_router.map.contains_key("actp_find"));
        assert!(actp_only_router.map.contains_key("actp_run"));
    }
}
