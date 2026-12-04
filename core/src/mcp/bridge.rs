//! `horin mcp`: a stdio ↔ HTTP bridge for MCP clients (SPEC.md §11.2). It reads the port and
//! token of the running app from `~/.horin/mcp.json`, forwards each newline-delimited JSON-RPC
//! message from stdin as a POST to `/mcp` and writes every message of the answer as one line
//! to stdout. The client's own config holds only the command, never the token.
//!
//! The server keeps no sessions, so the bridge outlives horin restarts and token changes: when
//! a request can't get through, it reads `mcp.json` again and retries once.

use std::io::{self, BufRead, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::{Value, json};

use super::token::{self, Endpoint};

pub const NOT_RUNNING: &str =
    "horin is not running or its MCP server is off: turn it on in horin's Settings → MCP";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// Tools that wait on `EventKit` or Google can take a while.
const READ_TIMEOUT: Duration = Duration::from_secs(120);

/// `horin mcp`. Returns the process exit code.
pub fn run() -> i32 {
    let Some(ep) = token::read_endpoint() else {
        eprintln!("{NOT_RUNNING}");
        return 1;
    };
    run_with(
        ep,
        token::read_endpoint,
        io::stdin().lock(),
        &mut io::stdout().lock(),
    )
}

#[derive(Debug)]
enum Failure {
    /// Nothing listens there (horin quit or moved to another port).
    Unreachable,
    Other(String),
}

/// The bridge loop: `input` lines → the server, answers → `out`. `reload` reads the endpoint
/// again when the current one stops working.
pub fn run_with(
    mut ep: Endpoint,
    reload: impl Fn() -> Option<Endpoint>,
    input: impl BufRead,
    out: &mut impl Write,
) -> i32 {
    // Fail fast with a clear message when nothing listens at start.
    if TcpStream::connect_timeout(&addr(ep.port), CONNECT_TIMEOUT).is_err() {
        eprintln!("{NOT_RUNNING}");
        return 1;
    }
    for line in input.lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let id = match serde_json::from_str::<Value>(line) {
            Ok(m) => m.get("id").cloned().unwrap_or(Value::Null),
            Err(e) => {
                emit(
                    out,
                    &rpc_error(&Value::Null, -32700, &format!("Parse error: {e}")),
                );
                continue;
            }
        };
        let mut answer = post(&ep, line);
        if matches!(answer, Err(Failure::Unreachable) | Ok((401, _)))
            && let Some(fresh) = reload().filter(|f| *f != ep)
        {
            ep = fresh;
            answer = post(&ep, line);
        }
        match answer {
            Ok((200, body)) => match serde_json::from_slice::<Value>(&body) {
                Ok(Value::Array(batch)) => batch.iter().for_each(|m| emit(out, m)),
                Ok(m) => emit(out, &m),
                Err(e) => answer_error(out, &id, &format!("horin: unreadable answer: {e}")),
            },
            Ok((202, _)) => {} // a notification
            Ok((status, body)) => {
                let detail = serde_json::from_slice::<Value>(&body)
                    .ok()
                    .and_then(|v| v.get("error").cloned())
                    .map(|e| e.get("message").cloned().unwrap_or(e))
                    .and_then(|e| e.as_str().map(str::to_owned))
                    .unwrap_or_else(|| String::from_utf8_lossy(&body).trim().to_owned());
                answer_error(out, &id, &format!("horin: HTTP {status}: {detail}"));
            }
            Err(Failure::Unreachable) => answer_error(out, &id, NOT_RUNNING),
            Err(Failure::Other(e)) => answer_error(out, &id, &format!("horin: {e}")),
        }
    }
    0
}

fn addr(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

fn emit(out: &mut impl Write, msg: &Value) {
    let _ = writeln!(out, "{msg}");
    let _ = out.flush();
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Requests get an error answer; notifications (no id) get nothing.
fn answer_error(out: &mut impl Write, id: &Value, message: &str) {
    if !id.is_null() {
        emit(out, &rpc_error(id, -32603, message));
    }
}

/// One HTTP/1.1 POST on its own connection: the status and the body.
fn post(ep: &Endpoint, body: &str) -> Result<(u16, Vec<u8>), Failure> {
    let mut s = TcpStream::connect_timeout(&addr(ep.port), CONNECT_TIMEOUT)
        .map_err(|_| Failure::Unreachable)?;
    let other = |e: io::Error| Failure::Other(e.to_string());
    s.set_read_timeout(Some(READ_TIMEOUT)).map_err(other)?;
    s.set_write_timeout(Some(CONNECT_TIMEOUT)).map_err(other)?;
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\n\
         Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        ep.port,
        ep.token,
        body.len()
    );
    s.write_all(head.as_bytes()).map_err(other)?;
    s.write_all(body.as_bytes()).map_err(other)?;
    let mut buf = Vec::new();
    match s.read_to_end(&mut buf) {
        Ok(_) => {}
        // The app quit while answering.
        Err(e) if e.kind() == io::ErrorKind::ConnectionReset && buf.is_empty() => {
            return Err(Failure::Unreachable);
        }
        Err(e) => return Err(other(e)),
    }
    parse_response(&buf).ok_or_else(|| Failure::Other("malformed HTTP answer".into()))
}

/// Status and body of a complete HTTP/1.1 response (the server always sends Content-Length).
fn parse_response(buf: &[u8]) -> Option<(u16, Vec<u8>)> {
    let split = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&buf[..split]).ok()?;
    let mut lines = head.split("\r\n");
    let status = lines.next()?.split(' ').nth(1)?.parse().ok()?;
    let mut body = buf[split + 4..].to_vec();
    let length = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok());
    if let Some(n) = length {
        body.truncate(n);
    }
    Some((status, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[test]
    fn parses_responses() {
        let r =
            b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\n\r\n{}xx";
        assert_eq!(parse_response(r), Some((200, b"{}".to_vec())));
        let r = b"HTTP/1.1 202 Accepted\r\ncontent-length: 0\r\n\r\n";
        assert_eq!(parse_response(r), Some((202, vec![])));
        assert_eq!(parse_response(b"garbage"), None);
    }

    /// A one-shot fake server per connection: records each request, answers with `reply`.
    fn fake_server(
        reply: impl Fn(&str) -> String + Send + 'static,
    ) -> (u16, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let mut buf = [0u8; 8192];
                let mut req = Vec::new();
                // Headers, then Content-Length bytes of body.
                loop {
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break; // the startup probe connects and closes
                    }
                    req.extend_from_slice(&buf[..n]);
                    if let Some(at) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&req[..at]).to_lowercase();
                        let len: usize = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse().ok())
                            .unwrap_or(0);
                        if req.len() >= at + 4 + len {
                            break;
                        }
                    }
                }
                if req.is_empty() {
                    continue;
                }
                let text = String::from_utf8_lossy(&req).into_owned();
                let body = reply(&text);
                log.lock().unwrap().push(text);
                let _ = write!(s, "HTTP/1.1 {body}");
            }
        });
        (port, seen)
    }

    fn http(status: &str, body: &str) -> String {
        format!("{status}\r\ncontent-length: {}\r\n\r\n{body}", body.len())
    }

    #[test]
    fn forwards_requests_and_answers() {
        let (port, seen) = fake_server(|req| {
            if req.contains("\"method\":\"notifications/initialized\"") {
                http("202 Accepted", "")
            } else {
                http("200 OK", r#"{"jsonrpc":"2.0","id":1,"result":{}}"#)
            }
        });
        let ep = Endpoint {
            port,
            token: "T0K".into(),
            pid: 1,
        };
        let input = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\nnot json\n";
        let mut out = Vec::new();
        assert_eq!(run_with(ep, || None, input.as_bytes(), &mut out), 0);
        let out = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2, "{out}");
        assert_eq!(lines[0], r#"{"id":1,"jsonrpc":"2.0","result":{}}"#);
        assert!(lines[1].contains("-32700"));
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen[0].contains("Authorization: Bearer T0K"));
        assert!(seen[0].contains(&format!("Host: 127.0.0.1:{port}")));
    }

    #[test]
    fn picks_up_a_new_token() {
        let (port, seen) = fake_server(|req| {
            if req.contains("Bearer NEW") {
                http("200 OK", r#"{"jsonrpc":"2.0","id":7,"result":{"ok":true}}"#)
            } else {
                http("401 Unauthorized", r#"{"error":"wrong token"}"#)
            }
        });
        let old = Endpoint {
            port,
            token: "OLD".into(),
            pid: 1,
        };
        let new = Endpoint {
            port,
            token: "NEW".into(),
            pid: 1,
        };
        let mut out = Vec::new();
        let input = "{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n";
        run_with(
            old.clone(),
            || Some(new.clone()),
            input.as_bytes(),
            &mut out,
        );
        assert!(String::from_utf8(out).unwrap().contains("\"ok\":true"));
        assert_eq!(seen.lock().unwrap().len(), 2);

        // Without a new token the error reaches the client.
        let mut out = Vec::new();
        run_with(
            old.clone(),
            || Some(old.clone()),
            input.as_bytes(),
            &mut out,
        );
        let out = String::from_utf8(out).unwrap();
        assert!(
            out.contains("HTTP 401: wrong token") && out.contains("\"id\":7"),
            "{out}"
        );
    }

    #[test]
    fn says_when_horin_is_not_running() {
        let port = {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        }; // closed again: nothing listens
        let ep = Endpoint {
            port,
            token: "T".into(),
            pid: 1,
        };
        let mut out = Vec::new();
        assert_eq!(run_with(ep, || None, "".as_bytes(), &mut out), 1);
    }
}
