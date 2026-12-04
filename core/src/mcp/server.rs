//! A local MCP server (SPEC.md §11), so Claude Code or any other MCP client can read the
//! user's calendars, find free time and create events through horin.
//!
//! Off by default. When on, it listens on 127.0.0.1 only, speaks MCP's Streamable HTTP
//! transport (plain JSON responses, no SSE stream) and answers only requests carrying the
//! bearer token, which lives in the Keychain. Requests with a non-local `Origin` are refused,
//! so web pages can't reach it. Same model as zora's server.

use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{
    ALLOW, AUTHORIZATION, CONTENT_TYPE, HeaderValue, ORIGIN, WWW_AUTHENTICATE,
    X_CONTENT_TYPE_OPTIONS,
};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, watch};

use crate::state::{AppState, lock};

const PATH: &str = "/mcp";
const KEYCHAIN_SERVICE: &str = "com.github.pwittchen.horin";
const KEYCHAIN_ACCOUNT: &str = "mcp-token";
/// Newest first; the first is offered to clients that ask for another one.
const PROTOCOL_VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const MAX_BODY: usize = 1024 * 1024;
const MAX_BATCH: usize = 50;
/// Open client connections at once; MCP clients use one or two.
const MAX_CONNECTIONS: usize = 8;
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);

pub fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}{PATH}")
}

// ------------------------------------------------------------------ lifecycle

#[derive(Default)]
pub struct McpServer {
    inner: Mutex<Running>,
}

#[derive(Default)]
struct Running {
    /// Dropping it stops the accept loop and every open connection.
    stop: Option<watch::Sender<()>>,
    port: u16,
    error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct McpStatus {
    pub running: bool,
    pub url: String,
    pub error: Option<String>,
}

impl McpServer {
    pub fn status(&self, port: u16) -> McpStatus {
        let r = lock(&self.inner);
        McpStatus {
            running: r.stop.is_some(),
            url: url(if r.stop.is_some() { r.port } else { port }),
            error: r.error.clone(),
        }
    }

    /// Starts or stops the server to match the setting.
    pub async fn apply(&self, app: &AppHandle, enabled: bool, port: u16) {
        {
            let mut r = lock(&self.inner);
            r.stop = None;
            r.error = None;
        }
        if !enabled {
            return;
        }
        let started = async {
            tokio::task::spawn_blocking(token)
                .await
                .map_err(|e| e.to_string())??; // made on first enable
            TcpListener::bind(("127.0.0.1", port))
                .await
                .map_err(|e| format!("Couldn't listen on port {port}: {e}"))
        }
        .await;
        let mut r = lock(&self.inner);
        match started {
            Ok(listener) => {
                let (tx, rx) = watch::channel(());
                r.stop = Some(tx);
                r.port = port;
                tauri::async_runtime::spawn(serve(app.clone(), listener, rx));
            }
            Err(e) => {
                eprintln!("horin: MCP server not started: {e}");
                r.error = Some(e);
            }
        }
    }
}

async fn serve(app: AppHandle, listener: TcpListener, mut stop: watch::Receiver<()>) {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        tokio::select! {
            _ = stop.changed() => break,
            accepted = listener.accept() => {
                let Ok((stream, _)) = accepted else { continue };
                let Ok(slot) = slots.clone().try_acquire_owned() else {
                    continue; // dropping the stream closes it
                };
                let (app, mut stop) = (app.clone(), stop.clone());
                tauri::async_runtime::spawn(async move {
                    let _slot = slot;
                    let service = service_fn(move |req| handle(app.clone(), req));
                    let conn = http1::Builder::new()
                        .timer(TokioTimer::new())
                        .header_read_timeout(HEADER_TIMEOUT)
                        .serve_connection(TokioIo::new(stream), service);
                    tokio::select! {
                        _ = conn => {}
                        _ = stop.changed() => {}
                    }
                });
            }
        }
    }
}

// ------------------------------------------------------------------ token

/// Read from the Keychain once per launch.
static TOKEN: Mutex<Option<String>> = Mutex::new(None);

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The bearer token clients must send, made on first use. Blocking (Keychain).
pub fn token() -> Result<String, String> {
    if let Some(t) = lock(&TOKEN).clone() {
        return Ok(t);
    }
    match security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT) {
        Ok(bytes) if !bytes.is_empty() => {
            let t = String::from_utf8_lossy(&bytes).into_owned();
            *lock(&TOKEN) = Some(t.clone());
            Ok(t)
        }
        _ => new_token(),
    }
}

/// Replaces the token; clients set up with the old one stop working at once. Blocking.
pub fn new_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    security_framework::random::SecRandom::default()
        .copy_bytes(&mut bytes)
        .map_err(|e| format!("Couldn't make a token: {e}"))?;
    let t = hex(&bytes);
    security_framework::passwords::set_generic_password(
        KEYCHAIN_SERVICE,
        KEYCHAIN_ACCOUNT,
        t.as_bytes(),
    )
    .map_err(|e| format!("Couldn't save the token in the Keychain: {e}"))?;
    *lock(&TOKEN) = Some(t.clone());
    Ok(t)
}

/// The command that adds horin to Claude Code.
pub fn claude_command(port: u16, token: &str) -> String {
    format!(
        "claude mcp add --transport http horin {} --header \"Authorization: Bearer {token}\"",
        url(port)
    )
}

/// The snippet for clients configured by file.
pub fn json_config(port: u16, token: &str) -> String {
    serde_json::to_string_pretty(&json!({
        "mcpServers": {
            "horin": {
                "type": "http",
                "url": url(port),
                "headers": {"Authorization": format!("Bearer {token}")}
            }
        }
    }))
    .unwrap_or_default()
}

/// Compares without an early exit, so timing doesn't leak the token.
fn same_secret(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

// ------------------------------------------------------------------ HTTP

type Reply = Response<Full<Bytes>>;

fn reply(status: StatusCode, body: Option<&Value>) -> Reply {
    let mut r = Response::builder()
        .status(status)
        .header(X_CONTENT_TYPE_OPTIONS, "nosniff");
    if body.is_some() {
        r = r.header(CONTENT_TYPE, "application/json");
    }
    let bytes = body.map_or_else(Bytes::new, |b| Bytes::from(b.to_string()));
    r.body(Full::new(bytes)).unwrap_or_default()
}

/// Browsers send an `Origin`; only local pages (and clients without one) may call.
pub fn origin_allowed(origin: Option<&str>) -> bool {
    let Some(o) = origin else { return true };
    let Some(rest) = o
        .strip_prefix("http://")
        .or_else(|| o.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default();
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']')
            .next()
            .map(|h| format!("[{h}]"))
            .unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default().to_owned()
    };
    matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]")
}

async fn handle(app: AppHandle, req: Request<Incoming>) -> Result<Reply, Infallible> {
    if req.uri().path() != PATH {
        return Ok(reply(StatusCode::NOT_FOUND, None));
    }
    if !origin_allowed(req.headers().get(ORIGIN).and_then(|v| v.to_str().ok())) {
        return Ok(reply(StatusCode::FORBIDDEN, None));
    }
    let expected = lock(&TOKEN).clone().map(|t| format!("Bearer {t}"));
    let given = req.headers().get(AUTHORIZATION).map(HeaderValue::as_bytes);
    if !matches!((&expected, given), (Some(e), Some(g)) if same_secret(e.as_bytes(), g)) {
        let mut r = reply(
            StatusCode::UNAUTHORIZED,
            Some(
                &json!({"error": "horin's MCP token is missing or wrong; copy the command again from horin's Settings → MCP"}),
            ),
        );
        r.headers_mut()
            .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        return Ok(r);
    }
    if req.method() != Method::POST {
        let mut r = reply(StatusCode::METHOD_NOT_ALLOWED, None);
        r.headers_mut()
            .insert(ALLOW, HeaderValue::from_static("POST"));
        return Ok(r);
    }
    let Ok(body) = Limited::new(req.into_body(), MAX_BODY).collect().await else {
        return Ok(reply(StatusCode::PAYLOAD_TOO_LARGE, None));
    };
    let Ok(message) = serde_json::from_slice::<Value>(&body.to_bytes()) else {
        return Ok(reply(
            StatusCode::BAD_REQUEST,
            Some(&rpc_error(Value::Null, -32700, "Parse error")),
        ));
    };
    let answer = match message {
        Value::Array(batch) if batch.len() > MAX_BATCH => Some(rpc_error(
            Value::Null,
            -32600,
            "Too many requests in one batch",
        )),
        Value::Array(batch) => {
            let mut out = vec![];
            for m in batch {
                out.extend(rpc(&app, m).await);
            }
            (!out.is_empty()).then_some(Value::Array(out))
        }
        m => rpc(&app, m).await,
    };
    Ok(match answer {
        Some(a) => reply(StatusCode::OK, Some(&a)),
        None => reply(StatusCode::ACCEPTED, None),
    })
}

// ------------------------------------------------------------------ JSON-RPC

#[allow(clippy::needless_pass_by_value)]
fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The name of the client that last introduced itself (for the activity log and toasts).
static CLIENT: Mutex<Option<String>> = Mutex::new(None);

pub fn client_name() -> String {
    lock(&CLIENT)
        .clone()
        .unwrap_or_else(|| "an MCP client".into())
}

async fn rpc(app: &AppHandle, m: Value) -> Option<Value> {
    let id = m.get("id").cloned()?;
    if m.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(rpc_error(id, -32600, "Invalid Request"));
    }
    let method = m.get("method").and_then(Value::as_str)?;
    let params = m.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => {
            let asked = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let version = PROTOCOL_VERSIONS
                .iter()
                .find(|v| **v == asked)
                .unwrap_or(&PROTOCOL_VERSIONS[0]);
            if let Some(name) = params
                .pointer("/clientInfo/title")
                .or_else(|| params.pointer("/clientInfo/name"))
                .and_then(Value::as_str)
            {
                *lock(&CLIENT) = Some(pretty_client(name));
            }
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "horin", "title": "horin", "version": env!("CARGO_PKG_VERSION")},
                "instructions": super::tools::instructions(),
            })
        }
        "ping" => json!({}),
        "tools/list" => {
            let allow_changes = lock(&app.state::<AppState>().config).mcp.allow_changes;
            json!({"tools": super::tools::list(allow_changes)})
        }
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match super::tools::call(app, &name, args).await {
                Ok(v) => {
                    let text = serde_json::to_string_pretty(&v).unwrap_or_default();
                    json!({"content": [{"type": "text", "text": text}], "structuredContent": v, "isError": false})
                }
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            }
        }
        _ => return Some(rpc_error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// "claude-code" → "Claude Code".
fn pretty_client(name: &str) -> String {
    if name.contains(' ') {
        return name.to_owned();
    }
    name.split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins() {
        assert!(origin_allowed(None));
        assert!(origin_allowed(Some("http://localhost:3000")));
        assert!(origin_allowed(Some("http://127.0.0.1")));
        assert!(origin_allowed(Some("http://[::1]:8080")));
        assert!(!origin_allowed(Some("https://evil.example")));
        assert!(!origin_allowed(Some("http://localhost.evil.example")));
        assert!(!origin_allowed(Some("null")));
    }

    #[test]
    fn secrets_compare() {
        assert!(same_secret(b"abc", b"abc"));
        assert!(!same_secret(b"abc", b"abd"));
        assert!(!same_secret(b"abc", b"abcd"));
    }

    #[test]
    fn command_has_the_token() {
        let c = claude_command(7387, "T0K");
        assert!(c.contains("http://127.0.0.1:7387/mcp"));
        assert!(c.contains("Authorization: Bearer T0K"));
        assert!(json_config(7387, "T0K").contains("Bearer T0K"));
    }

    #[test]
    fn client_names() {
        assert_eq!(pretty_client("claude-code"), "Claude Code");
        assert_eq!(pretty_client("Claude Desktop"), "Claude Desktop");
        assert_eq!(hex(&[0, 255, 16]), "00ff10");
    }
}
