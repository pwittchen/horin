//! A local MCP server (SPEC.md §11), so Claude Code or any other MCP client can read the
//! user's calendars, find free time and create events through horin.
//!
//! Off by default. When on, it listens on 127.0.0.1 only, speaks MCP's Streamable HTTP
//! transport (plain JSON responses, no SSE stream) and answers only requests that carry the
//! bearer token (kept in the Keychain), name a local `Host` and have no `Origin`, so neither
//! web pages nor DNS rebinding can reach it. Clients that speak stdio go through `horin mcp`
//! ([`super::bridge`]), which reads the token from `~/.horin/mcp.json` (0600), so their own
//! config files never hold it.

use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{
    ALLOW, AUTHORIZATION, CONTENT_TYPE, HOST, HeaderMap, HeaderValue, ORIGIN, WWW_AUTHENTICATE,
    X_CONTENT_TYPE_OPTIONS,
};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, watch};

use super::token::{self, Endpoint};
use crate::state::{AppState, lock};

const PATH: &str = "/mcp";
/// Newest first; the first is offered to clients that ask for another one.
const PROTOCOL_VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const MAX_BODY: usize = 1024 * 1024;
const MAX_BATCH: usize = 50;
/// Open client connections at once; MCP clients use one or two.
const MAX_CONNECTIONS: usize = 8;
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);
/// How many ports after the configured one are tried when it's taken.
const PORT_TRIES: u16 = 20;
/// A request this soon after the last one doesn't re-announce the status to the windows.
const STATUS_QUIET_MS: i64 = 30_000;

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
    /// Why the server isn't running although enabled, or a problem it runs with.
    error: Option<String>,
    /// The Keychain couldn't be used (the token lives in memory only).
    token_note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct McpStatus {
    pub running: bool,
    /// Where it listens (it may have moved past a taken port), else the configured one.
    pub port: u16,
    pub url: String,
    pub error: Option<String>,
    /// The client that last introduced itself.
    pub client: Option<String>,
    /// When a client last made a request (ms since the epoch), since the server started.
    pub last_seen: Option<i64>,
}

/// The token requests are checked against (none: every request is refused).
static TOKEN: Mutex<Option<String>> = Mutex::new(None);
/// See [`McpStatus::last_seen`].
static LAST_SEEN: Mutex<Option<i64>> = Mutex::new(None);

impl McpServer {
    pub fn status(&self, port: u16) -> McpStatus {
        let r = lock(&self.inner);
        let running = r.stop.is_some();
        let port = if running { r.port } else { port };
        McpStatus {
            running,
            port,
            url: url(port),
            error: r.error.clone().or_else(|| r.token_note.clone()),
            client: lock(&CLIENT).clone(),
            last_seen: if running { *lock(&LAST_SEEN) } else { None },
        }
    }

    /// Starts or stops the server to match the setting.
    pub async fn apply(&self, app: &AppHandle, enabled: bool, port: u16) {
        self.stop();
        {
            let mut r = lock(&self.inner);
            r.error = None;
        }
        if !enabled {
            return;
        }
        let started = async {
            let (t, store) = tokio::task::spawn_blocking(|| token::load(true))
                .await
                .map_err(|e| e.to_string())??; // made on first enable
            let t = t.ok_or("Couldn't make a token")?;
            Ok::<_, String>((t, store, bind(port).await?))
        }
        .await;
        match started {
            Ok((t, store, listener)) => {
                let port = listener.local_addr().map_or(port, |a| a.port());
                *lock(&TOKEN) = Some(t.clone());
                *lock(&LAST_SEEN) = None;
                let (tx, rx) = watch::channel(());
                let file_error = publish_endpoint(port, t);
                let mut r = lock(&self.inner);
                r.stop = Some(tx);
                r.port = port;
                r.error = file_error;
                r.token_note = store.note();
                tauri::async_runtime::spawn(serve(app.clone(), listener, rx));
            }
            Err(e) => {
                eprintln!("horin: MCP server not started: {e}");
                lock(&self.inner).error = Some(e);
            }
        }
    }

    /// Stops listening; the bridge file goes with it.
    pub fn stop(&self) {
        if lock(&self.inner).stop.take().is_some() {
            token::remove_endpoint();
        }
    }

    /// The token to show in Settings (made only when the server is on). Blocking (Keychain).
    pub fn token(&self, create: bool) -> Result<Option<String>, String> {
        if let Some(t) = lock(&TOKEN).clone() {
            return Ok(Some(t));
        }
        let (t, store) = token::load(create)?;
        lock(&self.inner).token_note = store.note();
        Ok(t)
    }

    /// Replaces the token: HTTP clients need the new one; `horin mcp` picks it up by itself.
    /// Blocking (Keychain).
    pub fn regenerate_token(&self) -> Result<(), String> {
        let (t, store) = token::regenerate()?;
        *lock(&TOKEN) = Some(t.clone());
        let mut r = lock(&self.inner);
        r.token_note = store.note();
        if r.stop.is_some() {
            r.error = publish_endpoint(r.port, t);
        }
        Ok(())
    }
}

/// 127.0.0.1 only: the configured port, or the next free one.
async fn bind(port: u16) -> Result<TcpListener, String> {
    let last = port.saturating_add(PORT_TRIES);
    let mut error = String::new();
    for p in port..=last {
        match TcpListener::bind(("127.0.0.1", p)).await {
            Ok(l) => return Ok(l),
            Err(e) => error = e.to_string(),
        }
    }
    Err(format!("Couldn't listen on ports {port}–{last}: {error}"))
}

/// Writes `~/.horin/mcp.json` for the stdio bridge; the problem, if any.
fn publish_endpoint(port: u16, token: String) -> Option<String> {
    let ep = Endpoint {
        port,
        token,
        pid: std::process::id(),
    };
    token::write_endpoint(&ep).err().map(|e| {
        format!(
            "Couldn't write {} for `horin mcp`: {e}",
            token::endpoint_path().display()
        )
    })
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

/// A client made a request: tell the windows when it's the first in a while (MCP indicator).
fn seen(app: &AppHandle) {
    let now = chrono::Utc::now().timestamp_millis();
    let before = lock(&LAST_SEEN).replace(now);
    if before.is_none_or(|b| now - b > STATUS_QUIET_MS) {
        let _ = app.emit("mcp://status", ());
    }
}

// ------------------------------------------------------------------ client config

/// The app's own binary, which runs the stdio bridge as `horin mcp`.
fn bridge_command() -> String {
    const INSTALLED: &str = "/Applications/horin.app/Contents/MacOS/horin";
    std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
        // A quarantined app runs from a random read-only copy that goes away.
        .filter(|p| !p.contains("/AppTranslocation/"))
        .unwrap_or_else(|| INSTALLED.into())
}

/// Single-quotes `s` for a POSIX shell when it needs it.
fn shell_quote(s: &str) -> String {
    if s.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"/._-+".contains(&b))
    {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// Settings → MCP → Copy client config. `claude_code` and `claude_desktop` go through the
/// stdio bridge (no token in their config); `http` connects directly and holds the token.
pub fn client_config(kind: &str, port: u16, token: Option<&str>) -> Result<String, String> {
    let need_token = || token.ok_or_else(|| "Turn the MCP server on first".to_owned());
    let pretty = |v: &Value| serde_json::to_string_pretty(v).map_err(|e| e.to_string());
    let bridge = bridge_command();
    match kind {
        "claude_code" => Ok(format!(
            "claude mcp add --scope user horin -- {} mcp",
            shell_quote(&bridge)
        )),
        "claude_desktop" => pretty(&json!({
            "mcpServers": {"horin": {"command": bridge, "args": ["mcp"]}}
        })),
        "http" => pretty(&json!({
            "mcpServers": {
                "horin": {
                    "type": "http",
                    "url": url(port),
                    "headers": {"Authorization": format!("Bearer {}", need_token()?)}
                }
            }
        })),
        _ => Err(format!("Unknown client: {kind}")),
    }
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

/// The Host / Origin / token checks every request passes (SPEC.md §11.2).
pub fn check_request(
    headers: &HeaderMap,
    token: Option<&str>,
) -> Result<(), (StatusCode, &'static str)> {
    // Browsers send an Origin on every cross-origin and POST request, and MCP clients don't:
    // no web page may talk to the server, not even a local one.
    if headers.contains_key(ORIGIN) {
        return Err((
            StatusCode::FORBIDDEN,
            "Forbidden: requests from browsers are not allowed",
        ));
    }
    // A DNS-rebound name resolves to 127.0.0.1 but keeps its own Host.
    let host = headers
        .get(HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let name = host
        .rsplit_once(':')
        .filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit()))
        .map_or(host, |(h, _)| h);
    if !(name == "127.0.0.1" || name.eq_ignore_ascii_case("localhost")) {
        return Err((StatusCode::FORBIDDEN, "Forbidden: invalid Host"));
    }
    let given = headers
        .get(AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|a| a.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map_or("", |(_, t)| t.trim());
    match token {
        Some(t) if !given.is_empty() && token::ct_eq(given.as_bytes(), t.as_bytes()) => Ok(()),
        _ => Err((
            StatusCode::UNAUTHORIZED,
            "horin's MCP token is missing or wrong; copy the client config again from horin's Settings → MCP",
        )),
    }
}

async fn handle(app: AppHandle, req: Request<Incoming>) -> Result<Reply, Infallible> {
    if req.uri().path() != PATH {
        return Ok(reply(StatusCode::NOT_FOUND, None));
    }
    let token = lock(&TOKEN).clone();
    if let Err((status, msg)) = check_request(req.headers(), token.as_deref()) {
        let mut r = reply(status, Some(&json!({"error": msg})));
        if status == StatusCode::UNAUTHORIZED {
            r.headers_mut()
                .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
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
    seen(&app);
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

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, HeaderValue::from_str(v).unwrap());
        }
        h
    }

    #[test]
    fn requests_need_a_local_host_no_origin_and_the_token() {
        let ok = [("host", "127.0.0.1:7387"), ("authorization", "Bearer T0K")];
        assert!(check_request(&headers(&ok), Some("T0K")).is_ok());
        let h = headers(&[("host", "localhost"), ("authorization", "bearer T0K")]);
        assert!(check_request(&h, Some("T0K")).is_ok());
        // no token configured, wrong or missing token
        assert_eq!(
            check_request(&headers(&ok), None).unwrap_err().0,
            StatusCode::UNAUTHORIZED
        );
        let h = headers(&[("host", "127.0.0.1"), ("authorization", "Bearer T0")]);
        assert_eq!(
            check_request(&h, Some("T0K")).unwrap_err().0,
            StatusCode::UNAUTHORIZED
        );
        let h = headers(&[("host", "127.0.0.1"), ("authorization", "Basic T0K")]);
        assert_eq!(
            check_request(&h, Some("T0K")).unwrap_err().0,
            StatusCode::UNAUTHORIZED
        );
        // any browser origin, even a local one
        let mut h = headers(&ok);
        h.insert(ORIGIN, HeaderValue::from_static("http://localhost:3000"));
        assert_eq!(
            check_request(&h, Some("T0K")).unwrap_err().0,
            StatusCode::FORBIDDEN
        );
        // DNS rebinding and missing Host
        for host in [
            "evil.example:7387",
            "localhost.evil.example",
            "127.0.0.1.nip.io",
        ] {
            let h = headers(&[("host", host), ("authorization", "Bearer T0K")]);
            assert_eq!(
                check_request(&h, Some("T0K")).unwrap_err().0,
                StatusCode::FORBIDDEN
            );
        }
        let h = headers(&[("authorization", "Bearer T0K")]);
        assert_eq!(
            check_request(&h, Some("T0K")).unwrap_err().0,
            StatusCode::FORBIDDEN
        );
    }

    #[test]
    fn client_configs() {
        let http = client_config("http", 7387, Some("T0K")).unwrap();
        assert!(http.contains("http://127.0.0.1:7387/mcp"));
        assert!(http.contains("Bearer T0K"));
        assert!(client_config("http", 7387, None).is_err());
        // The stdio ones never hold the token.
        let code = client_config("claude_code", 7387, Some("T0K")).unwrap();
        assert!(code.starts_with("claude mcp add --scope user horin -- "));
        assert!(code.ends_with(" mcp") && !code.contains("T0K"));
        let desktop = client_config("claude_desktop", 7387, Some("T0K")).unwrap();
        assert!(desktop.contains("\"mcp\"") && !desktop.contains("T0K"));
        assert!(client_config("nope", 7387, None).is_err());
    }

    #[test]
    fn quoting() {
        assert_eq!(
            shell_quote("/Applications/horin.app/Contents/MacOS/horin"),
            "/Applications/horin.app/Contents/MacOS/horin"
        );
        assert_eq!(shell_quote("/Users/a b/horin"), "'/Users/a b/horin'");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
    }

    #[test]
    fn client_names() {
        assert_eq!(pretty_client("claude-code"), "Claude Code");
        assert_eq!(pretty_client("Claude Desktop"), "Claude Desktop");
    }
}
