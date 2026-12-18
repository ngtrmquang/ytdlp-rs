use crate::models::{AuthMethod, BrowserChoice, Platform};
use std::fs;
use std::path::{Path, PathBuf};

const KEYRING_SERVICE: &str = "ytdlp-rs";

#[derive(Debug, Clone)]
pub struct AuthConfig {
    pub method: AuthMethod,
    pub browser: BrowserChoice,
    pub custom_cookies_path: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone)]
pub struct CookieSlotStatus {
    pub platform: &'static str,
    pub filename: &'static str,
    pub path: PathBuf,
    pub has_cookies: bool,
}

/// Locate the `cookies/` directory:
/// 1. `./cookies` in current working directory (project root when developing or running alongside cookies/)
/// 2. `<exe_dir>/cookies` next to the compiled executable
/// 3. Fallback to `./cookies` (created on demand)
pub fn cookies_dir() -> PathBuf {
    if let Ok(cwd) = std::env::current_dir() {
        let candidate = cwd.join("cookies");
        if candidate.is_dir() {
            return candidate;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let candidate = exe_dir.join("cookies");
            if candidate.is_dir() {
                return candidate;
            }
            // If running from target/release or target/debug, check two levels up (project root)
            if let Some(target_dir) = exe_dir.parent() {
                if let Some(project_root) = target_dir.parent() {
                    let candidate = project_root.join("cookies");
                    if candidate.is_dir() {
                        return candidate;
                    }
                }
            }
            return exe_dir.join("cookies");
        }
    }
    PathBuf::from("cookies")
}

/// Ensure the `cookies/` directory and the four platform cookie files exist locally.
pub fn ensure_cookies_folder() -> PathBuf {
    let dir = cookies_dir();
    let _ = fs::create_dir_all(&dir);
    for (file, label) in [
        ("youtube.txt", "YouTube"),
        ("x.txt", "X (Twitter)"),
        ("tiktok.txt", "TikTok"),
        ("instagram.txt", "Instagram"),
    ] {
        let p = dir.join(file);
        if !p.exists() {
            let placeholder = format!(
                "# Netscape HTTP Cookie File\n# Paste your exported {label} cookies below this line.\n# This file is ignored by git and will NOT be uploaded to GitHub.\n"
            );
            let _ = fs::write(&p, placeholder);
        }
    }
    dir
}

/// Returns true if a Netscape cookies file exists and contains at least one non-comment cookie entry.
pub fn file_has_cookies(path: &Path) -> bool {
    let Ok(content) = fs::read_to_string(path) else {
        return false;
    };
    content.lines().any(|line| {
        let trimmed = line.trim();
        !trimmed.is_empty() && !trimmed.starts_with('#')
    })
}

pub fn scan_cookie_slots() -> Vec<CookieSlotStatus> {
    let dir = cookies_dir();
    let slots = [
        ("YouTube", "youtube.txt"),
        ("X (Twitter)", "x.txt"),
        ("TikTok", "tiktok.txt"),
        ("Instagram", "instagram.txt"),
    ];
    slots
        .into_iter()
        .map(|(platform, filename)| {
            let path = dir.join(filename);
            let has_cookies = file_has_cookies(&path);
            CookieSlotStatus {
                platform,
                filename,
                path,
                has_cookies,
            }
        })
        .collect()
}

/// Resolve the matching `cookies/<platform>.txt` file for a URL if it contains real cookies.
pub fn resolve_project_cookie_for_url(url: &str) -> Option<PathBuf> {
    let platform = Platform::detect_from_url(url);
    let filename = platform.cookie_filename()?;
    let path = cookies_dir().join(filename);
    if file_has_cookies(&path) {
        Some(path)
    } else {
        None
    }
}

/// Build CLI authentication arguments for `yt-dlp` plus a human-readable summary for the log.
pub fn build_auth_args(auth: &AuthConfig, url: &str) -> (Vec<String>, Option<String>) {
    match auth.method {
        AuthMethod::None => (Vec::new(), None),
        AuthMethod::ProjectCookiesFolder => {
            if let Some(cookie_path) = resolve_project_cookie_for_url(url) {
                let name = cookie_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("cookies.txt");
                (
                    vec![
                        "--cookies".to_string(),
                        cookie_path.to_string_lossy().to_string(),
                    ],
                    Some(format!("Using cookies/{name}")),
                )
            } else {
                (Vec::new(), None)
            }
        }
        AuthMethod::BrowserCookies => {
            let b = auth.browser.ytdlp_arg().to_string();
            (
                vec!["--cookies-from-browser".to_string(), b.clone()],
                Some(format!("Using browser cookies ({b})")),
            )
        }
        AuthMethod::CustomCookiesFile => {
            let trimmed = auth.custom_cookies_path.trim();
            if !trimmed.is_empty() && Path::new(trimmed).is_file() {
                (
                    vec!["--cookies".to_string(), trimmed.to_string()],
                    Some("Using custom cookies file".to_string()),
                )
            } else {
                (Vec::new(), None)
            }
        }
        AuthMethod::UsernamePassword => {
            let mut args = Vec::new();
            let user = auth.username.trim();
            if !user.is_empty() {
                args.push("-u".to_string());
                args.push(user.to_string());
            }
            if !auth.password.is_empty() {
                args.push("-p".to_string());
                args.push(auth.password.clone());
            }
            let note = if !args.is_empty() {
                Some(format!("Using account login ({user})"))
            } else {
                None
            };
            (args, note)
        }
    }
}

/// Produce a redacted copy of CLI arguments safe to display in logs.
pub fn redact_args_for_log(args: &[String]) -> String {
    let mut out = Vec::with_capacity(args.len());
    let mut redact_next = false;
    for arg in args {
        if redact_next {
            out.push("********".to_string());
            redact_next = false;
            continue;
        }
        if arg == "-p" || arg == "--password" {
            out.push(arg.clone());
            redact_next = true;
        } else if arg.starts_with("--password=") {
            out.push("--password=********".to_string());
        } else {
            out.push(arg.clone());
        }
    }
    out.join(" ")
}

/// Save account password securely into OS Credential Manager / Keychain.
pub fn keyring_save_password(username: &str, password: &str) -> Result<(), String> {
    if username.trim().is_empty() {
        return Err("Username is empty".to_string());
    }
    let entry = keyring::Entry::new(KEYRING_SERVICE, username.trim()).map_err(|e| e.to_string())?;
    entry.set_password(password).map_err(|e| e.to_string())
}

/// Load account password from OS Credential Manager / Keychain.
pub fn keyring_load_password(username: &str) -> Option<String> {
    if username.trim().is_empty() {
        return None;
    }
    let entry = keyring::Entry::new(KEYRING_SERVICE, username.trim()).ok()?;
    entry.get_password().ok()
}

/// Delete stored password from OS Credential Manager / Keychain.
pub fn keyring_delete_password(username: &str) -> Result<(), String> {
    if username.trim().is_empty() {
        return Ok(());
    }
    let entry = keyring::Entry::new(KEYRING_SERVICE, username.trim()).map_err(|e| e.to_string())?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_password_flag() {
        let args = vec![
            "-u".to_string(),
            "alice".to_string(),
            "-p".to_string(),
            "super-secret".to_string(),
            "https://example.com".to_string(),
        ];
        let logged = redact_args_for_log(&args);
        assert!(!logged.contains("super-secret"));
        assert!(logged.contains("-p ********"));
    }
}
