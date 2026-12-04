//! The MCP bearer token (SPEC.md §11.2): 32 random bytes as hex, kept in the macOS Keychain,
//! plus `~/.horin/mcp.json` (0600) that tells the `horin mcp` stdio bridge where the running
//! server is, so stdio clients never keep the token in their own config files.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

const SERVICE: &str = "com.github.pwittchen.horin";
const ACCOUNT: &str = "mcp-token";
/// errSecItemNotFound
const NOT_FOUND: i32 = -25300;

/// A fresh token: 32 random bytes, hex encoded.
pub fn generate() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    security_framework::random::SecRandom::default()
        .copy_bytes(&mut bytes)
        .map_err(|e| format!("Couldn't make a token: {e}"))?;
    Ok(hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn well_formed(t: &str) -> bool {
    t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Constant-time comparison (no early exit on the first differing byte).
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Where the token lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Store {
    Keychain,
    /// The Keychain could not be used: the token only lives in memory (and `mcp.json`).
    Memory(String),
}

impl Store {
    /// What to tell the user, if anything.
    pub fn note(&self) -> Option<String> {
        match self {
            Store::Keychain => None,
            Store::Memory(m) => Some(m.clone()),
        }
    }
}

fn keychain_disabled() -> bool {
    cfg!(test) || std::env::var_os("HORIN_MCP_NO_KEYCHAIN").is_some()
}

fn keychain_get() -> Result<Option<String>, String> {
    match security_framework::passwords::get_generic_password(SERVICE, ACCOUNT) {
        Ok(bytes) => Ok(String::from_utf8(bytes).ok().filter(|t| well_formed(t))),
        Err(e) if e.code() == NOT_FOUND => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn keychain_set(token: &str) -> Result<(), String> {
    security_framework::passwords::set_generic_password(SERVICE, ACCOUNT, token.as_bytes())
        .map_err(|e| e.to_string())
}

fn memory(reason: &str) -> Store {
    Store::Memory(format!(
        "Keychain unavailable ({reason}): using a temporary token until horin quits"
    ))
}

/// The stored token, made when there is none and `create` is set. Blocking (Keychain).
pub fn load(create: bool) -> Result<(Option<String>, Store), String> {
    if keychain_disabled() {
        return Ok((create.then(generate).transpose()?, memory("disabled")));
    }
    Ok(match keychain_get() {
        Ok(Some(t)) => (Some(t), Store::Keychain),
        Ok(None) if !create => (None, Store::Keychain),
        Ok(None) => {
            let t = generate()?;
            match keychain_set(&t) {
                Ok(()) => (Some(t), Store::Keychain),
                Err(e) => (Some(t), memory(&e)),
            }
        }
        Err(e) => (create.then(generate).transpose()?, memory(&e)),
    })
}

/// Replaces the token; clients set up with the old one stop working at once. Blocking.
pub fn regenerate() -> Result<(String, Store), String> {
    let t = generate()?;
    if keychain_disabled() {
        return Ok((t, memory("disabled")));
    }
    Ok(match keychain_set(&t) {
        Ok(()) => (t, Store::Keychain),
        Err(e) => (t, memory(&e)),
    })
}

// ------------------------------------------------------------------ endpoint file

/// `~/.horin/mcp.json`: what the stdio bridge needs to reach the running app.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Endpoint {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

pub fn endpoint_path() -> PathBuf {
    crate::config::horin_dir().join("mcp.json")
}

/// Writes `mcp.json` readable by the user only (a 0600 temp file, then renamed over).
pub fn write_endpoint(ep: &Endpoint) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let path = endpoint_path();
    let dir = path.parent().map(PathBuf::from).unwrap_or_default();
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!(".mcp.json.{}.tmp", std::process::id()));
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(serde_json::to_string(ep).unwrap_or_default().as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, &path)
}

pub fn read_endpoint() -> Option<Endpoint> {
    serde_json::from_slice(&std::fs::read(endpoint_path()).ok()?).ok()
}

/// Removes `mcp.json` if this process wrote it.
pub fn remove_endpoint() {
    if read_endpoint().is_some_and(|e| e.pid == std::process::id()) {
        let _ = std::fs::remove_file(endpoint_path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_hex() {
        let (a, b) = (generate().unwrap(), generate().unwrap());
        assert!(well_formed(&a));
        assert_ne!(a, b);
        assert_eq!(hex(&[0, 255, 16]), "00ff10");
    }

    #[test]
    fn constant_time_eq() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"abcd"));
    }

    #[test]
    fn keychain_is_not_touched_in_tests() {
        let (t, store) = load(true).unwrap();
        assert!(t.is_some());
        assert!(matches!(store, Store::Memory(_)));
        assert_eq!(load(false).unwrap().0, None);
    }
}
