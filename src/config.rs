use crate::models::{
    AudioFormat, AuthMethod, BrowserChoice, DownloadMode, InputMode, QualityPreset, VideoContainer,
};
use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub input_mode: InputMode,
    pub download_dir: PathBuf,
    pub mode: DownloadMode,
    pub video_container: VideoContainer,
    pub audio_format: AudioFormat,
    pub quality: QualityPreset,
    pub embed_thumbnail: bool,
    pub embed_metadata: bool,
    pub write_subtitles: bool,
    pub allow_playlist: bool,
    pub ignore_errors: bool,
    pub use_archive: bool,
    pub sleep_interval_secs: u32,
    pub auth_method: AuthMethod,
    pub browser: BrowserChoice,
    pub custom_cookies_path: String,
    pub saved_username: String,
    pub remember_password: bool,
    pub dark_mode: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        let download_dir = UserDirs::new()
            .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));

        Self {
            input_mode: InputMode::Single,
            download_dir,
            mode: DownloadMode::VideoAndAudio,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            quality: QualityPreset::Best,
            embed_thumbnail: false,
            embed_metadata: true,
            write_subtitles: false,
            allow_playlist: false,
            ignore_errors: true,
            use_archive: false,
            sleep_interval_secs: 0,
            auth_method: AuthMethod::ProjectCookiesFolder,
            browser: BrowserChoice::Chrome,
            custom_cookies_path: String::new(),
            saved_username: String::new(),
            remember_password: false,
            dark_mode: true,
        }
    }
}

impl AppConfig {
    pub fn config_file_path() -> Option<PathBuf> {
        ProjectDirs::from("io", "ytdlp-rs", "ytdlp-rs")
            .map(|dirs| dirs.config_dir().join("config.json"))
    }

    pub fn data_bin_dir() -> Option<PathBuf> {
        ProjectDirs::from("io", "ytdlp-rs", "ytdlp-rs")
            .map(|dirs| dirs.data_local_dir().join("bin"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_file_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = Self::config_file_path() else {
            return Err("Could not determine OS config directory".to_string());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| e.to_string())
    }
}
