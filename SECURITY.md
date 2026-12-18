# Security Policy

## Local-Only Data Handling

`ytdlp-rs` is designed to operate strictly on your local machine:

- **No telemetry or external servers:** The application never sends your URLs, cookies, or credentials to any third-party backend. Network requests are limited to:
  1. Running your local `yt-dlp` binary directly against the URL you provide.
  2. Fetching preview thumbnails from the media URL returned by `yt-dlp`.
  3. Downloading/updating the official `yt-dlp` release binary from GitHub (`https://github.com/yt-dlp/yt-dlp/releases`) when you explicitly click the install/update button.
- **Credential storage:**
  - Account passwords are **never written to plain-text config files**.
  - By default, passwords live only in process memory for the current session.
  - If you opt into *"Remember in OS Keyring"*, the password is stored securely in your operating system's credential manager (Windows Credential Manager, macOS Keychain, or Linux Secret Service).
- **Cookie files (`cookies/*.txt`):**
  - All `*.txt` cookie files inside the `cookies/` directory are explicitly excluded via `.gitignore` so they are never accidentally pushed to GitHub.
  - Treat your exported `cookies/*.txt` files like passwords — never share or commit them.
- **Command safety & log redaction:**
  - All arguments are passed to `yt-dlp` via structured argument arrays (`std::process::Command::arg`), preventing shell injection.
  - Passwords and sensitive authentication flags are automatically redacted before being displayed in the in-app log viewer.

## Reporting a Vulnerability

If you discover a security vulnerability in `ytdlp-rs`, please **do not** open a public issue with exploit details. Instead, report it privately via GitHub Security Advisories (under the repository's **Security** tab) or contact the repository maintainer directly.
