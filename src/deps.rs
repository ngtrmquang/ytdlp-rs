use crate::config::AppConfig;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Default)]
pub struct ToolStatus {
    pub ytdlp_path: Option<PathBuf>,
    pub ytdlp_version: Option<String>,
    pub ffmpeg_available: bool,
    pub ffmpeg_version: Option<String>,
}

fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn ytdlp_binary_name() -> &'static str {
    if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    }
}

pub fn managed_ytdlp_path() -> Option<PathBuf> {
    AppConfig::data_bin_dir().map(|dir| dir.join(ytdlp_binary_name()))
}

fn check_version(program: &Path, flag: &str) -> Option<String> {
    let output = hidden_command(program).arg(flag).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().next().map(|l| l.trim().to_string())
}

pub fn detect_tools() -> ToolStatus {
    let mut status = ToolStatus::default();

    // 1. Check managed local bin first, then exe sibling, then PATH
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = managed_ytdlp_path() {
        candidates.push(p);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(ytdlp_binary_name()));
        }
    }
    candidates.push(PathBuf::from(ytdlp_binary_name()));

    for candidate in candidates {
        if let Some(ver) = check_version(&candidate, "--version") {
            status.ytdlp_path = Some(candidate);
            status.ytdlp_version = Some(ver);
            break;
        }
    }

    // 2. Check ffmpeg
    let ffmpeg_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let mut ff_candidates = Vec::new();
    if let Some(dir) = AppConfig::data_bin_dir() {
        ff_candidates.push(dir.join(ffmpeg_name));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            ff_candidates.push(dir.join(ffmpeg_name));
        }
    }
    ff_candidates.push(PathBuf::from(ffmpeg_name));

    for candidate in ff_candidates {
        if let Some(ver) = check_version(&candidate, "-version") {
            status.ffmpeg_available = true;
            status.ffmpeg_version = Some(ver);
            break;
        }
    }

    status
}

/// Build a `ureq::Agent` configured with the OS native TLS backend
/// (SChannel on Windows, Security.framework on macOS, OpenSSL on Linux).
pub fn http_agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new()
        .map_err(|e| format!("Failed to initialize TLS backend: {e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(Duration::from_secs(15))
        .build())
}

/// Download the latest official `yt-dlp` release binary from GitHub into the app data `bin/` folder.
pub fn download_latest_ytdlp() -> Result<PathBuf, String> {
    let dest = managed_ytdlp_path()
        .ok_or_else(|| "Could not locate local application data directory".to_string())?;

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create bin directory: {e}"))?;
    }

    let asset_url = if cfg!(target_os = "windows") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
    } else {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
    };

    let agent = http_agent()?;
    let response = agent
        .get(asset_url)
        .set("User-Agent", "ytdlp-rs/0.1.0")
        .call()
        .map_err(|e| format!("Failed to download yt-dlp: {e}"))?;

    let tmp_path = dest.with_extension("download.tmp");
    let mut reader = response.into_reader();
    let mut file =
        fs::File::create(&tmp_path).map_err(|e| format!("Failed to create temp file: {e}"))?;

    std::io::copy(&mut reader, &mut file)
        .map_err(|e| format!("Failed while writing yt-dlp binary: {e}"))?;
    file.flush().map_err(|e| e.to_string())?;
    drop(file);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&tmp_path, perms).map_err(|e| e.to_string())?;
    }

    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&tmp_path, &dest).map_err(|e| format!("Failed to finalize yt-dlp binary: {e}"))?;

    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initializes_native_tls_http_agent() {
        assert!(http_agent().is_ok());
    }
}
