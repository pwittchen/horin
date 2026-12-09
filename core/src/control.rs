//! The app's control socket (SPEC.md §11.4): the `horin` command asks the running app to run a
//! tool for it, because only the app has access to the user's calendars (macOS grants Calendar
//! access per app). A Unix socket in `~/.horin/` (owner-only), one JSON request per connection
//! (`{"tool": …, "args": {…}}`), answered with one JSON line (`{"ok": …}` or `{"error": …}`).
//! Tools are the MCP tools (`mcp::tools`), run as the user. Also `Install Command Line Tool…`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter};

use crate::config;

/// Set by `horin <command>` when it has to start the app: no window then, just the menu bar
/// item and the socket.
pub const BACKGROUND_ENV: &str = "HORIN_BACKGROUND";

/// Tools are answered within this; `EventKit` can be slow on a cold start.
const READ_TIMEOUT: Duration = Duration::from_secs(120);
/// How long to wait for an app the command started.
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub tool: String,
    #[serde(default)]
    pub args: Value,
}

/// Whether this process listens on the socket (and so removes it when it quits).
static SERVING: AtomicBool = AtomicBool::new(false);

pub fn socket_path() -> PathBuf {
    config::horin_dir().join("app.sock")
}

// ───────────────────────────── app side ─────────────────────────────

/// Listens on the control socket for the app's lifetime (a background thread).
pub fn serve(app: &AppHandle) {
    let path = socket_path();
    if UnixStream::connect(&path).is_ok() {
        // Another horin is listening; leave it be.
        return;
    }
    let _ = std::fs::create_dir_all(config::horin_dir());
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("horin: control socket {}: {e}", path.display());
            return;
        }
    };
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    SERVING.store(true, Ordering::SeqCst);
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("control".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let app = app.clone();
                std::thread::spawn(move || handle(&app, &stream));
            }
        });
}

/// Removes the socket when the app quits.
pub fn stop() {
    if SERVING.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(socket_path());
    }
}

fn handle(app: &AppHandle, stream: &UnixStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    let reply = match BufReader::new(stream).read_line(&mut line) {
        Ok(_) => match serde_json::from_str::<Request>(line.trim()) {
            Ok(req) => tauri::async_runtime::block_on(answer(app, req)),
            Err(e) => Err(format!("bad request: {e}")),
        },
        Err(e) => Err(e.to_string()),
    };
    let reply = match reply {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "error": e }),
    };
    let mut w = stream;
    let _ = writeln!(w, "{reply}");
}

async fn answer(app: &AppHandle, req: Request) -> Result<Value, String> {
    let args = if req.args.is_null() {
        json!({})
    } else {
        req.args
    };
    if req.tool != "open_in_horin" && crate::eventkit::access() != crate::model::Access::Granted {
        return Err(
            "horin has no access to your calendars yet: open horin and allow Calendar access"
                .into(),
        );
    }
    crate::mcp::tools::call_as_user(app, &req.tool, args).await
}

// ───────────────────────────── CLI side ─────────────────────────────

/// Runs `tool` in the app, starting the app (in the background) when it isn't running.
pub fn call(tool: &str, args: Value) -> Result<Value, String> {
    let line = serde_json::to_string(&Request {
        tool: tool.into(),
        args,
    })
    .map_err(|e| e.to_string())?;
    // Only a refused connection starts the app: a request that got through but failed
    // later may have run already, and is never sent twice.
    let stream = if let Ok(stream) = UnixStream::connect(socket_path()) {
        stream
    } else {
        launch()?;
        let deadline = Instant::now() + LAUNCH_TIMEOUT;
        loop {
            std::thread::sleep(Duration::from_millis(150));
            match UnixStream::connect(socket_path()) {
                Ok(stream) => break stream,
                Err(_) if Instant::now() < deadline => {}
                Err(_) => {
                    return Err("horin started but didn't answer — is it showing a dialog?".into());
                }
            }
        }
    };
    let reply = send(stream, &line).map_err(|e| format!("no answer from horin: {e}"))?;
    parse_reply(&reply)
}

fn send(mut s: UnixStream, line: &str) -> std::io::Result<String> {
    s.set_read_timeout(Some(READ_TIMEOUT))?;
    writeln!(s, "{line}")?;
    let mut reply = String::new();
    BufReader::new(&s).read_line(&mut reply)?;
    if reply.trim().is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "the connection closed",
        ));
    }
    Ok(reply)
}

fn parse_reply(reply: &str) -> Result<Value, String> {
    let mut v: Value = serde_json::from_str(reply.trim())
        .map_err(|_| format!("unexpected answer from horin: {}", reply.trim()))?;
    if let Some(e) = v.get("error") {
        return Err(e.as_str().map_or_else(|| e.to_string(), str::to_owned));
    }
    v.get_mut("ok")
        .map(Value::take)
        .ok_or_else(|| format!("unexpected answer from horin: {}", reply.trim()))
}

/// The `.app` bundle this binary belongs to, if any.
fn app_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf)
}

/// Starts horin in the background, without its window.
fn launch() -> Result<(), String> {
    let mut cmd = std::process::Command::new("/usr/bin/open");
    cmd.args(["-g", "--env", &format!("{BACKGROUND_ENV}=1")]);
    match app_bundle() {
        Some(bundle) => cmd.arg(bundle),
        None => cmd.args(["-b", "com.github.pwittchen.horin"]),
    };
    let status = cmd
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("couldn't start horin: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("couldn't start horin (is it installed in /Applications?)".into())
    }
}

// ───────────────────────────── install ─────────────────────────────

/// Where `Install Command Line Tool…` links the binary.
const LINK: &str = "/usr/local/bin/horin";

/// The `cli://changed` event: the command was installed or removed (payload: installed).
pub const CLI_CHANGED: &str = "cli://changed";

/// What the horin menu offers now: Uninstall (true) or Install (false).
static MENU_CLI_INSTALLED: AtomicBool = AtomicBool::new(false);

fn this_exe() -> Result<PathBuf, String> {
    std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .map_err(|e| format!("Couldn't find horin's binary: {e}"))
}

/// A copy run from the DMG or by App Translocation: a link to it would soon dangle.
fn transient(exe: &Path) -> bool {
    let s = exe.to_string_lossy();
    s.starts_with("/Volumes/") || s.contains("/AppTranslocation/")
}

/// Whether `link` is a symbolic link that leads to `exe`. A link to another copy of horin, or
/// one left dangling when horin moved, isn't ours.
fn links_to(link: &Path, exe: &Path) -> bool {
    std::fs::symlink_metadata(link).is_ok_and(|m| m.file_type().is_symlink())
        && link.canonicalize().is_ok_and(|t| t == exe)
}

/// Whether `/usr/local/bin/horin` runs this app: the horin menu, the palette and Settings →
/// Terminal then offer Uninstall instead of Install. A few file system calls; cheap enough to
/// ask when the window gets focus.
#[must_use]
pub fn installed() -> bool {
    this_exe().is_ok_and(|exe| links_to(Path::new(LINK), &exe))
}

/// Follows the command being installed or removed, from horin or from a terminal: relabels the
/// menu item and tells the window. Called at launch, after Install / Uninstall and when the
/// window gets focus.
pub fn refresh_cli(app: &AppHandle) {
    let now = installed();
    if MENU_CLI_INSTALLED.swap(now, Ordering::SeqCst) == now {
        return;
    }
    if let Err(e) = crate::menu::set_cli_item(app, now) {
        eprintln!("horin: menu not updated: {e}");
    }
    let _ = app.emit(CLI_CHANGED, now);
}

fn quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "'\\''"))
}

/// Runs `shell` as an administrator, after macOS asks for the password with `prompt`.
/// `Ok(false)` when the user cancels.
fn as_admin(shell: &str, prompt: &str, failed: &str) -> Result<bool, String> {
    let script = format!(
        "do shell script \"{}\" with prompt \"{prompt}\" with administrator privileges",
        shell.replace('\\', "\\\\").replace('"', "\\\"")
    );
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| format!("Couldn't ask for permission: {e}"))?;
    if out.status.success() {
        Ok(true)
    } else {
        let msg = String::from_utf8_lossy(&out.stderr);
        if msg.contains("-128") {
            Ok(false)
        } else {
            Err(format!("{failed}: {}", msg.trim()))
        }
    }
}

/// Whether the horin command is installed in `/usr/local/bin` (SPEC.md §11.4).
#[tauri::command]
pub async fn cli_status() -> bool {
    installed()
}

/// Install Command Line Tool… (horin menu, palette, Settings → Terminal): links
/// `/usr/local/bin/horin` to this binary, asking for an administrator password when the folder
/// isn't writable. Returns a message for a toast.
#[tauri::command]
pub async fn install_cli(app: AppHandle) -> Result<String, String> {
    let done = install();
    refresh_cli(&app);
    done
}

/// Uninstall Command Line Tool…: removes `/usr/local/bin/horin`, only when it's this app's link.
#[tauri::command]
pub async fn uninstall_cli(app: AppHandle) -> Result<String, String> {
    let done = uninstall();
    refresh_cli(&app);
    done
}

fn install() -> Result<String, String> {
    let exe = this_exe()?;
    if transient(&exe) {
        return Err("Move horin to the Applications folder and open it from there first".into());
    }
    let link = Path::new(LINK);
    if links_to(link, &exe) {
        return Ok("The horin command is already installed — run `horin help` in Terminal".into());
    }
    if link.exists() && !std::fs::symlink_metadata(link).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(format!("{LINK} exists and isn't a link — remove it first"));
    }
    let direct = (|| -> std::io::Result<()> {
        std::fs::create_dir_all("/usr/local/bin")?;
        let _ = std::fs::remove_file(link);
        std::os::unix::fs::symlink(&exe, link)
    })();
    if direct.is_err() {
        let shell = format!(
            "mkdir -p /usr/local/bin && ln -sfn {} {}",
            quote(&exe),
            quote(link)
        );
        let done = as_admin(
            &shell,
            "horin wants to install the horin command in /usr/local/bin.",
            "Couldn't install the horin command",
        )?;
        if !done {
            return Err("Installation cancelled".into());
        }
    }
    Ok("Installed the horin command — run `horin help` in Terminal".into())
}

fn uninstall() -> Result<String, String> {
    let exe = this_exe()?;
    let link = Path::new(LINK);
    if !links_to(link, &exe) {
        return Ok("The horin command isn't installed".into());
    }
    if std::fs::remove_file(link).is_err() {
        let done = as_admin(
            &format!("rm -f {}", quote(link)),
            "horin wants to remove the horin command from /usr/local/bin.",
            "Couldn't remove the horin command",
        )?;
        if !done {
            return Err("Uninstallation cancelled".into());
        }
    }
    Ok(
        "Removed the horin command. Install it again in Settings → Terminal or the horin menu"
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_locations() {
        assert!(transient(Path::new(
            "/Volumes/horin/horin.app/Contents/MacOS/horin"
        )));
        assert!(transient(Path::new(
            "/private/var/folders/x/AppTranslocation/1/d/horin.app/Contents/MacOS/horin"
        )));
        assert!(!transient(Path::new(
            "/Applications/horin.app/Contents/MacOS/horin"
        )));
    }

    #[test]
    fn replies() {
        assert_eq!(parse_reply(r#"{"ok":{"a":1}}"#), Ok(json!({"a": 1})));
        assert_eq!(parse_reply(r#"{"ok":null}"#), Ok(Value::Null));
        assert_eq!(parse_reply(r#"{"error":"boom"}"#), Err("boom".into()));
        assert!(parse_reply("what").is_err());
        assert!(parse_reply("{}").is_err());
    }

    #[test]
    fn request_round_trips_as_one_json_line() {
        let r = Request {
            tool: "list_events".into(),
            args: json!({"start": "2026-12-04", "end": "2026-12-05", "note": "a\nb"}),
        };
        let line = serde_json::to_string(&r).unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(serde_json::from_str::<Request>(&line).unwrap(), r);
        let bare: Request = serde_json::from_str(r#"{"tool":"next_event"}"#).unwrap();
        assert_eq!(bare.args, Value::Null);
    }
}
