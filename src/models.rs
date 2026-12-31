use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Platform {
    YouTube,
    X,
    TikTok,
    Instagram,
    Patreon,
    Other,
}

impl Platform {
    pub fn detect_from_url(url: &str) -> Self {
        let lower = url.trim().to_lowercase();
        if lower.contains("youtube.com") || lower.contains("youtu.be") {
            Self::YouTube
        } else if lower.contains("x.com") || lower.contains("twitter.com") {
            Self::X
        } else if lower.contains("tiktok.com") {
            Self::TikTok
        } else if lower.contains("instagram.com") || lower.contains("instagr.am") {
            Self::Instagram
        } else if lower.contains("patreon.com") {
            Self::Patreon
        } else {
            Self::Other
        }
    }

    pub fn cookie_filename(&self) -> Option<&'static str> {
        match self {
            Self::YouTube => Some("youtube.txt"),
            Self::X => Some("x.txt"),
            Self::TikTok => Some("tiktok.txt"),
            Self::Instagram => Some("instagram.txt"),
            Self::Patreon => Some("patreon.txt"),
            Self::Other => None,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::YouTube => "YouTube",
            Self::X => "X (Twitter)",
            Self::TikTok => "TikTok",
            Self::Instagram => "Instagram",
            Self::Patreon => "Patreon",
            Self::Other => "Web",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InputMode {
    #[default]
    Single,
    Batch,
}

pub fn parse_batch_urls(raw: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut seen = HashSet::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        for token in trimmed.split_whitespace() {
            let cleaned = token.trim_matches(|c: char| {
                matches!(c, '"' | '\'' | ',' | ';' | '<' | '>' | '(' | ')' | '[' | ']')
            });
            if (cleaned.starts_with("http://") || cleaned.starts_with("https://"))
                && cleaned.len() > 10
                && seen.insert(cleaned.to_string())
            {
                urls.push(cleaned.to_string());
            }
        }
    }

    urls
}

#[derive(Debug, Clone)]
pub struct FormatOption {
    pub format_id: String,
    pub ext: String,
    pub resolution: String,
    pub height: Option<u32>,
    pub fps: Option<f32>,
    pub vcodec: String,
    pub acodec: String,
    pub filesize: Option<u64>,
    pub tbr: Option<f64>,
    pub note: String,
}

impl FormatOption {
    pub fn has_video(&self) -> bool {
        !self.vcodec.is_empty() && self.vcodec != "none"
    }

    pub fn has_audio(&self) -> bool {
        !self.acodec.is_empty() && self.acodec != "none"
    }

    pub fn kind_label(&self) -> &'static str {
        match (self.has_video(), self.has_audio()) {
            (true, true) => "Video+Audio",
            (true, false) => "Video Only",
            (false, true) => "Audio Only",
            (false, false) => "Other",
        }
    }

    pub fn human_size(&self) -> String {
        match self.filesize {
            Some(bytes) if bytes > 0 => format_bytes(bytes),
            _ => match self.tbr {
                Some(tbr) if tbr > 0.0 => format!("{:.0} kbps", tbr),
                _ => "—".to_string(),
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub title: String,
    pub uploader: String,
    pub extractor: String,
    pub duration_secs: Option<f64>,
    pub view_count: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub formats: Vec<FormatOption>,
}

impl MediaInfo {
    pub fn formatted_duration(&self) -> String {
        match self.duration_secs {
            Some(secs) if secs >= 0.0 => {
                let total = secs.round() as u64;
                let h = total / 3600;
                let m = (total % 3600) / 60;
                let s = total % 60;
                if h > 0 {
                    format!("{h:02}:{m:02}:{s:02}")
                } else {
                    format!("{m:02}:{s:02}")
                }
            }
            _ => "Unknown".to_string(),
        }
    }

    pub fn formatted_views(&self) -> Option<String> {
        self.view_count.map(|v| {
            if v >= 1_000_000_000 {
                format!("{:.1}B views", v as f64 / 1_000_000_000.0)
            } else if v >= 1_000_000 {
                format!("{:.1}M views", v as f64 / 1_000_000.0)
            } else if v >= 1_000 {
                format!("{:.1}K views", v as f64 / 1_000.0)
            } else {
                format!("{v} views")
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DownloadMode {
    #[default]
    VideoAndAudio,
    AudioOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VideoContainer {
    #[default]
    Mp4,
    Mkv,
    Webm,
    Auto,
}

impl VideoContainer {
    pub const ALL: [Self; 4] = [Self::Mp4, Self::Mkv, Self::Webm, Self::Auto];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Mp4 => "MP4 (Most Compatible)",
            Self::Mkv => "MKV",
            Self::Webm => "WebM",
            Self::Auto => "Auto (Original)",
        }
    }

    pub fn ext(&self) -> Option<&'static str> {
        match self {
            Self::Mp4 => Some("mp4"),
            Self::Mkv => Some("mkv"),
            Self::Webm => Some("webm"),
            Self::Auto => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AudioFormat {
    #[default]
    Mp3,
    M4a,
    Opus,
    Flac,
    Wav,
}

impl AudioFormat {
    pub const ALL: [Self; 5] = [Self::Mp3, Self::M4a, Self::Opus, Self::Flac, Self::Wav];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Mp3 => "MP3",
            Self::M4a => "M4A (AAC)",
            Self::Opus => "Opus",
            Self::Flac => "FLAC (Lossless)",
            Self::Wav => "WAV",
        }
    }

    pub fn ext(&self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Opus => "opus",
            Self::Flac => "flac",
            Self::Wav => "wav",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum QualityPreset {
    #[default]
    Best,
    P2160,
    P1440,
    P1080,
    P720,
    P480,
    P360,
    CustomFormatId,
}

impl QualityPreset {
    pub const ALL: [Self; 8] = [
        Self::Best,
        Self::P2160,
        Self::P1440,
        Self::P1080,
        Self::P720,
        Self::P480,
        Self::P360,
        Self::CustomFormatId,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Best => "Best Available",
            Self::P2160 => "2160p (4K)",
            Self::P1440 => "1440p (2K)",
            Self::P1080 => "1080p (Full HD)",
            Self::P720 => "720p (HD)",
            Self::P480 => "480p",
            Self::P360 => "360p",
            Self::CustomFormatId => "Custom Format ID",
        }
    }

    pub fn max_height(&self) -> Option<u32> {
        match self {
            Self::P2160 => Some(2160),
            Self::P1440 => Some(1440),
            Self::P1080 => Some(1080),
            Self::P720 => Some(720),
            Self::P480 => Some(480),
            Self::P360 => Some(360),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BrowserChoice {
    #[default]
    Chrome,
    Edge,
    Firefox,
    Brave,
    Opera,
    Vivaldi,
}

impl BrowserChoice {
    pub const ALL: [Self; 6] = [
        Self::Chrome,
        Self::Edge,
        Self::Firefox,
        Self::Brave,
        Self::Opera,
        Self::Vivaldi,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Chrome => "Google Chrome",
            Self::Edge => "Microsoft Edge",
            Self::Firefox => "Mozilla Firefox",
            Self::Brave => "Brave",
            Self::Opera => "Opera",
            Self::Vivaldi => "Vivaldi",
        }
    }

    pub fn ytdlp_arg(&self) -> &'static str {
        match self {
            Self::Chrome => "chrome",
            Self::Edge => "edge",
            Self::Firefox => "firefox",
            Self::Brave => "brave",
            Self::Opera => "opera",
            Self::Vivaldi => "vivaldi",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AuthMethod {
    #[default]
    ProjectCookiesFolder,
    BrowserCookies,
    CustomCookiesFile,
    UsernamePassword,
    None,
}

impl AuthMethod {
    pub const ALL: [Self; 5] = [
        Self::ProjectCookiesFolder,
        Self::BrowserCookies,
        Self::CustomCookiesFile,
        Self::UsernamePassword,
        Self::None,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::ProjectCookiesFolder => "Auto (cookies/ folder)",
            Self::BrowserCookies => "Cookies from Browser",
            Self::CustomCookiesFile => "Custom cookies.txt",
            Self::UsernamePassword => "Account (User & Pass)",
            Self::None => "No Authentication",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClipRange {
    pub start_secs: Option<f64>,
    pub end_secs: Option<f64>,
    pub force_keyframes: bool,
}

impl ClipRange {
    pub fn parse(
        start_raw: &str,
        end_raw: &str,
        force_keyframes: bool,
    ) -> Result<Self, String> {
        let start_trimmed = start_raw.trim();
        let end_trimmed = end_raw.trim();

        if start_trimmed.is_empty() && end_trimmed.is_empty() {
            return Err(
                "Enter at least a Start or End time (e.g. 15, 1:30, or 01:02:30).".to_string(),
            );
        }

        let start_secs = if start_trimmed.is_empty() {
            None
        } else {
            Some(parse_timestamp(start_trimmed)?)
        };

        let end_secs = if end_trimmed.is_empty() {
            None
        } else {
            Some(parse_timestamp(end_trimmed)?)
        };

        if let (Some(s), Some(e)) = (start_secs, end_secs) {
            if e <= s {
                return Err("End time must be greater than Start time.".to_string());
            }
        }

        Ok(Self {
            start_secs,
            end_secs,
            force_keyframes,
        })
    }

    pub fn ytdlp_section_arg(&self) -> String {
        let start = self
            .start_secs
            .map(format_ytdlp_timestamp)
            .unwrap_or_else(|| "0".to_string());
        let end = self
            .end_secs
            .map(format_ytdlp_timestamp)
            .unwrap_or_else(|| "inf".to_string());
        format!("*{start}-{end}")
    }

    pub fn filename_tag(&self) -> String {
        let start = self
            .start_secs
            .map(format_filename_timestamp)
            .unwrap_or_else(|| "00m00s".to_string());
        let end = self
            .end_secs
            .map(format_filename_timestamp)
            .unwrap_or_else(|| "end".to_string());
        format!("{start}-{end}")
    }
}

pub fn parse_timestamp(raw: &str) -> Result<f64, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Timestamp cannot be empty.".to_string());
    }

    let parts: Vec<&str> = trimmed.split(':').collect();
    match parts.as_slice() {
        [secs_str] => {
            let secs: f64 = secs_str.parse().map_err(|_| {
                format!(
                    "Invalid timestamp '{raw}'. Use seconds (e.g. 90), MM:SS (e.g. 1:30), or HH:MM:SS."
                )
            })?;
            if !secs.is_finite() || secs < 0.0 {
                return Err(format!("Timestamp '{raw}' must be a non-negative number."));
            }
            Ok(secs)
        }
        [mins_str, secs_str] => {
            let mins: u64 = mins_str
                .parse()
                .map_err(|_| format!("Invalid minutes in '{raw}'. Use MM:SS (e.g. 1:30)."))?;
            let secs: f64 = secs_str
                .parse()
                .map_err(|_| format!("Invalid seconds in '{raw}'. Use MM:SS (e.g. 1:30)."))?;
            if !secs.is_finite() || !(0.0..60.0).contains(&secs) {
                return Err(format!("Seconds in '{raw}' must be between 0 and 59.99."));
            }
            Ok(mins as f64 * 60.0 + secs)
        }
        [hours_str, mins_str, secs_str] => {
            let hours: u64 = hours_str
                .parse()
                .map_err(|_| format!("Invalid hours in '{raw}'. Use HH:MM:SS (e.g. 01:02:30)."))?;
            let mins: u64 = mins_str.parse().map_err(|_| {
                format!("Invalid minutes in '{raw}'. Use HH:MM:SS (e.g. 01:02:30).")
            })?;
            let secs: f64 = secs_str.parse().map_err(|_| {
                format!("Invalid seconds in '{raw}'. Use HH:MM:SS (e.g. 01:02:30).")
            })?;
            if mins >= 60 {
                return Err(format!("Minutes in '{raw}' must be between 0 and 59."));
            }
            if !secs.is_finite() || !(0.0..60.0).contains(&secs) {
                return Err(format!("Seconds in '{raw}' must be between 0 and 59.99."));
            }
            Ok(hours as f64 * 3600.0 + mins as f64 * 60.0 + secs)
        }
        _ => Err(format!(
            "Invalid timestamp '{raw}'. Use seconds (e.g. 90), MM:SS (e.g. 1:30), or HH:MM:SS."
        )),
    }
}

fn format_ytdlp_timestamp(secs: f64) -> String {
    let whole = secs.floor() as u64;
    let frac = secs - (whole as f64);
    let h = whole / 3600;
    let m = (whole % 3600) / 60;
    let s = whole % 60;
    if frac >= 0.001 {
        let frac_str = format!("{:.3}", frac);
        let trimmed_frac = frac_str.trim_start_matches('0').trim_end_matches('0');
        format!("{h:02}:{m:02}:{s:02}{trimmed_frac}")
    } else {
        format!("{h:02}:{m:02}:{s:02}")
    }
}

fn format_filename_timestamp(secs: f64) -> String {
    let whole = secs.floor() as u64;
    let frac = secs - (whole as f64);
    let h = whole / 3600;
    let m = (whole % 3600) / 60;
    let s = whole % 60;
    let sec_part = if frac >= 0.001 {
        let frac_str = format!("{:.2}", frac);
        let trimmed_frac = frac_str.trim_start_matches('0').trim_end_matches('0');
        format!("{s:02}{trimmed_frac}s")
    } else {
        format!("{s:02}s")
    };
    if h > 0 {
        format!("{h}h{m:02}m{sec_part}")
    } else {
        format!("{m:02}m{sec_part}")
    }
}

#[derive(Debug, Clone)]
pub struct DownloadOptions {
    pub output_dir: PathBuf,
    pub mode: DownloadMode,
    pub video_container: VideoContainer,
    pub audio_format: AudioFormat,
    pub quality: QualityPreset,
    pub custom_format_id: String,
    pub embed_thumbnail: bool,
    pub embed_metadata: bool,
    pub write_subtitles: bool,
    pub allow_playlist: bool,
    pub ignore_errors: bool,
    pub use_archive: bool,
    pub sleep_interval_secs: u32,
    pub clip_range: Option<ClipRange>,
}

#[derive(Debug, Clone, Default)]
pub struct DownloadProgress {
    pub percent: f32,
    pub status: String,
}

pub const SLEEP_PRESETS: [u32; 6] = [0, 1, 2, 3, 5, 10];

pub fn sleep_preset_label(secs: u32) -> String {
    if secs == 0 {
        "Off".to_string()
    } else {
        format!("{secs}s")
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GiB", b / GB)
    } else if b >= MB {
        format!("{:.1} MiB", b / MB)
    } else if b >= KB {
        format!("{:.0} KiB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_supported_platforms_and_cookie_files() {
        assert_eq!(
            Platform::detect_from_url("https://youtu.be/dQw4w9WgXcQ").cookie_filename(),
            Some("youtube.txt")
        );
        assert_eq!(
            Platform::detect_from_url("https://x.com/user/status/12345").cookie_filename(),
            Some("x.txt")
        );
        assert_eq!(
            Platform::detect_from_url("https://www.tiktok.com/@creator/video/123")
                .cookie_filename(),
            Some("tiktok.txt")
        );
        assert_eq!(
            Platform::detect_from_url("https://www.instagram.com/reel/abc/").cookie_filename(),
            Some("instagram.txt")
        );
        assert_eq!(
            Platform::detect_from_url("https://www.patreon.com/posts/audio-82212301")
                .cookie_filename(),
            Some("patreon.txt")
        );
        assert_eq!(
            Platform::detect_from_url("https://vimeo.com/12345").cookie_filename(),
            None
        );
    }

    #[test]
    fn parses_and_deduplicates_batch_urls() {
        let input = "\
            # Patreon batch list\n\
            01 https://www.patreon.com/posts/one-111\n\
            \"https://www.patreon.com/posts/two-222\",\n\
            https://www.patreon.com/posts/one-111\n\
            not-a-url\n";
        let parsed = parse_batch_urls(input);
        assert_eq!(
            parsed,
            vec![
                "https://www.patreon.com/posts/one-111".to_string(),
                "https://www.patreon.com/posts/two-222".to_string(),
            ]
        );
    }

    #[test]
    fn parses_valid_timestamps() {
        assert!((parse_timestamp("45").unwrap() - 45.0).abs() < 1e-6);
        assert!((parse_timestamp("12.5").unwrap() - 12.5).abs() < 1e-6);
        assert!((parse_timestamp("1:30").unwrap() - 90.0).abs() < 1e-6);
        assert!((parse_timestamp("01:02:03").unwrap() - 3723.0).abs() < 1e-6);
        assert!((parse_timestamp("00:00:15.5").unwrap() - 15.5).abs() < 1e-6);
    }

    #[test]
    fn rejects_invalid_timestamps_and_ranges() {
        assert!(parse_timestamp("").is_err());
        assert!(parse_timestamp("-5").is_err());
        assert!(parse_timestamp("1:60").is_err());
        assert!(parse_timestamp("1:2:3:4").is_err());
        assert!(parse_timestamp("abc").is_err());

        assert!(ClipRange::parse("", "", false).is_err());
        assert!(ClipRange::parse("30", "30", false).is_err());
        assert!(ClipRange::parse("1:00", "0:45", false).is_err());
    }

    #[test]
    fn builds_clip_range_section_and_filename_tags() {
        let full = ClipRange::parse("15", "1:30", false).unwrap();
        assert_eq!(full.ytdlp_section_arg(), "*00:00:15-00:01:30");
        assert_eq!(full.filename_tag(), "00m15s-01m30s");

        let from_start = ClipRange::parse("", "45", false).unwrap();
        assert_eq!(from_start.ytdlp_section_arg(), "*0-00:00:45");
        assert_eq!(from_start.filename_tag(), "00m00s-00m45s");

        let to_end = ClipRange::parse("1:02:05", "", true).unwrap();
        assert_eq!(to_end.ytdlp_section_arg(), "*01:02:05-inf");
        assert_eq!(to_end.filename_tag(), "1h02m05s-end");
    }
}
