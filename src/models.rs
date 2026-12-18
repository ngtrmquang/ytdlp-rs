use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Platform {
    YouTube,
    X,
    TikTok,
    Instagram,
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
            Self::Other => None,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::YouTube => "YouTube",
            Self::X => "X (Twitter)",
            Self::TikTok => "TikTok",
            Self::Instagram => "Instagram",
            Self::Other => "Web",
        }
    }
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
}

#[derive(Debug, Clone, Default)]
pub struct DownloadProgress {
    pub percent: f32,
    pub status: String,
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
            Platform::detect_from_url("https://vimeo.com/12345").cookie_filename(),
            None
        );
    }
}
