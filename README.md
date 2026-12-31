<div align="center">

<img src="assets/logo.png" width="88" height="88" alt="ytdlp-rs logo">

# ytdlp-rs

A lightweight, fast, and secure desktop GUI for [yt-dlp](https://github.com/yt-dlp/yt-dlp), written 100% in **Rust**.

Download videos and audio from YouTube, TikTok, X (Twitter), Instagram, and [1,000+ websites](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md) with ease.

[![License](https://img.shields.io/github/license/ngtrmquang/ytdlp-rs?color=f0f0f0&labelColor=555555)](https://github.com/ngtrmquang/ytdlp-rs/blob/main/LICENSE) [![Release](https://img.shields.io/github/v/release/ngtrmquang/ytdlp-rs?color=f0f0f0&labelColor=555555)](https://github.com/ngtrmquang/ytdlp-rs/releases)

</div>

---

## Why ytdlp-rs?

yt-dlp is powerful, but its command-line interface can be intimidating. **ytdlp-rs** wraps it in a clean, native desktop app — no terminal required.

- **Single lightweight executable** — built with pure Rust (`egui` / `eframe`), ~6.6 MB binary on Windows, no Electron, no Node.js, no WebView bloat
- **Zero config to start** — paste a link, inspect formats, pick a quality, click Download
- **Platform support** — Windows (x64) supported now; macOS and Linux support coming soon
- **Privacy-first** — 100% local execution with no telemetry, and passwords never touch plain-text config files

## Features

### Core

- Paste a media URL and preview title, thumbnail, uploader, platform, duration, view count, and full format table
- **Video + Audio** downloads (`MP4`, `MKV`, `WebM`, or `Auto`) with resolution presets (`Best`, `4K`, `1440p`, `1080p`, `720p`, `480p`, `360p`) or exact **Format ID** selection
- **Audio Only** extraction (`MP3`, `M4A`, `Opus`, `FLAC`, `WAV`)
- **Batch URLs & File Import** — switch to **Batch URLs** mode to paste multiple links or import `.txt` / `.csv` / `.html` URL lists with automatic deduplication, `[current/total]` batch progress, **Skip Locked / Failed Items** (`--ignore-errors`), **Skip Downloaded (Archive)** (`--download-archive`), and configurable **Item Delay** (`--sleep-interval`) to avoid HTTP 429 rate limits
- **Time-Range / Clip Download** — download a specific section by start/end time (`seconds`, `MM:SS`, or `HH:MM:SS`) with optional **Exact cut** (`--force-keyframes-at-cuts`) and collision-free clip filenames
- Real-time download progress bar showing percentage, downloaded/total size, speed, ETA, and **Cancel** control
- Optional thumbnail embedding, metadata embedding, subtitle download, and playlist mode toggle
- Native OS folder picker with persistent settings and 1-click **Open** folder button
- **1-click `yt-dlp` & `FFmpeg` Install / Update** directly from official GitHub Releases, plus automatic tool detection

### Authentication & Cookies

- **Auto `cookies/` folder** — place `youtube.txt`, `x.txt`, `tiktok.txt`, or `instagram.txt` inside `cookies/` and `ytdlp-rs` automatically selects the right file based on the URL, with live readiness badges
- **Cookies from Browser** — read cookies directly from `Chrome`, `Edge`, `Firefox`, `Brave`, `Opera`, or `Vivaldi`
- **Custom `cookies.txt`** — pick any Netscape-format cookie file via OS file dialog
- **Username & Password** — optional **OS Keyring** storage (Windows Credential Manager)

### Interface & Security

- **Dark / Light** theme toggle saved automatically
- Collapsible **Log Console** with automatic redaction of passwords and sensitive auth flags
- Safe subprocess execution via structured OS process argument arrays (no shell injection)

## Screenshots

| Home (Dark) | Home (Light) |
|:-:|:-:|
| ![Home (Dark)](assets/screenshot_home.png) | ![Home (Light)](assets/screenshot_home_light.png) |

| Media Preview | Download Options |
|:-:|:-:|
| ![Media Preview](assets/screenshot_media_preview.png) | ![Download Options](assets/screenshot_download_option.png) |

| Account & Cookies | Downloading |
|:-:|:-:|
| ![Account & Cookies](assets/screenshot_cookie.png) | ![Downloading](assets/screenshot_downloading.png) |

## Getting Started

### Download

Grab the latest binary for your platform from [**Releases**](https://github.com/ngtrmquang/ytdlp-rs/releases):

| Platform | File |
|----------|------|
| Windows (x64) | `ytdlp-rs-windows-x64.zip` |
| macOS | *Coming soon* |
| Linux | *Coming soon* |

### First Launch

1. Download `ytdlp-rs-windows-x64.zip`, extract it, and run `ytdlp-rs.exe`.
2. If `yt-dlp` is not detected, click **Install yt-dlp** in the top bar — it downloads automatically from official releases.
3. *(Recommended)* If `ffmpeg: Missing` appears, click **Install ffmpeg** in the top bar (or run `winget install Gyan.FFmpeg` on Windows) so `yt-dlp` can merge 1080p+ video+audio streams and convert audio to `MP3` / `M4A` / `FLAC`.
4. Choose your **download folder**, paste a URL, click **Fetch Info**, select your quality, and hit **Download**.

### Using Cookies (TikTok, X, Instagram & YouTube)

Platforms like TikTok, X (Twitter), Instagram, and age-restricted YouTube videos often require authentication due to 2FA or anti-bot checks.

1. Expand **Account & Cookies** in the app and keep **Auto (cookies/ folder)** selected (default).
2. Click **Open cookies/ folder** — you will find:
   - `cookies/youtube.txt`
   - `cookies/x.txt`
   - `cookies/tiktok.txt`
   - `cookies/instagram.txt`
   - `cookies/patreon.txt`
3. Export your cookies in **Netscape HTTP Cookie File** format using a browser extension (e.g., *Get cookies.txt LOCALLY*) and paste them into the matching `.txt` file.
4. Click **Refresh Status** — the badge turns green when ready.

> [!TIP]
> You can also switch to **Cookies from Browser** in **Account & Cookies** to pull cookies directly from Chrome, Edge, Firefox, Brave, Opera, or Vivaldi without exporting files.

> [!NOTE]
> All `cookies/*.txt` files are excluded in [`.gitignore`](.gitignore) so personal sessions are never pushed to GitHub. Never share your cookie files publicly.

## Troubleshooting

### Windows shows "Windows protected your PC" (SmartScreen)
Because `ytdlp-rs` is an unsigned open-source binary, Windows Defender SmartScreen may warn you on first launch:
1. Click **More info** → **Run anyway**.
2. Alternatively, right-click `ytdlp-rs.exe` → **Properties** → check **Unblock** at the bottom → **Apply** → **OK**.

### `ffmpeg: Missing` or video & audio are not merged
High-resolution streams (720p/1080p/4K) and audio conversions (`MP3`, `M4A`, `FLAC`) require `ffmpeg`:
- Click **Install ffmpeg** in the top bar to download and install it automatically into the app data folder.
- Or install it system-wide on Windows via `winget install Gyan.FFmpeg`.

### Download fails with `OSError: [Errno 22] Invalid argument` or garbled Unicode titles
- Fixed in **v0.1.1**: `ytdlp-rs` now forces UTF-8 I/O for `yt-dlp`, uses lossy UTF-8 pipe reading, and loads OS fallback fonts for Vietnamese and other Unicode characters. Please update to **v0.1.1** or later.

### Private, age-restricted, or bot-checked videos fail
- Expand **Account & Cookies**, export cookies into `cookies/<platform>.txt` (or choose **Cookies from Browser**), and retry.

## Tech Stack

| Layer | Technology |
|-------|-----------|
| Language | [Rust](https://www.rust-lang.org/) (Edition 2021) |
| GUI Framework | [egui / eframe](https://github.com/emilk/egui) (`glow`) |
| HTTP & TLS | [ureq](https://github.com/algesten/ureq) + [native-tls](https://github.com/sfackler/rust-native-tls) |
| Credential Storage | [keyring](https://github.com/hwchen/keyring-rs) (OS native keystore) |
| Native Dialogs & Icons | [rfd](https://github.com/PolyMeilex/rfd), [image](https://github.com/image-rs/image), [winresource](https://github.com/mxre/winresource) |
| Config & Paths | [serde](https://serde.rs/) + [serde_json](https://github.com/serde-rs/json), [directories](https://github.com/dirs-dev/directories-rs), [open](https://github.com/Byron/open-rs) |

## Development

### Prerequisites

- [Rust toolchain](https://rustup.rs/) (stable)
- Windows 10/11 (x64) *(macOS & Linux builds coming soon)*

### Setup

```bash
# Clone the repository
git clone https://github.com/ngtrmquang/ytdlp-rs.git
cd ytdlp-rs

# Run unit tests
cargo test

# Run linter
cargo clippy --all-targets

# Run in development mode
cargo run

# Build optimized release binary
cargo build --release
```

The compiled executable will be located at `target/release/ytdlp-rs.exe`.

## Security & Privacy

- **100% local execution** — no analytics, no telemetry, no third-party relay servers.
- **No shell injection** — arguments are passed directly to `yt-dlp` via structured OS process arguments.
- **Credential protection** — sensitive flags are redacted in the in-app log viewer and passwords are never saved to plain-text config files.

## Contributing

Contributions are welcome! Feel free to open an [issue](https://github.com/ngtrmquang/ytdlp-rs/issues) or submit a pull request.

## License

[MIT](LICENSE) &copy; [ngtrmquang](https://github.com/ngtrmquang)
