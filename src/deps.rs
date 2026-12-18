use crate::config::AppConfig;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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
    cmd.stdin(Stdio::null())
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8:replace");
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

pub fn ffmpeg_binary_name() -> &'static str {
    if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

pub fn ffprobe_binary_name() -> &'static str {
    if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    }
}

pub fn managed_ytdlp_path() -> Option<PathBuf> {
    AppConfig::data_bin_dir().map(|dir| dir.join(ytdlp_binary_name()))
}

pub fn managed_ffmpeg_path() -> Option<PathBuf> {
    AppConfig::data_bin_dir().map(|dir| dir.join(ffmpeg_binary_name()))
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
        .set("User-Agent", concat!("ytdlp-rs/", env!("CARGO_PKG_VERSION")))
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

fn find_file_recursive(dir: &Path, target_name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file_recursive(&path, target_name) {
                return Some(found);
            }
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(target_name))
        {
            return Some(path);
        }
    }
    None
}

fn install_binary_from_extracted(src: &Path, dest: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(src, perms).map_err(|e| e.to_string())?;
    }
    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    if fs::rename(src, dest).is_err() {
        fs::copy(src, dest).map_err(|e| format!("Failed to install {}: {e}", dest.display()))?;
    }
    Ok(())
}

/// Download and extract the latest `ffmpeg` (and `ffprobe` if bundled) into the app data `bin/` folder.
pub fn download_latest_ffmpeg() -> Result<PathBuf, String> {
    let dest = managed_ffmpeg_path()
        .ok_or_else(|| "Could not locate local application data directory".to_string())?;
    let bin_dir = dest
        .parent()
        .ok_or_else(|| "Invalid ffmpeg destination path".to_string())?;
    fs::create_dir_all(bin_dir).map_err(|e| format!("Failed to create bin directory: {e}"))?;

    let (asset_url, archive_name) = if cfg!(target_os = "windows") {
        (
            "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-gpl.zip",
            "ffmpeg.download.zip",
        )
    } else if cfg!(target_os = "macos") {
        (
            "https://evermeet.cx/ffmpeg/getrelease/zip",
            "ffmpeg.download.zip",
        )
    } else {
        (
            "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-linux64-gpl.tar.xz",
            "ffmpeg.download.tar.xz",
        )
    };

    let archive_path = bin_dir.join(archive_name);
    let extract_dir = bin_dir.join("ffmpeg.extract.tmp");
    let _ = fs::remove_file(&archive_path);
    let _ = fs::remove_dir_all(&extract_dir);

    let agent = http_agent()?;
    let response = agent
        .get(asset_url)
        .set("User-Agent", concat!("ytdlp-rs/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("Failed to download ffmpeg: {e}"))?;

    let mut reader = response.into_reader();
    let mut file =
        fs::File::create(&archive_path).map_err(|e| format!("Failed to create temp archive: {e}"))?;
    std::io::copy(&mut reader, &mut file)
        .map_err(|e| format!("Failed while downloading ffmpeg archive: {e}"))?;
    file.flush().map_err(|e| e.to_string())?;
    drop(file);

    fs::create_dir_all(&extract_dir)
        .map_err(|e| format!("Failed to create extraction directory: {e}"))?;

    let tar_output = hidden_command("tar")
        .arg("-xf")
        .arg(&archive_path)
        .arg("-C")
        .arg(&extract_dir)
        .output()
        .map_err(|e| format!("Failed to run tar to extract ffmpeg: {e}"))?;

    if !tar_output.status.success() {
        let stderr = String::from_utf8_lossy(&tar_output.stderr).trim().to_string();
        let _ = fs::remove_file(&archive_path);
        let _ = fs::remove_dir_all(&extract_dir);
        return Err(if stderr.is_empty() {
            format!("Failed to extract ffmpeg archive (exit {:?})", tar_output.status.code())
        } else {
            format!("Failed to extract ffmpeg archive: {stderr}")
        });
    }

    let extracted_ffmpeg = find_file_recursive(&extract_dir, ffmpeg_binary_name())
        .ok_or_else(|| "ffmpeg binary was not found inside downloaded archive".to_string())?;
    install_binary_from_extracted(&extracted_ffmpeg, &dest)?;

    if let Some(extracted_ffprobe) = find_file_recursive(&extract_dir, ffprobe_binary_name()) {
        let ffprobe_dest = bin_dir.join(ffprobe_binary_name());
        let _ = install_binary_from_extracted(&extracted_ffprobe, &ffprobe_dest);
    }

    let _ = fs::remove_file(&archive_path);
    let _ = fs::remove_dir_all(&extract_dir);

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
