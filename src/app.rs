use crate::auth::{
    ensure_cookies_folder, keyring_delete_password, keyring_load_password, keyring_save_password,
    scan_cookie_slots, AuthConfig, CookieSlotStatus,
};
use crate::config::AppConfig;
use crate::deps::{detect_tools, download_latest_ffmpeg, download_latest_ytdlp, ToolStatus};
use crate::models::{
    parse_batch_urls, sleep_preset_label, AudioFormat, AuthMethod, BrowserChoice, ClipRange,
    DownloadMode, DownloadOptions, DownloadProgress, InputMode, MediaInfo, Platform, QualityPreset,
    VideoContainer, SLEEP_PRESETS,
};
use crate::ytdlp::{fetch_media_info, fetch_thumbnail, run_download, WorkerEvent};
use eframe::egui::{self, Color32, RichText, Rounding, Stroke, TextureHandle, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

pub struct YtdlpApp {
    config: AppConfig,
    url_input: String,
    batch_input: String,
    custom_format_id: String,

    clip_enabled: bool,
    clip_start: String,
    clip_end: String,
    clip_force_keyframes: bool,

    password_input: String,
    show_password: bool,
    auth_section_open: bool,
    cookie_slots: Vec<CookieSlotStatus>,

    tools: ToolStatus,
    checking_tools: bool,
    updating_ytdlp: bool,
    updating_ffmpeg: bool,

    fetching_info: bool,
    media_info: Option<MediaInfo>,
    thumbnail_tex: Option<TextureHandle>,
    loading_thumbnail: bool,
    formats_expanded: bool,

    downloading: bool,
    progress: DownloadProgress,
    cancel_flag: Option<Arc<AtomicBool>>,

    status_banner: Option<(BannerKind, String)>,
    logs: Vec<String>,
    show_logs: bool,

    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BannerKind {
    Info,
    Success,
    Error,
}

impl YtdlpApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = AppConfig::load();
        configure_fallback_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, config.dark_mode);

        let cookie_slots = scan_cookie_slots();

        let password_input = if config.remember_password && !config.saved_username.is_empty() {
            keyring_load_password(&config.saved_username).unwrap_or_default()
        } else {
            String::new()
        };

        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            config,
            url_input: String::new(),
            batch_input: String::new(),
            custom_format_id: String::new(),
            clip_enabled: false,
            clip_start: String::new(),
            clip_end: String::new(),
            clip_force_keyframes: false,
            password_input,
            show_password: false,
            auth_section_open: false,
            cookie_slots,
            tools: ToolStatus::default(),
            checking_tools: false,
            updating_ytdlp: false,
            updating_ffmpeg: false,
            fetching_info: false,
            media_info: None,
            thumbnail_tex: None,
            loading_thumbnail: false,
            formats_expanded: false,
            downloading: false,
            progress: DownloadProgress::default(),
            cancel_flag: None,
            status_banner: None,
            logs: Vec::new(),
            show_logs: false,
            tx,
            rx,
        };

        app.trigger_tool_check(cc.egui_ctx.clone());
        app
    }

    fn current_auth(&self) -> AuthConfig {
        AuthConfig {
            method: self.config.auth_method,
            browser: self.config.browser,
            custom_cookies_path: self.config.custom_cookies_path.clone(),
            username: self.config.saved_username.clone(),
            password: self.password_input.clone(),
        }
    }

    fn save_config_silently(&self) {
        let _ = self.config.save();
    }

    fn trigger_tool_check(&mut self, ctx: egui::Context) {
        self.checking_tools = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let status = detect_tools();
            let _ = tx.send(WorkerEvent::ToolsChecked(status));
            ctx.request_repaint();
        });
    }

    fn trigger_ytdlp_download(&mut self, ctx: egui::Context) {
        if self.updating_ytdlp {
            return;
        }
        self.updating_ytdlp = true;
        self.status_banner = Some((
            BannerKind::Info,
            "Downloading latest yt-dlp binary from GitHub...".to_string(),
        ));
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = download_latest_ytdlp();
            let _ = tx.send(WorkerEvent::YtdlpDownloaded(res));
            ctx.request_repaint();
        });
    }

    fn trigger_ffmpeg_download(&mut self, ctx: egui::Context) {
        if self.updating_ffmpeg {
            return;
        }
        self.updating_ffmpeg = true;
        self.status_banner = Some((
            BannerKind::Info,
            "Downloading and extracting ffmpeg (this may take a moment)...".to_string(),
        ));
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = download_latest_ffmpeg();
            let _ = tx.send(WorkerEvent::FfmpegDownloaded(res));
            ctx.request_repaint();
        });
    }

    fn trigger_fetch_info(&mut self, ctx: egui::Context) {
        let url = self.url_input.trim().to_string();
        if url.is_empty() {
            self.status_banner = Some((
                BannerKind::Error,
                "Please enter a video URL first.".to_string(),
            ));
            return;
        }
        let Some(ytdlp_path) = self.tools.ytdlp_path.clone() else {
            self.status_banner = Some((
                BannerKind::Error,
                "yt-dlp not found. Click 'Install yt-dlp' in the top bar first.".to_string(),
            ));
            return;
        };

        self.fetching_info = true;
        self.media_info = None;
        self.thumbnail_tex = None;
        self.loading_thumbnail = false;
        self.status_banner = Some((BannerKind::Info, "Fetching media info...".to_string()));

        let auth = self.current_auth();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = fetch_media_info(&ytdlp_path, &url, &auth);
            let _ = tx.send(WorkerEvent::MetadataFetched(res));
            ctx.request_repaint();
        });
    }

    fn trigger_thumbnail_load(&mut self, thumb_url: String, ctx: egui::Context) {
        self.loading_thumbnail = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = fetch_thumbnail(&thumb_url);
            let _ = tx.send(WorkerEvent::ThumbnailLoaded(res));
            ctx.request_repaint();
        });
    }

    fn import_batch_file(&mut self) {
        let Some(file) = rfd::FileDialog::new()
            .add_filter("URL List", &["txt", "csv", "md", "html"])
            .pick_file()
        else {
            return;
        };

        match std::fs::read_to_string(&file) {
            Ok(contents) => {
                let extracted = parse_batch_urls(&contents);
                if extracted.is_empty() {
                    self.status_banner = Some((
                        BannerKind::Error,
                        format!("No valid HTTP/HTTPS URLs found in {}", file.display()),
                    ));
                    return;
                }
                let mut combined = self.batch_input.clone();
                if !combined.trim().is_empty() && !combined.ends_with('\n') {
                    combined.push('\n');
                }
                combined.push_str(&extracted.join("\n"));
                let deduped = parse_batch_urls(&combined);
                self.batch_input = deduped.join("\n");
                self.status_banner = Some((
                    BannerKind::Info,
                    format!(
                        "Loaded {} URL(s) from {} ({} total queued).",
                        extracted.len(),
                        file.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file"),
                        deduped.len()
                    ),
                ));
            }
            Err(e) => {
                self.status_banner = Some((
                    BannerKind::Error,
                    format!("Failed to read file {}: {e}", file.display()),
                ));
            }
        }
    }

    fn trigger_download(&mut self, ctx: egui::Context) {
        let urls: Vec<String> = match self.config.input_mode {
            InputMode::Single => {
                let u = self.url_input.trim().to_string();
                if u.is_empty() {
                    self.status_banner = Some((
                        BannerKind::Error,
                        "Please enter a URL to download.".to_string(),
                    ));
                    return;
                }
                vec![u]
            }
            InputMode::Batch => {
                let parsed = parse_batch_urls(&self.batch_input);
                if parsed.is_empty() {
                    self.status_banner = Some((
                        BannerKind::Error,
                        "Please paste at least one valid HTTP/HTTPS URL or load a .txt file."
                            .to_string(),
                    ));
                    return;
                }
                parsed
            }
        };

        let Some(ytdlp_path) = self.tools.ytdlp_path.clone() else {
            self.status_banner = Some((
                BannerKind::Error,
                "yt-dlp not found. Click 'Install yt-dlp' in the top bar first.".to_string(),
            ));
            return;
        };

        if !self.config.download_dir.exists() {
            if let Err(e) = std::fs::create_dir_all(&self.config.download_dir) {
                self.status_banner = Some((
                    BannerKind::Error,
                    format!("Invalid download folder: {e}"),
                ));
                return;
            }
        }

        if self.config.auth_method == AuthMethod::UsernamePassword
            && self.config.remember_password
            && !self.config.saved_username.trim().is_empty()
            && !self.password_input.is_empty()
        {
            let _ = keyring_save_password(&self.config.saved_username, &self.password_input);
        }
        self.save_config_silently();

        let clip_range = if self.clip_enabled {
            if !self.tools.ffmpeg_available {
                self.status_banner = Some((
                    BannerKind::Error,
                    "Time-range clipping requires ffmpeg. Click 'Install ffmpeg' in the top bar first."
                        .to_string(),
                ));
                return;
            }
            match ClipRange::parse(&self.clip_start, &self.clip_end, self.clip_force_keyframes) {
                Ok(range) => Some(range),
                Err(err) => {
                    self.status_banner = Some((BannerKind::Error, err));
                    return;
                }
            }
        } else {
            None
        };

        let opts = DownloadOptions {
            output_dir: self.config.download_dir.clone(),
            mode: self.config.mode,
            video_container: self.config.video_container,
            audio_format: self.config.audio_format,
            quality: self.config.quality,
            custom_format_id: self.custom_format_id.clone(),
            embed_thumbnail: self.config.embed_thumbnail,
            embed_metadata: self.config.embed_metadata,
            write_subtitles: self.config.write_subtitles,
            allow_playlist: self.config.allow_playlist,
            ignore_errors: self.config.ignore_errors,
            use_archive: self.config.use_archive,
            sleep_interval_secs: self.config.sleep_interval_secs,
            clip_range,
        };
        let auth = self.current_auth();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(Arc::clone(&cancel_flag));
        self.downloading = true;
        self.progress = DownloadProgress {
            percent: 0.0,
            status: if urls.len() > 1 {
                format!("Starting batch download ({} URLs)...", urls.len())
            } else {
                "Starting download...".to_string()
            },
        };
        self.status_banner = None;
        self.logs.clear();

        let tx = self.tx.clone();
        thread::spawn(move || {
            let repaint_ctx = ctx.clone();
            run_download(
                &ytdlp_path,
                &urls,
                &opts,
                &auth,
                cancel_flag,
                tx,
                move || repaint_ctx.request_repaint(),
            );
        });
    }

    fn process_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                WorkerEvent::ToolsChecked(status) => {
                    self.tools = status;
                    self.checking_tools = false;
                }
                WorkerEvent::YtdlpDownloaded(res) => {
                    self.updating_ytdlp = false;
                    match res {
                        Ok(path) => {
                            self.status_banner = Some((
                                BannerKind::Success,
                                format!("yt-dlp updated successfully ({})", path.display()),
                            ));
                            self.trigger_tool_check(ctx.clone());
                        }
                        Err(err) => {
                            self.status_banner = Some((BannerKind::Error, err));
                        }
                    }
                }
                WorkerEvent::FfmpegDownloaded(res) => {
                    self.updating_ffmpeg = false;
                    match res {
                        Ok(path) => {
                            self.status_banner = Some((
                                BannerKind::Success,
                                format!("ffmpeg installed successfully ({})", path.display()),
                            ));
                            self.trigger_tool_check(ctx.clone());
                        }
                        Err(err) => {
                            self.status_banner = Some((BannerKind::Error, err));
                        }
                    }
                }
                WorkerEvent::MetadataFetched(res) => {
                    self.fetching_info = false;
                    match res {
                        Ok(info) => {
                            self.status_banner = None;
                            if let Some(thumb) = info.thumbnail_url.clone() {
                                self.trigger_thumbnail_load(thumb, ctx.clone());
                            }
                            self.media_info = Some(info);
                        }
                        Err(err) => {
                            self.logs.push(format!("[fetch error] {err}"));
                            self.status_banner = Some((
                                BannerKind::Error,
                                format!("Could not fetch info: {}", first_meaningful_line(&err)),
                            ));
                        }
                    }
                }
                WorkerEvent::ThumbnailLoaded(res) => {
                    self.loading_thumbnail = false;
                    if let Ok((w, h, rgba)) = res {
                        let color_img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                        self.thumbnail_tex = Some(ctx.load_texture(
                            "media_thumbnail",
                            color_img,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
                WorkerEvent::DownloadLog(line) => {
                    if self.logs.len() >= 1000 {
                        self.logs.remove(0);
                    }
                    self.logs.push(line);
                }
                WorkerEvent::DownloadProgress(prog) => {
                    self.progress = prog;
                }
                WorkerEvent::DownloadFinished(res) => {
                    self.downloading = false;
                    self.cancel_flag = None;
                    match res {
                        Ok(msg) => {
                            self.status_banner = Some((BannerKind::Success, msg));
                        }
                        Err(err) => {
                            self.status_banner = Some((BannerKind::Error, err));
                        }
                    }
                }
            }
        }
    }

    fn render_header(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.heading(RichText::new("ytdlp-rs").strong().size(22.0));
            ui.label(
                RichText::new("YouTube • TikTok • X • Instagram • Patreon • 1000+ sites")
                    .weak()
                    .size(12.0),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let theme_label = if self.config.dark_mode {
                    "Light"
                } else {
                    "Dark"
                };
                if ui.small_button(theme_label).clicked() {
                    self.config.dark_mode = !self.config.dark_mode;
                    apply_theme(ctx, self.config.dark_mode);
                    self.save_config_silently();
                }

                ui.separator();

                if self.updating_ffmpeg {
                    ui.spinner();
                    ui.label("Installing ffmpeg...");
                } else if self.tools.ffmpeg_available {
                    let tip = self
                        .tools
                        .ffmpeg_version
                        .as_deref()
                        .unwrap_or("ffmpeg is installed and ready.");
                    pill(ui, "ffmpeg: OK", Color32::from_rgb(34, 139, 87)).on_hover_text(tip);
                } else {
                    if ui
                        .small_button("Install ffmpeg")
                        .on_hover_text(
                            "1-click download ffmpeg for merging 1080p+ video and audio conversion",
                        )
                        .clicked()
                    {
                        self.trigger_ffmpeg_download(ctx.clone());
                    }
                    pill(ui, "ffmpeg: Missing", Color32::from_rgb(185, 110, 20)).on_hover_text(
                        "Install ffmpeg to merge 1080p+ video and convert audio (MP3/M4A/FLAC).",
                    );
                }

                if self.updating_ytdlp {
                    ui.spinner();
                    ui.label("Updating yt-dlp...");
                } else if let Some(ver) = self.tools.ytdlp_version.clone() {
                    if ui
                        .small_button("Update yt-dlp")
                        .on_hover_text("Download latest official yt-dlp binary from GitHub")
                        .clicked()
                    {
                        self.trigger_ytdlp_download(ctx.clone());
                    }
                    pill(ui, &format!("yt-dlp: {ver}"), Color32::from_rgb(34, 139, 87));
                } else if self.checking_tools {
                    ui.spinner();
                    ui.label("Checking tools...");
                } else {
                    if ui
                        .button(RichText::new("Install yt-dlp").strong())
                        .on_hover_text("1-click download official yt-dlp from GitHub Releases")
                        .clicked()
                    {
                        self.trigger_ytdlp_download(ctx.clone());
                    }
                    pill(ui, "yt-dlp: Missing", Color32::from_rgb(190, 55, 55));
                }
            });
        });
    }

    fn render_url_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        card_frame(ui, |ui| {
            let mut mode_changed = false;
            let batch_urls = if self.config.input_mode == InputMode::Batch {
                parse_batch_urls(&self.batch_input)
            } else {
                Vec::new()
            };

            ui.horizontal(|ui| {
                ui.label(RichText::new("Media Source").strong());
                ui.add_space(4.0);
                if ui
                    .add_enabled(
                        !self.downloading,
                        egui::SelectableLabel::new(
                            self.config.input_mode == InputMode::Single,
                            "Single URL",
                        ),
                    )
                    .clicked()
                {
                    self.config.input_mode = InputMode::Single;
                    mode_changed = true;
                }
                if ui
                    .add_enabled(
                        !self.downloading,
                        egui::SelectableLabel::new(
                            self.config.input_mode == InputMode::Batch,
                            "Batch URLs",
                        ),
                    )
                    .clicked()
                {
                    self.config.input_mode = InputMode::Batch;
                    mode_changed = true;
                }

                match self.config.input_mode {
                    InputMode::Single => {
                        let platform = Platform::detect_from_url(&self.url_input);
                        if !self.url_input.trim().is_empty() {
                            pill(ui, platform.display_name(), Color32::from_rgb(56, 110, 196));
                        }
                    }
                    InputMode::Batch => {
                        let count = batch_urls.len();
                        let badge_color = if count > 0 {
                            Color32::from_rgb(34, 139, 87)
                        } else {
                            Color32::from_rgb(105, 110, 120)
                        };
                        pill(
                            ui,
                            &format!("{count} URL{}", if count == 1 { "" } else { "s" }),
                            badge_color,
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(!self.downloading, egui::Button::new("Clear"))
                                .clicked()
                            {
                                self.batch_input.clear();
                                self.status_banner = None;
                            }
                            if ui
                                .add_enabled(
                                    !self.downloading && !batch_urls.is_empty(),
                                    egui::Button::new("Clean & Deduplicate"),
                                )
                                .on_hover_text(
                                    "Extract valid HTTP/HTTPS links and remove duplicate URLs",
                                )
                                .clicked()
                            {
                                self.batch_input = batch_urls.join("\n");
                            }
                            if ui
                                .add_enabled(!self.downloading, egui::Button::new("Load .txt..."))
                                .on_hover_text("Import URLs from a .txt, .csv, .md, or .html file")
                                .clicked()
                            {
                                self.import_batch_file();
                            }
                        });
                    }
                }
            });

            if mode_changed {
                self.save_config_silently();
            }

            ui.add_space(4.0);

            match self.config.input_mode {
                InputMode::Single => {
                    ui.horizontal(|ui| {
                        let text_edit = egui::TextEdit::singleline(&mut self.url_input)
                            .hint_text(
                                "Paste a YouTube, TikTok, X, Instagram, Patreon, or any yt-dlp URL...",
                            )
                            .desired_width(ui.available_width() - 165.0);
                        let resp = ui.add_enabled(!self.downloading, text_edit);
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            self.trigger_fetch_info(ctx.clone());
                        }

                        if ui
                            .add_enabled(!self.downloading, egui::Button::new("Clear"))
                            .clicked()
                        {
                            self.url_input.clear();
                            self.media_info = None;
                            self.thumbnail_tex = None;
                            self.status_banner = None;
                            self.clip_enabled = false;
                            self.clip_start.clear();
                            self.clip_end.clear();
                        }

                        let fetch_btn = egui::Button::new(RichText::new("Fetch Info").strong())
                            .min_size(Vec2::new(96.0, 24.0));
                        if ui
                            .add_enabled(!self.fetching_info && !self.downloading, fetch_btn)
                            .clicked()
                        {
                            self.trigger_fetch_info(ctx.clone());
                        }
                    });
                }
                InputMode::Batch => {
                    egui::ScrollArea::vertical()
                        .id_salt("batch_urls_scroll")
                        .max_height(125.0)
                        .show(ui, |ui| {
                            let editor = egui::TextEdit::multiline(&mut self.batch_input)
                                .hint_text(
                                    "Paste multiple URLs (one per line) or click 'Load .txt...'\nLines starting with # and duplicate URLs are ignored automatically.",
                                )
                                .desired_rows(5)
                                .desired_width(f32::INFINITY);
                            ui.add_enabled(!self.downloading, editor);
                        });
                }
            }
        });
    }

    fn render_preview(&mut self, ui: &mut egui::Ui) {
        if self.config.input_mode != InputMode::Single {
            return;
        }
        if !self.fetching_info && self.media_info.is_none() {
            return;
        }

        card_frame(ui, |ui| {
            if self.fetching_info {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Fetching title, thumbnail, duration, and available formats...");
                });
                return;
            }

            let Some(info) = self.media_info.clone() else {
                return;
            };

            ui.horizontal_top(|ui| {
                let thumb_box = Vec2::new(220.0, 124.0);
                if let Some(tex) = &self.thumbnail_tex {
                    let size = fit_aspect(tex.size_vec2(), thumb_box);
                    ui.add(egui::Image::new((tex.id(), size)).rounding(Rounding::same(6.0)));
                } else {
                    let (rect, _) = ui.allocate_exact_size(thumb_box, egui::Sense::hover());
                    ui.painter().rect_filled(
                        rect,
                        Rounding::same(6.0),
                        ui.visuals().faint_bg_color,
                    );
                    let label = if self.loading_thumbnail {
                        "Loading thumbnail..."
                    } else {
                        "No Thumbnail"
                    };
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(12.0),
                        ui.visuals().weak_text_color(),
                    );
                }

                ui.add_space(10.0);

                ui.vertical(|ui| {
                    ui.label(RichText::new(&info.title).strong().size(15.5));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("Channel: {}", info.uploader)).weak());
                        ui.separator();
                        ui.label(RichText::new(format!("Platform: {}", info.extractor)).weak());
                        ui.separator();
                        ui.label(
                            RichText::new(format!("Duration: {}", info.formatted_duration()))
                                .strong(),
                        );
                        if let Some(views) = info.formatted_views() {
                            ui.separator();
                            ui.label(RichText::new(views).weak());
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} formats available", info.formats.len()))
                                .small()
                                .weak(),
                        );
                        let toggle_text = if self.formats_expanded {
                            "Hide Formats ▲"
                        } else {
                            "Inspect / Pick Format ▼"
                        };
                        if ui.small_button(toggle_text).clicked() {
                            self.formats_expanded = !self.formats_expanded;
                        }
                    });
                });
            });

            if self.formats_expanded && !info.formats.is_empty() {
                ui.add_space(6.0);
                ui.separator();
                ui.label(
                    RichText::new("Click any format row to select its exact Format ID:")
                        .small()
                        .weak(),
                );
                egui::ScrollArea::vertical()
                    .id_salt("formats_table")
                    .max_height(155.0)
                    .show(ui, |ui| {
                        egui::Grid::new("formats_grid")
                            .striped(true)
                            .min_col_width(60.0)
                            .spacing([12.0, 4.0])
                            .show(ui, |ui| {
                                ui.strong("ID");
                                ui.strong("Ext");
                                ui.strong("Type");
                                ui.strong("Resolution");
                                ui.strong("Size / Bitrate");
                                ui.strong("Note");
                                ui.end_row();

                                for fmt in &info.formats {
                                    let selected = self.config.quality
                                        == QualityPreset::CustomFormatId
                                        && self.custom_format_id == fmt.format_id;
                                    if ui.selectable_label(selected, &fmt.format_id).clicked() {
                                        self.config.quality = QualityPreset::CustomFormatId;
                                        self.custom_format_id = fmt.format_id.clone();
                                    }
                                    ui.label(&fmt.ext);
                                    ui.label(fmt.kind_label());
                                    let res_txt = match fmt.fps {
                                        Some(fps) if fmt.has_video() && fps > 0.0 => {
                                            format!("{} @{:.0}fps", fmt.resolution, fps)
                                        }
                                        _ => fmt.resolution.clone(),
                                    };
                                    ui.label(res_txt);
                                    ui.label(fmt.human_size());
                                    ui.label(&fmt.note);
                                    ui.end_row();
                                }
                            });
                    });
            }
        });
    }

    fn render_output_folder(&mut self, ui: &mut egui::Ui) {
        card_frame(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Download Folder").strong());
                ui.add_space(6.0);

                let mut dir_str = self.config.download_dir.to_string_lossy().to_string();
                let resp = ui.add_enabled(
                    !self.downloading,
                    egui::TextEdit::singleline(&mut dir_str)
                        .desired_width(ui.available_width() - 150.0),
                );
                if resp.changed() {
                    self.config.download_dir = std::path::PathBuf::from(dir_str);
                    self.save_config_silently();
                }

                if ui
                    .add_enabled(!self.downloading, egui::Button::new("Browse..."))
                    .clicked()
                {
                    if let Some(folder) = rfd::FileDialog::new()
                        .set_directory(&self.config.download_dir)
                        .pick_folder()
                    {
                        self.config.download_dir = folder;
                        self.save_config_silently();
                    }
                }

                if ui.button("Open").clicked() {
                    let _ = open::that(&self.config.download_dir);
                }
            });
        });
    }

    fn render_settings(&mut self, ui: &mut egui::Ui) {
        card_frame(ui, |ui| {
            ui.label(RichText::new("Download Settings").strong());
            ui.add_space(6.0);

            let mut changed = false;

            ui.horizontal_wrapped(|ui| {
                ui.label("Mode:");
                if ui
                    .selectable_value(
                        &mut self.config.mode,
                        DownloadMode::VideoAndAudio,
                        "Video + Audio",
                    )
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .selectable_value(
                        &mut self.config.mode,
                        DownloadMode::AudioOnly,
                        "Audio Only",
                    )
                    .changed()
                {
                    changed = true;
                }

                ui.separator();

                match self.config.mode {
                    DownloadMode::VideoAndAudio => {
                        ui.label("Format:");
                        egui::ComboBox::from_id_salt("video_container")
                            .selected_text(self.config.video_container.label())
                            .show_ui(ui, |ui| {
                                for item in VideoContainer::ALL {
                                    if ui
                                        .selectable_value(
                                            &mut self.config.video_container,
                                            item,
                                            item.label(),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                            });

                        ui.separator();

                        ui.label("Quality:");
                        egui::ComboBox::from_id_salt("video_quality")
                            .selected_text(self.config.quality.label())
                            .show_ui(ui, |ui| {
                                for preset in QualityPreset::ALL {
                                    if ui
                                        .selectable_value(
                                            &mut self.config.quality,
                                            preset,
                                            preset.label(),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                    }
                    DownloadMode::AudioOnly => {
                        ui.label("Audio Format:");
                        egui::ComboBox::from_id_salt("audio_format")
                            .selected_text(self.config.audio_format.label())
                            .show_ui(ui, |ui| {
                                for item in AudioFormat::ALL {
                                    if ui
                                        .selectable_value(
                                            &mut self.config.audio_format,
                                            item,
                                            item.label(),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                    }
                }
            });

            if self.config.quality == QualityPreset::CustomFormatId {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Custom Format ID:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.custom_format_id)
                            .hint_text("e.g. 137+140 or 22")
                            .desired_width(180.0),
                    );
                    ui.label(
                        RichText::new("(Fetch Info and click a format row to auto-fill)")
                            .small()
                            .weak(),
                    );
                });
            }

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                changed |= ui
                    .checkbox(&mut self.config.embed_metadata, "Embed Metadata")
                    .changed();
                changed |= ui
                    .checkbox(&mut self.config.embed_thumbnail, "Embed Thumbnail")
                    .changed();
                changed |= ui
                    .checkbox(&mut self.config.write_subtitles, "Download Subtitles")
                    .changed();
                changed |= ui
                    .checkbox(&mut self.config.allow_playlist, "Allow Playlist")
                    .on_hover_text(
                        "Off by default (--no-playlist) so single media links do not expand entire playlists.",
                    )
                    .changed();
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                changed |= ui
                    .checkbox(&mut self.config.ignore_errors, "Skip Locked / Failed Items")
                    .on_hover_text(
                        "Continue downloading remaining items when a batch or playlist item is locked or unavailable (--ignore-errors).",
                    )
                    .changed();
                changed |= ui
                    .checkbox(&mut self.config.use_archive, "Skip Downloaded (Archive)")
                    .on_hover_text(
                        "Record completed IDs in download-archive.txt inside the Download Folder so resumed batches skip already downloaded files.",
                    )
                    .changed();

                ui.separator();
                ui.label("Item Delay:");
                egui::ComboBox::from_id_salt("sleep_interval")
                    .selected_text(sleep_preset_label(self.config.sleep_interval_secs))
                    .width(68.0)
                    .show_ui(ui, |ui| {
                        for secs in SLEEP_PRESETS {
                            if ui
                                .selectable_value(
                                    &mut self.config.sleep_interval_secs,
                                    secs,
                                    sleep_preset_label(secs),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    })
                    .response
                    .on_hover_text(
                        "Pause between downloads (--sleep-interval) to avoid HTTP 429 rate limits on large batches.",
                    );
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled(
                    !self.downloading,
                    egui::Checkbox::new(&mut self.clip_enabled, "Download Time Range (Clip)"),
                )
                .on_hover_text(
                    "Download only a specific section using --download-sections (requires ffmpeg).",
                );

                if self.clip_enabled {
                    ui.separator();
                    ui.label("From:");
                    ui.add_enabled(
                        !self.downloading,
                        egui::TextEdit::singleline(&mut self.clip_start)
                            .hint_text("0:00 or 15")
                            .desired_width(84.0),
                    );
                    ui.label("To:");
                    ui.add_enabled(
                        !self.downloading,
                        egui::TextEdit::singleline(&mut self.clip_end)
                            .hint_text("1:30 or 90")
                            .desired_width(84.0),
                    );
                    ui.add_enabled(
                        !self.downloading,
                        egui::Checkbox::new(&mut self.clip_force_keyframes, "Exact cut"),
                    )
                    .on_hover_text(
                        "Re-encode at cut boundaries (--force-keyframes-at-cuts) for second-accurate cuts.",
                    );

                    if self.config.input_mode == InputMode::Single {
                        if let Some(info) = &self.media_info {
                            if info.duration_secs.is_some() {
                                ui.label(
                                    RichText::new(format!("(Length: {})", info.formatted_duration()))
                                        .small()
                                        .weak(),
                                );
                            }
                        }
                    }
                }
            });

            if self.clip_enabled {
                if !self.tools.ffmpeg_available {
                    ui.label(
                        RichText::new("Requires ffmpeg — click 'Install ffmpeg' in the top bar.")
                            .small()
                            .color(Color32::from_rgb(215, 165, 65)),
                    );
                } else if self.clip_start.trim().is_empty() && self.clip_end.trim().is_empty() {
                    ui.label(
                        RichText::new(
                            "Accepts seconds (15), MM:SS (1:30), or HH:MM:SS. Leave From or To blank for start/end.",
                        )
                        .small()
                        .weak(),
                    );
                } else {
                    match ClipRange::parse(
                        &self.clip_start,
                        &self.clip_end,
                        self.clip_force_keyframes,
                    ) {
                        Err(err) => {
                            ui.label(
                                RichText::new(err)
                                    .small()
                                    .color(Color32::from_rgb(240, 110, 110)),
                            );
                        }
                        Ok(range) => {
                            if self.config.input_mode == InputMode::Single {
                                if let Some(dur) =
                                    self.media_info.as_ref().and_then(|info| info.duration_secs)
                                {
                                    if range.start_secs.unwrap_or(0.0) >= dur {
                                        ui.label(
                                            RichText::new("Start time is beyond the video duration.")
                                                .small()
                                                .color(Color32::from_rgb(215, 165, 65)),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if changed {
                self.save_config_silently();
            }
        });
    }

    fn render_auth_section(&mut self, ui: &mut egui::Ui) {
        card_frame(ui, |ui| {
            ui.horizontal(|ui| {
                let arrow = if self.auth_section_open { "▼" } else { "▶" };
                if ui
                    .button(RichText::new(format!("{arrow} Account & Cookies")).strong())
                    .clicked()
                {
                    self.auth_section_open = !self.auth_section_open;
                }
                pill(
                    ui,
                    self.config.auth_method.label(),
                    Color32::from_rgb(76, 98, 140),
                );
                ui.label(
                    RichText::new(
                        "Required for private/age-restricted YouTube, TikTok, X, Instagram, Patreon",
                    )
                    .small()
                    .weak(),
                );
            });

            if !self.auth_section_open {
                return;
            }

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);

            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                for method in AuthMethod::ALL {
                    if ui
                        .radio_value(&mut self.config.auth_method, method, method.label())
                        .changed()
                    {
                        changed = true;
                    }
                }
            });

            ui.add_space(6.0);

            match self.config.auth_method {
                AuthMethod::ProjectCookiesFolder => {
                    ui.horizontal_wrapped(|ui| {
                        for slot in &self.cookie_slots {
                            let color = if slot.has_cookies {
                                Color32::from_rgb(34, 139, 87)
                            } else {
                                Color32::from_rgb(105, 110, 120)
                            };
                            let status = if slot.has_cookies { "Ready" } else { "Empty" };
                            pill(ui, &format!("{}: {status}", slot.filename), color)
                                .on_hover_text(format!("{} — {}", slot.platform, slot.path.display()));
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.small_button("Open cookies/ folder").clicked() {
                            let dir = ensure_cookies_folder();
                            let _ = open::that(dir);
                        }
                        if ui.small_button("Refresh Status").clicked() {
                            self.cookie_slots = scan_cookie_slots();
                        }
                        ui.label(
                            RichText::new(
                                "Auto-picks youtube.txt, x.txt, tiktok.txt, instagram.txt, or patreon.txt based on URL.",
                            )
                            .small()
                            .weak(),
                        );
                    });
                }
                AuthMethod::BrowserCookies => {
                    ui.horizontal(|ui| {
                        ui.label("Browser:");
                        egui::ComboBox::from_id_salt("browser_choice")
                            .selected_text(self.config.browser.label())
                            .show_ui(ui, |ui| {
                                for b in BrowserChoice::ALL {
                                    if ui
                                        .selectable_value(&mut self.config.browser, b, b.label())
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                        ui.label(
                            RichText::new(
                                "Reads cookies directly via --cookies-from-browser (close browser if locked on Windows).",
                            )
                            .small()
                            .weak(),
                        );
                    });
                }
                AuthMethod::CustomCookiesFile => {
                    ui.horizontal(|ui| {
                        ui.label("Cookies File:");
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.config.custom_cookies_path)
                                    .hint_text("Path to Netscape cookies.txt")
                                    .desired_width(ui.available_width() - 180.0),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                        if ui.button("Browse...").clicked() {
                            if let Some(file) = rfd::FileDialog::new()
                                .add_filter("Cookie files", &["txt", "cookies"])
                                .pick_file()
                            {
                                self.config.custom_cookies_path =
                                    file.to_string_lossy().to_string();
                                changed = true;
                            }
                        }
                    });
                }
                AuthMethod::UsernamePassword => {
                    ui.label(
                        RichText::new(
                            "Note: Most modern platforms require Cookies instead of username/password due to 2FA/CAPTCHA.",
                        )
                        .small()
                        .color(Color32::from_rgb(215, 165, 65)),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("Username:");
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.config.saved_username)
                                    .hint_text("Account username or email")
                                    .desired_width(210.0),
                            )
                            .changed()
                        {
                            changed = true;
                        }

                        ui.label("Password:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.password_input)
                                .password(!self.show_password)
                                .hint_text("Password (never saved in plain text)")
                                .desired_width(210.0),
                        );

                        if ui
                            .small_button(if self.show_password { "Hide" } else { "Show" })
                            .clicked()
                        {
                            self.show_password = !self.show_password;
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(
                                &mut self.config.remember_password,
                                "Save password in OS Keyring (Windows Credential Manager)",
                            )
                            .changed()
                        {
                            changed = true;
                            if self.config.remember_password {
                                if !self.config.saved_username.trim().is_empty()
                                    && !self.password_input.is_empty()
                                {
                                    let _ = keyring_save_password(
                                        &self.config.saved_username,
                                        &self.password_input,
                                    );
                                }
                            } else {
                                let _ = keyring_delete_password(&self.config.saved_username);
                            }
                        }

                        if ui.small_button("Clear Saved").clicked() {
                            let _ = keyring_delete_password(&self.config.saved_username);
                            self.password_input.clear();
                            self.config.remember_password = false;
                            changed = true;
                        }
                    });
                }
                AuthMethod::None => {
                    ui.label(
                        RichText::new(
                            "No authentication will be passed to yt-dlp (works for most public media).",
                        )
                        .small()
                        .weak(),
                    );
                }
            }

            if changed {
                self.save_config_silently();
            }
        });
    }

    fn render_footer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        card_frame(ui, |ui| {
            if let Some((kind, msg)) = &self.status_banner {
                let (bg, fg) = match kind {
                    BannerKind::Info => (
                        Color32::from_rgba_unmultiplied(56, 110, 196, 40),
                        Color32::from_rgb(130, 185, 255),
                    ),
                    BannerKind::Success => (
                        Color32::from_rgba_unmultiplied(34, 139, 87, 45),
                        Color32::from_rgb(110, 225, 160),
                    ),
                    BannerKind::Error => (
                        Color32::from_rgba_unmultiplied(195, 55, 55, 45),
                        Color32::from_rgb(255, 135, 135),
                    ),
                };
                egui::Frame::none()
                    .fill(bg)
                    .rounding(Rounding::same(6.0))
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(msg).color(fg));
                    });
                ui.add_space(6.0);
            }

            ui.horizontal(|ui| {
                if self.downloading {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Cancel").strong().color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(190, 50, 50))
                            .min_size(Vec2::new(115.0, 32.0)),
                        )
                        .clicked()
                    {
                        if let Some(flag) = &self.cancel_flag {
                            flag.store(true, Ordering::Relaxed);
                        }
                    }
                } else {
                    let (has_input, btn_label) = match self.config.input_mode {
                        InputMode::Single => {
                            (!self.url_input.trim().is_empty(), "Download".to_string())
                        }
                        InputMode::Batch => {
                            let count = parse_batch_urls(&self.batch_input).len();
                            let label = if count > 0 {
                                format!("Download Batch ({count})")
                            } else {
                                "Download Batch".to_string()
                            };
                            (count > 0, label)
                        }
                    };

                    let can_download =
                        has_input && self.tools.ytdlp_path.is_some() && !self.fetching_info;
                    if ui
                        .add_enabled(
                            can_download,
                            egui::Button::new(
                                RichText::new(btn_label)
                                    .strong()
                                    .size(14.5)
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(38, 128, 225))
                            .min_size(Vec2::new(150.0, 32.0)),
                        )
                        .clicked()
                    {
                        self.trigger_download(ctx.clone());
                    }
                }

                ui.add_space(8.0);

                let progress_fraction = (self.progress.percent / 100.0).clamp(0.0, 1.0);
                let bar_text = if self.progress.status.is_empty() {
                    "Ready".to_string()
                } else {
                    self.progress.status.clone()
                };
                ui.add(
                    egui::ProgressBar::new(progress_fraction)
                        .text(bar_text)
                        .animate(self.downloading && self.progress.percent < 100.0)
                        .desired_height(26.0),
                );
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let logs_label = if self.show_logs {
                    format!("Hide Logs ({}) ▲", self.logs.len())
                } else {
                    format!("Show Logs ({}) ▼", self.logs.len())
                };
                if ui.small_button(logs_label).clicked() {
                    self.show_logs = !self.show_logs;
                }
                if !self.logs.is_empty() && ui.small_button("Clear Logs").clicked() {
                    self.logs.clear();
                }
            });

            if self.show_logs {
                ui.add_space(4.0);
                egui::Frame::none()
                    .fill(ui.visuals().extreme_bg_color)
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::same(8.0))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("download_logs")
                            .max_height(140.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                if self.logs.is_empty() {
                                    ui.label(RichText::new("No logs yet.").weak().monospace());
                                } else {
                                    for line in &self.logs {
                                        ui.label(RichText::new(line).monospace().size(11.5));
                                    }
                                }
                            });
                    });
            }
        });
    }
}

impl eframe::App for YtdlpApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_events(ctx);

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

                self.render_header(ui, ctx);
                ui.separator();
                self.render_url_bar(ui, ctx);
                self.render_preview(ui);
                self.render_output_folder(ui);
                self.render_settings(ui);
                self.render_auth_section(ui);
                self.render_footer(ui, ctx);
            });
        });
    }
}

fn configure_fallback_fonts(ctx: &egui::Context) {
    let candidates: &[&str] = if cfg!(windows) {
        &[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
            r"C:\Windows\Fonts\tahoma.ttf",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]
    };

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "system_fallback".to_owned(),
                egui::FontData::from_owned(bytes),
            );
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.push("system_fallback".to_owned());
            }
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                family.push("system_fallback".to_owned());
            }
            ctx.set_fonts(fonts);
            break;
        }
    }
}

fn apply_theme(ctx: &egui::Context, dark: bool) {
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.window_rounding = Rounding::same(8.0);
    visuals.widgets.noninteractive.rounding = Rounding::same(6.0);
    visuals.widgets.inactive.rounding = Rounding::same(6.0);
    visuals.widgets.hovered.rounding = Rounding::same(6.0);
    visuals.widgets.active.rounding = Rounding::same(6.0);
    ctx.set_visuals(visuals);
}

fn card_frame(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let bg = ui.visuals().faint_bg_color;
    let stroke = Stroke::new(
        1.0_f32,
        ui.visuals().widgets.noninteractive.bg_stroke.color,
    );
    egui::Frame::none()
        .fill(bg)
        .stroke(stroke)
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

fn pill(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    egui::Frame::none()
        .fill(color)
        .rounding(Rounding::same(10.0))
        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(Color32::WHITE).small().strong());
        })
        .response
}

fn fit_aspect(src: Vec2, max_box: Vec2) -> Vec2 {
    if src.x <= 0.0 || src.y <= 0.0 {
        return max_box;
    }
    let scale = (max_box.x / src.x).min(max_box.y / src.y);
    Vec2::new(src.x * scale, src.y * scale)
}

fn first_meaningful_line(text: &str) -> String {
    text.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or(text)
        .trim()
        .to_string()
}
