use crate::auth::{build_auth_args, redact_args_for_log, AuthConfig};
use crate::models::{DownloadMode, DownloadOptions, DownloadProgress, FormatOption, MediaInfo, QualityPreset};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const PROGRESS_PREFIX: &str = "YTDLP_PROG|";

#[derive(Debug, Clone)]
pub enum WorkerEvent {
    ToolsChecked(crate::deps::ToolStatus),
    YtdlpDownloaded(Result<std::path::PathBuf, String>),
    FfmpegDownloaded(Result<std::path::PathBuf, String>),
    MetadataFetched(Result<MediaInfo, String>),
    ThumbnailLoaded(Result<(usize, usize, Vec<u8>), String>),
    DownloadLog(String),
    DownloadProgress(DownloadProgress),
    DownloadFinished(Result<String, String>),
}

fn hidden_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null())
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8:replace");
    if let Some(bin_dir) = crate::config::AppConfig::data_bin_dir() {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let existing_path = std::env::var_os("PATH").unwrap_or_default();
        let new_path = format!("{}{}{}", bin_dir.display(), sep, existing_path.to_string_lossy());
        cmd.env("PATH", new_path);
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Read lines from a pipe using lossy UTF-8 decoding so non-UTF-8 output
/// from child processes never terminates the reader and closes the pipe early.
fn read_lossy_lines<R: Read>(pipe: R, mut on_line: impl FnMut(String)) {
    let mut reader = BufReader::new(pipe);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                while matches!(buf.last(), Some(b'\n' | b'\r')) {
                    buf.pop();
                }
                let line = String::from_utf8_lossy(&buf).into_owned();
                on_line(line);
            }
            Err(_) => break,
        }
    }
}

pub fn fetch_media_info(
    ytdlp_path: &Path,
    url: &str,
    auth: &AuthConfig,
) -> Result<MediaInfo, String> {
    let (auth_args, _) = build_auth_args(auth, url);

    let mut cmd = hidden_command(ytdlp_path);
    cmd.args([
        "--dump-single-json",
        "--no-warnings",
        "--no-playlist",
        "--skip-download",
    ]);
    cmd.args(&auth_args);
    cmd.arg(url.trim());

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let msg = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("yt-dlp exited with code {:?}", output.status.code())
        };
        return Err(msg);
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let json: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Failed to parse metadata JSON from yt-dlp: {e}"))?;

    Ok(parse_media_info(&json))
}

fn parse_media_info(v: &Value) -> MediaInfo {
    let title = v
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Untitled")
        .to_string();

    let uploader = v
        .get("uploader")
        .or_else(|| v.get("channel"))
        .or_else(|| v.get("creator"))
        .and_then(Value::as_str)
        .unwrap_or("Unknown")
        .to_string();

    let extractor = v
        .get("extractor_key")
        .or_else(|| v.get("extractor"))
        .and_then(Value::as_str)
        .unwrap_or("Web")
        .to_string();

    let duration_secs = v.get("duration").and_then(Value::as_f64);
    let view_count = v.get("view_count").and_then(Value::as_u64);

    let thumbnail_url = v
        .get("thumbnail")
        .and_then(Value::as_str)
        .map(|s| s.to_string())
        .or_else(|| {
            v.get("thumbnails")
                .and_then(Value::as_array)
                .and_then(|arr| arr.last())
                .and_then(|t| t.get("url"))
                .and_then(Value::as_str)
                .map(|s| s.to_string())
        });

    let mut formats = Vec::new();
    if let Some(arr) = v.get("formats").and_then(Value::as_array) {
        for item in arr {
            let ext = item
                .get("ext")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let vcodec = item
                .get("vcodec")
                .and_then(Value::as_str)
                .unwrap_or("none")
                .to_string();
            let acodec = item
                .get("acodec")
                .and_then(Value::as_str)
                .unwrap_or("none")
                .to_string();

            // Skip storyboard / mhtml image-grid pseudo-formats
            if ext == "mhtml" || (vcodec == "none" && acodec == "none") {
                continue;
            }

            let format_id = item
                .get("format_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if format_id.is_empty() {
                continue;
            }

            let height = item.get("height").and_then(Value::as_u64).map(|h| h as u32);
            let width = item.get("width").and_then(Value::as_u64).map(|w| w as u32);
            let resolution = match (width, height) {
                (Some(w), Some(h)) if w > 0 && h > 0 => format!("{w}x{h}"),
                _ => item
                    .get("resolution")
                    .and_then(Value::as_str)
                    .unwrap_or(if vcodec == "none" { "audio only" } else { "unknown" })
                    .to_string(),
            };

            let fps = item.get("fps").and_then(Value::as_f64).map(|f| f as f32);
            let filesize = item
                .get("filesize")
                .or_else(|| item.get("filesize_approx"))
                .and_then(Value::as_u64);
            let tbr = item.get("tbr").and_then(Value::as_f64);
            let note = item
                .get("format_note")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            formats.push(FormatOption {
                format_id,
                ext,
                resolution,
                height,
                fps,
                vcodec,
                acodec,
                filesize,
                tbr,
                note,
            });
        }
    }

    // Sort highest video resolution first, then highest bitrate, with audio-only at bottom
    formats.sort_by(|a, b| {
        let a_vid = a.has_video();
        let b_vid = b.has_video();
        b_vid
            .cmp(&a_vid)
            .then_with(|| b.height.unwrap_or(0).cmp(&a.height.unwrap_or(0)))
            .then_with(|| {
                b.tbr
                    .unwrap_or(0.0)
                    .partial_cmp(&a.tbr.unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    MediaInfo {
        title,
        uploader,
        extractor,
        duration_secs,
        view_count,
        thumbnail_url,
        formats,
    }
}

pub fn fetch_thumbnail(url: &str) -> Result<(usize, usize, Vec<u8>), String> {
    let agent = crate::deps::http_agent()?;
    let response = agent
        .get(url)
        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| format!("Thumbnail HTTP error: {e}"))?;

    let mut bytes = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Thumbnail read error: {e}"))?;

    let img = image::load_from_memory(&bytes).map_err(|e| format!("Image decode error: {e}"))?;
    let resized = img.thumbnail(480, 270);
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok((w as usize, h as usize, rgba.into_raw()))
}

pub fn build_download_args(
    url: &str,
    opts: &DownloadOptions,
    auth: &AuthConfig,
) -> (Vec<String>, Option<String>) {
    let mut args = vec![
        "--newline".to_string(),
        "--progress".to_string(),
        "--progress-template".to_string(),
        format!(
            "download:{PROGRESS_PREFIX}%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress._downloaded_bytes_str)s|%(progress._total_bytes_str)s"
        ),
    ];

    if !opts.allow_playlist {
        args.push("--no-playlist".to_string());
    }

    // Output directory & filename template (capped title length for Windows path safety)
    let filename_pattern = match &opts.clip_range {
        Some(clip) => format!("%(title).155B [%(id)s] [clip {}].%(ext)s", clip.filename_tag()),
        None => "%(title).180B [%(id)s].%(ext)s".to_string(),
    };
    let out_template = opts
        .output_dir
        .join(filename_pattern)
        .to_string_lossy()
        .to_string();
    args.push("-o".to_string());
    args.push(out_template);

    if let Some(clip) = &opts.clip_range {
        args.push("--download-sections".to_string());
        args.push(clip.ytdlp_section_arg());
        if clip.force_keyframes {
            args.push("--force-keyframes-at-cuts".to_string());
        }
    }

    match opts.mode {
        DownloadMode::AudioOnly => {
            if opts.quality == QualityPreset::CustomFormatId
                && !opts.custom_format_id.trim().is_empty()
            {
                args.push("-f".to_string());
                args.push(opts.custom_format_id.trim().to_string());
            } else {
                args.push("-f".to_string());
                args.push("bestaudio/best".to_string());
            }
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push(opts.audio_format.ext().to_string());
            args.push("--audio-quality".to_string());
            args.push("0".to_string());
        }
        DownloadMode::VideoAndAudio => {
            let format_expr = if opts.quality == QualityPreset::CustomFormatId
                && !opts.custom_format_id.trim().is_empty()
            {
                opts.custom_format_id.trim().to_string()
            } else if let Some(h) = opts.quality.max_height() {
                format!("bv*[height<={h}]+ba/b[height<={h}]/bv*+ba/b")
            } else if opts.video_container.ext() == Some("mp4") {
                "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b".to_string()
            } else {
                "bv*+ba/b".to_string()
            };

            args.push("-f".to_string());
            args.push(format_expr);

            if let Some(ext) = opts.video_container.ext() {
                args.push("--merge-output-format".to_string());
                args.push(ext.to_string());
            }
        }
    }

    if opts.embed_thumbnail {
        args.push("--embed-thumbnail".to_string());
    }
    if opts.embed_metadata {
        args.push("--embed-metadata".to_string());
    }
    if opts.write_subtitles {
        args.push("--write-subs".to_string());
        args.push("--sub-langs".to_string());
        args.push("all,-live_chat".to_string());
    }

    let (auth_args, auth_note) = build_auth_args(auth, url);
    args.extend(auth_args);

    args.push(url.trim().to_string());
    (args, auth_note)
}

pub fn parse_progress_line(line: &str) -> Option<DownloadProgress> {
    let rest = line.trim().strip_prefix(PROGRESS_PREFIX)?;
    let parts: Vec<&str> = rest.split('|').collect();
    if parts.len() < 5 {
        return None;
    }

    let pct_str = parts[0].trim().trim_end_matches('%').trim();
    let percent = pct_str.parse::<f32>().unwrap_or(0.0).clamp(0.0, 100.0);
    let speed = clean_field(parts[1]);
    let eta = clean_field(parts[2]);
    let downloaded = clean_field(parts[3]);
    let total = clean_field(parts[4]);

    let status = format!(
        "Downloading {:.1}%  |  {} / {}  |  {}  |  ETA {}",
        percent, downloaded, total, speed, eta
    );

    Some(DownloadProgress { percent, status })
}

fn clean_field(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() || s == "NA" || s == "N/A" {
        "—".to_string()
    } else {
        s.to_string()
    }
}

pub fn run_download(
    ytdlp_path: &Path,
    url: &str,
    opts: &DownloadOptions,
    auth: &AuthConfig,
    cancel_flag: Arc<AtomicBool>,
    tx: Sender<WorkerEvent>,
    repaint: impl Fn() + Send + Sync + 'static,
) {
    let repaint = Arc::new(repaint);
    let (args, auth_note) = build_download_args(url, opts, auth);

    if let Some(note) = auth_note {
        let _ = tx.send(WorkerEvent::DownloadLog(format!("[auth] {note}")));
    }
    let _ = tx.send(WorkerEvent::DownloadLog(format!(
        "[cmd] yt-dlp {}",
        redact_args_for_log(&args)
    )));
    repaint();

    let mut cmd = hidden_command(ytdlp_path);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(WorkerEvent::DownloadFinished(Err(format!(
                "Failed to start yt-dlp: {e}"
            ))));
            repaint();
            return;
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let tx_out = tx.clone();
    let rp_out = Arc::clone(&repaint);
    let out_handle = thread::spawn(move || {
        if let Some(pipe) = stdout {
            read_lossy_lines(pipe, |line| {
                if let Some(prog) = parse_progress_line(&line) {
                    let _ = tx_out.send(WorkerEvent::DownloadProgress(prog));
                } else if !line.trim().is_empty() {
                    let _ = tx_out.send(WorkerEvent::DownloadLog(line));
                }
                rp_out();
            });
        }
    });

    let tx_err = tx.clone();
    let rp_err = Arc::clone(&repaint);
    let err_handle = thread::spawn(move || {
        let mut last_err = String::new();
        if let Some(pipe) = stderr {
            read_lossy_lines(pipe, |line| {
                if !line.trim().is_empty() {
                    last_err = line.clone();
                    let _ = tx_err.send(WorkerEvent::DownloadLog(format!("[stderr] {line}")));
                    rp_err();
                }
            });
        }
        last_err
    });

    let mut cancelled = false;
    let exit_status = loop {
        if cancel_flag.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            cancelled = true;
            break None;
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => thread::sleep(Duration::from_millis(80)),
            Err(e) => {
                let _ = tx.send(WorkerEvent::DownloadFinished(Err(format!(
                    "Error monitoring yt-dlp process: {e}"
                ))));
                repaint();
                return;
            }
        }
    };

    let _ = out_handle.join();
    let last_stderr = err_handle.join().unwrap_or_default();

    if cancelled {
        let _ = tx.send(WorkerEvent::DownloadFinished(Err(
            "Download cancelled by user.".to_string(),
        )));
    } else if let Some(status) = exit_status {
        if status.success() {
            let _ = tx.send(WorkerEvent::DownloadProgress(DownloadProgress {
                percent: 100.0,
                status: "Completed!".to_string(),
            }));
            let _ = tx.send(WorkerEvent::DownloadFinished(Ok(
                "Download completed successfully!".to_string(),
            )));
        } else {
            let msg = if !last_stderr.is_empty() {
                last_stderr
            } else {
                format!("yt-dlp failed with exit code {:?}", status.code())
            };
            let _ = tx.send(WorkerEvent::DownloadFinished(Err(msg)));
        }
    }
    repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_template_line() {
        let line = "YTDLP_PROG| 42.5%| 5.20MiB/s|00:12|12.40MiB|29.18MiB";
        let p = parse_progress_line(line).expect("should parse");
        assert!((p.percent - 42.5).abs() < 0.01);
        assert!(p.status.contains("5.20MiB/s"));
        assert!(p.status.contains("00:12"));
    }

    #[test]
    fn read_lossy_lines_survives_non_utf8() {
        let data: &[u8] = b"first line\r\nnon-utf8: \xff\xfe\xf4\r\nthird line\n";
        let mut lines = Vec::new();
        read_lossy_lines(data, |line| lines.push(line));
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "first line");
        assert!(lines[1].starts_with("non-utf8: "));
        assert_eq!(lines[2], "third line");
    }

    #[test]
    fn builds_download_sections_args_when_clip_range_set() {
        use crate::models::{AudioFormat, AuthMethod, BrowserChoice, ClipRange, VideoContainer};
        use std::path::PathBuf;

        let opts = DownloadOptions {
            output_dir: PathBuf::from("downloads"),
            mode: DownloadMode::VideoAndAudio,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            quality: QualityPreset::Best,
            custom_format_id: String::new(),
            embed_thumbnail: false,
            embed_metadata: false,
            write_subtitles: false,
            allow_playlist: false,
            clip_range: Some(ClipRange::parse("10", "1:05", true).unwrap()),
        };
        let auth = AuthConfig {
            method: AuthMethod::None,
            browser: BrowserChoice::Chrome,
            custom_cookies_path: String::new(),
            username: String::new(),
            password: String::new(),
        };

        let (args, _) = build_download_args("https://youtu.be/dQw4w9WgXcQ", &opts, &auth);
        let idx = args
            .iter()
            .position(|a| a == "--download-sections")
            .expect("missing --download-sections");
        assert_eq!(args[idx + 1], "*00:00:10-00:01:05");
        assert!(args.iter().any(|a| a == "--force-keyframes-at-cuts"));
        assert!(args
            .iter()
            .any(|a| a.contains("[clip 00m10s-01m05s]")));
    }
}
