use anyhow::{bail, Result};
use std::path::PathBuf;
use std::process::Command;

/// Cross-platform user home directory lookup.
pub fn home_dir() -> Result<PathBuf> {
    if let Ok(h) = std::env::var("HOME") {
        if !h.is_empty() {
            return Ok(PathBuf::from(h));
        }
    }
    if let Ok(u) = std::env::var("USERPROFILE") {
        if !u.is_empty() {
            return Ok(PathBuf::from(u));
        }
    }
    if let (Ok(d), Ok(p)) = (std::env::var("HOMEDRIVE"), std::env::var("HOMEPATH")) {
        let combined = format!("{d}{p}");
        if !combined.is_empty() {
            return Ok(PathBuf::from(combined));
        }
    }
    bail!("Could not determine user home directory (HOME / USERPROFILE not set)")
}

/// Encode a filesystem cwd into Claude Code's `~/.claude/projects/<encoded>` directory name.
pub fn encode_cc_project_dir(cwd: &str) -> String {
    cwd.replace(':', "-").replace('\\', "-").replace('/', "-")
}

/// Convert a local path to a `file://` URI.
pub fn path_to_file_uri(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    if normalized.starts_with('/') {
        format!("file://{normalized}")
    } else {
        format!("file:///{normalized}")
    }
}

/// Convert a `file://` URI back to a local path string.
pub fn file_uri_to_path(uri: &str) -> String {
    if let Some(rest) = uri.strip_prefix("file:///") {
        // On Windows URIs look like file:///C:/Users/...
        let bytes = rest.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return rest.replace('/', "\\");
        }
        return format!("/{rest}");
    }
    uri.strip_prefix("file://").unwrap_or(uri).to_string()
}

pub fn is_antigravity_running() -> bool {
    #[cfg(target_os = "macos")]
    {
        return Command::new("pgrep")
            .args(["-f", "/Applications/Antigravity.app/"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
    }
    #[cfg(windows)]
    {
        return Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq Antigravity.exe", "/NH"])
            .output()
            .map(|o| {
                let s = String::from_utf8_lossy(&o.stdout);
                s.to_ascii_lowercase().contains("antigravity.exe")
            })
            .unwrap_or(false);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        return Command::new("pgrep")
            .args(["-fi", "antigravity"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
    }
}

pub fn quit_antigravity_gracefully() -> Result<()> {
    if !is_antigravity_running() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("osascript")
            .args(["-e", "tell application \"Antigravity\" to quit"])
            .output();
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/IM", "Antigravity.exe"])
            .output();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("pkill")
            .args(["-TERM", "-fi", "antigravity"])
            .output();
    }
    // Wait up to 8 seconds for graceful exit and WAL checkpoint flush
    for _ in 0..32 {
        if !is_antigravity_running() {
            std::thread::sleep(std::time::Duration::from_millis(350));
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    bail!("Antigravity did not exit within 8 seconds. Please close it manually and retry.")
}

pub fn relaunch_antigravity() {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").args(["-a", "Antigravity"]).spawn();
    }
    #[cfg(windows)]
    {
        let _ = Command::new("cmd")
            .args(["/C", "start", "", "Antigravity"])
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("antigravity").spawn();
    }
}
