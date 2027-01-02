//! Native desktop GUI (egui/eframe).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use eframe::egui::{
    self, Align, FontFamily, Key, Layout, Margin, Modifiers, RichText, Sense, Stroke, StrokeKind,
    TextStyle, TextWrapMode, Ui,
};

use crate::engine::{self, ConversionResult, Job, ProgressFn, Status};
use crate::presets::{Options, PresetStore};
use crate::theme::{self, Palette};
use crate::{matrix, probe, system};

#[derive(Clone)]
struct FileEntry {
    path: PathBuf,
    category: Option<&'static str>,
    size: Option<u64>,
}

#[derive(Default, Clone)]
struct AutoHints {
    audio_source_bps: Option<f64>,
    audio_kbps: Option<u32>,
    video_crf: Option<u32>,
    image_quality: Option<u32>,
    video_shape: Option<probe::VideoShape>,
    video_has_audio: Option<bool>,
    video_audio_kbps: Option<u32>,
}

enum WorkerMsg {
    Progress(f64, String),
    Done(Vec<ConversionResult>),
}

struct PendingDialog {
    title: String,
    text: String,
    level: rfd::MessageLevel,
}

struct RunSummary {
    converted: usize,
    skipped: usize,
    failed: usize,
    cancelled: bool,
    report: String,
    folder: Option<PathBuf>,
}

struct ConverterApp {
    ctx: egui::Context,
    store: PresetStore,
    files: Vec<FileEntry>,
    selected: usize,
    focus_row: Option<PathBuf>,
    output_dir: Option<PathBuf>,

    targets: Vec<String>,
    target_cats: BTreeMap<String, Vec<&'static str>>,
    target: String,

    preset_index: usize,

    audio_bitrate: Option<u32>,
    sample_rate: Option<u32>,
    audio_max_size: String,

    rate_control_cbr: bool,
    crf_auto: bool,
    crf: u32,
    vbitrate: u32,
    preset: String,
    video_width: String,
    video_height: String,
    video_fps: String,
    video_audio_bitrate: Option<u32>,
    video_sample_rate: Option<u32>,
    video_max_size: String,

    quality_auto: bool,
    quality: u32,
    scale: u32,
    image_max_size: String,

    doc_max_size: String,

    info_cache: HashMap<PathBuf, String>,
    info_pending: HashSet<PathBuf>,
    info_tx: Sender<(PathBuf, String)>,
    info_rx: Receiver<(PathBuf, String)>,
    auto_hints: AutoHints,

    busy: bool,
    progress: f32,
    status: String,
    last_run: Option<RunSummary>,
    cancel: Arc<AtomicBool>,
    receiver: Option<Receiver<WorkerMsg>>,
    dialog: Option<PendingDialog>,
    dialog_painted: bool,
}

impl ConverterApp {
    fn new(cc: &eframe::CreationContext<'_>, paths: Vec<PathBuf>) -> Self {
        theme::install(&cc.egui_ctx);
        cc.egui_ctx.set_theme(egui::ThemePreference::System);
        let (info_tx, info_rx) = mpsc::channel();
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            store: PresetStore::load(),
            files: Vec::new(),
            selected: 0,
            focus_row: None,
            output_dir: None,
            targets: Vec::new(),
            target_cats: BTreeMap::new(),
            target: String::new(),
            preset_index: 0,
            audio_bitrate: None,
            sample_rate: None,
            audio_max_size: String::new(),
            rate_control_cbr: false,
            crf_auto: true,
            crf: 23,
            vbitrate: 2000,
            preset: "medium".into(),
            video_width: String::new(),
            video_height: String::new(),
            video_fps: String::new(),
            video_audio_bitrate: None,
            video_sample_rate: None,
            video_max_size: String::new(),
            quality_auto: true,
            quality: 92,
            scale: 100,
            image_max_size: String::new(),
            doc_max_size: String::new(),
            info_cache: HashMap::new(),
            info_pending: HashSet::new(),
            info_tx,
            info_rx,
            auto_hints: AutoHints::default(),
            busy: false,
            progress: 0.0,
            status: String::new(),
            last_run: None,
            cancel: Arc::new(AtomicBool::new(false)),
            receiver: None,
            dialog: None,
            dialog_painted: false,
        };
        if !paths.is_empty() {
            app.add_files(paths);
        }
        app
    }

    // ------------------------------------------------------------- files

    fn add_files(&mut self, paths: Vec<PathBuf>) {
        let already_selected = self.selected;
        let mut added = 0;
        for path in paths {
            let path = std::path::absolute(&path).unwrap_or(path);
            if !path.is_file() || self.files.iter().any(|entry| entry.path == path) {
                continue;
            }
            let category = matrix::detect_category(&path);
            let size = std::fs::metadata(&path).ok().map(|meta| meta.len());
            self.files.push(FileEntry {
                path,
                category,
                size,
            });
            added += 1;
        }
        if added == 0 {
            return;
        }
        if self.files.len() == added {
            self.selected = 0;
        } else {
            self.selected = already_selected.min(self.files.len() - 1);
        }
        self.rebuild_targets();
        self.refresh_info();
    }

    fn remove_selected(&mut self) {
        if self.selected < self.files.len() {
            self.files.remove(self.selected);
        }
        if self.files.is_empty() {
            self.selected = 0;
        } else {
            self.selected = self.selected.min(self.files.len() - 1);
        }
        self.focus_row = self.selected_entry().map(|entry| entry.path.clone());
        self.rebuild_targets();
        self.refresh_info();
    }

    fn clear_files(&mut self) {
        self.files.clear();
        self.selected = 0;
        self.targets.clear();
        self.target_cats.clear();
        self.target.clear();
        self.auto_hints = AutoHints::default();
    }

    fn pick_files(&mut self) {
        if let Some(paths) = rfd::FileDialog::new()
            .set_title("Select files to convert")
            .set_directory(dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")))
            .pick_files()
        {
            self.add_files(paths);
        }
    }

    fn choose_output_dir(&self, title: &str) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if let Some(directory) = self
            .output_dir
            .as_ref()
            .filter(|directory| directory.is_dir())
            .cloned()
            .or_else(dirs::download_dir)
            .or_else(dirs::home_dir)
        {
            dialog = dialog.set_directory(directory);
        }
        dialog.pick_folder()
    }

    fn pick_output_dir(&mut self) {
        if let Some(directory) = self.choose_output_dir("Choose output folder") {
            self.output_dir = Some(directory);
        }
    }

    fn start_one_time(&mut self) {
        if let Some(directory) = self.choose_output_dir("Convert to folder") {
            self.start_with_outdir(Some(directory));
        }
    }

    fn selected_entry(&self) -> Option<&FileEntry> {
        self.files.get(self.selected)
    }

    fn first_source_for_target(&self) -> Option<&Path> {
        if self.target.is_empty() {
            return self.selected_entry().map(|entry| entry.path.as_path());
        }
        if let Some(entry) = self.selected_entry() {
            if entry
                .category
                .map(|category| matrix::allows_target(category, &self.target))
                .unwrap_or(false)
            {
                return Some(entry.path.as_path());
            }
        }
        self.files
            .iter()
            .find(|entry| {
                entry
                    .category
                    .map(|category| matrix::allows_target(category, &self.target))
                    .unwrap_or(false)
            })
            .map(|entry| entry.path.as_path())
            .or_else(|| self.selected_entry().map(|entry| entry.path.as_path()))
    }

    fn convertible_count(&self) -> usize {
        self.files
            .iter()
            .filter(|entry| {
                entry
                    .category
                    .map(|category| matrix::allows_target(category, &self.target))
                    .unwrap_or(false)
            })
            .count()
    }

    fn refresh_info(&mut self) {
        if let Some(path) = self.selected_entry().map(|entry| entry.path.clone()) {
            self.request_info(path);
        }
        self.refresh_auto_hints();
    }

    /// mediainfo can take a second on large videos, so it runs off the UI thread.
    fn request_info(&mut self, path: PathBuf) {
        if self.info_cache.contains_key(&path) || !self.info_pending.insert(path.clone()) {
            return;
        }
        let sender = self.info_tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let text = engine::media_info_text(&path);
            let _ = sender.send((path, text));
            ctx.request_repaint();
        });
    }

    fn poll_info(&mut self) {
        while let Ok((path, text)) = self.info_rx.try_recv() {
            self.info_pending.remove(&path);
            self.info_cache.insert(path, text);
        }
    }

    fn refresh_auto_hints(&mut self) {
        let source = self.first_source_for_target().map(Path::to_path_buf);
        self.auto_hints = AutoHints::default();
        let Some(path) = source else {
            return;
        };
        match self
            .option_category(&self.target)
            .to_ascii_lowercase()
            .as_str()
        {
            "audio" => {
                self.auto_hints.audio_source_bps = probe::audio_bitrate_bps(&path);
                self.auto_hints.audio_kbps = engine::auto_bitrate_kbps(&path);
            }
            "video" => {
                self.auto_hints.video_crf = Some(engine::auto_crf(&path));
                self.auto_hints.video_shape = probe::video_shape(&path);
                self.auto_hints.video_has_audio = probe::probe_streams(&path).1;
                self.auto_hints.video_audio_kbps =
                    Some(engine::default_video_audio_kbps(&path, &self.target));
            }
            "image" => {
                self.auto_hints.image_quality = Some(engine::auto_quality(&path));
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ targets

    fn option_category(&self, fmt: &str) -> String {
        let category = matrix::output_category(fmt).unwrap_or("");
        if category == "Document"
            && self
                .target_cats
                .get(fmt)
                .map(|categories| categories.contains(&"Image"))
                .unwrap_or(false)
        {
            return "Image".into();
        }
        category.to_string()
    }

    fn rebuild_targets(&mut self) {
        let mut order: Vec<String> = Vec::new();
        let mut categories: BTreeMap<String, Vec<&'static str>> = BTreeMap::new();
        for entry in &self.files {
            let Some(category) = entry.category else {
                continue;
            };
            for format in matrix::targets_for(category) {
                if !order.contains(&format) {
                    order.push(format.clone());
                }
                let list = categories.entry(format).or_default();
                if !list.contains(&category) {
                    list.push(category);
                }
            }
        }
        self.targets = order;
        self.target_cats = categories;

        let previous = self.target.clone();
        if let Some(primary) = self.files.iter().find_map(|entry| entry.category) {
            let mut chosen = self.store.default_format(primary).unwrap_or_default();
            if !self.targets.contains(&chosen) {
                chosen = self.targets.first().cloned().unwrap_or_default();
            }
            if self.targets.contains(&previous) {
                chosen = previous;
            }
            self.target = chosen;
            self.preset_index = 0;
            self.apply_defaults();
        } else {
            self.target.clear();
        }
        self.refresh_auto_hints();
    }

    fn apply_defaults(&mut self) {
        let category = self.option_category(&self.target).to_ascii_lowercase();
        let defaults = self.store.defaults_for(&category);
        self.audio_max_size = max_size_text(&defaults);
        self.video_max_size = max_size_text(&defaults);
        self.image_max_size = max_size_text(&defaults);
        self.doc_max_size = max_size_text(&defaults);

        match category.as_str() {
            "audio" => {
                self.audio_bitrate = defaults.bitrate;
                self.sample_rate = defaults.sample_rate;
            }
            "video" => {
                self.crf_auto = defaults.crf.is_none();
                self.crf = defaults.crf.unwrap_or(23).clamp(0, 51);
                self.rate_control_cbr = defaults.vbitrate.is_some();
                self.vbitrate = defaults.vbitrate.unwrap_or(2000).max(50);
                self.apply_video_settings(&defaults);
                self.preset = defaults.preset.unwrap_or_else(|| "medium".into());
            }
            "image" => {
                self.quality_auto = defaults.quality.is_none();
                self.quality = defaults.quality.unwrap_or(92).clamp(1, 100);
                self.scale = defaults.scale.unwrap_or(100).clamp(25, 100);
            }
            _ => {}
        }
    }

    fn apply_video_settings(&mut self, options: &Options) {
        let text = |value: Option<u32>| value.map(|value| value.to_string()).unwrap_or_default();
        self.video_width = text(options.width);
        self.video_height = text(options.height);
        self.video_fps = options.fps.map(engine::format_number).unwrap_or_default();
        self.video_audio_bitrate = options.bitrate;
        self.video_sample_rate = options.sample_rate;
    }

    fn apply_preset(&mut self, index: usize) {
        if index == 0 {
            self.apply_defaults();
            self.refresh_auto_hints();
            return;
        }
        let Some(preset) = self.store.presets().get(index - 1).cloned() else {
            return;
        };
        if self.targets.iter().any(|format| format == &preset.format) {
            self.target = preset.format.clone();
        }
        self.apply_defaults();
        let category = preset.category.to_ascii_lowercase();
        let options = &preset.options;
        match category.as_str() {
            "audio" => {
                self.audio_bitrate = options.bitrate;
                self.sample_rate = options.sample_rate;
                self.audio_max_size = max_size_text(options);
            }
            "video" => {
                self.crf_auto = options.crf.is_none();
                self.crf = options.crf.unwrap_or(23).clamp(0, 51);
                self.rate_control_cbr = options.vbitrate.is_some();
                self.vbitrate = options.vbitrate.unwrap_or(2000).max(50);
                if let Some(name) = &options.preset {
                    self.preset = name.clone();
                }
                self.apply_video_settings(options);
                self.video_max_size = max_size_text(options);
            }
            "image" => {
                self.quality_auto = options.quality.is_none();
                self.quality = options.quality.unwrap_or(92).clamp(1, 100);
                self.scale = options.scale.unwrap_or(100).clamp(25, 100);
                self.image_max_size = max_size_text(options);
            }
            "document" => {
                self.doc_max_size = max_size_text(options);
            }
            _ => {}
        }
        self.preset_index = index;
        self.refresh_auto_hints();
    }

    // ------------------------------------------------------------ options

    fn max_size_field(&self) -> Option<&str> {
        match self
            .option_category(&self.target)
            .to_ascii_lowercase()
            .as_str()
        {
            "audio" => Some(&self.audio_max_size),
            "video" => Some(&self.video_max_size),
            "image" => Some(&self.image_max_size),
            "document" => Some(&self.doc_max_size),
            _ => None,
        }
    }

    fn max_size_invalid(&self) -> bool {
        self.max_size_field()
            .map(|text| !text.trim().is_empty() && parse_max_size(text).is_none())
            .unwrap_or(false)
    }

    /// What has to be corrected before converting, if anything.
    fn invalid_setting(&self) -> Option<&'static str> {
        if self.max_size_invalid() {
            return Some("Fix the max file size to continue.");
        }
        if self.option_category(&self.target) == "Video" {
            if parse_pixels(&self.video_width, engine::MAX_VIDEO_WIDTH).is_err()
                || parse_pixels(&self.video_height, engine::MAX_VIDEO_HEIGHT).is_err()
            {
                return Some("Fix the video size to continue.");
            }
            if parse_fps(&self.video_fps).is_err() {
                return Some("Fix the frame rate to continue.");
            }
        }
        None
    }

    fn can_convert(&self) -> bool {
        !self.busy
            && !self.target.is_empty()
            && self.convertible_count() > 0
            && self.invalid_setting().is_none()
    }

    fn collect_options(&self) -> Options {
        let category = self.option_category(&self.target).to_ascii_lowercase();
        let mut options = Options::default();
        match category.as_str() {
            "audio" => {
                options.bitrate = self.audio_bitrate;
                options.sample_rate = self.sample_rate;
                options.max_size = parse_max_size(&self.audio_max_size);
            }
            "video" => {
                options.preset = Some(self.preset.clone());
                if self.rate_control_cbr {
                    options.vbitrate = Some(self.vbitrate.max(50));
                } else if !self.crf_auto {
                    options.crf = Some(self.crf.min(51));
                }
                options.width = parse_pixels(&self.video_width, engine::MAX_VIDEO_WIDTH)
                    .ok()
                    .flatten();
                options.height = parse_pixels(&self.video_height, engine::MAX_VIDEO_HEIGHT)
                    .ok()
                    .flatten();
                options.fps = parse_fps(&self.video_fps).ok().flatten();
                if self.target != "gif" {
                    options.bitrate = self.video_audio_bitrate;
                    options.sample_rate = self.video_sample_rate;
                }
                options.max_size = parse_max_size(&self.video_max_size);
            }
            "image" => {
                options.scale = Some(self.scale.clamp(25, 100));
                if !self.quality_auto {
                    options.quality = Some(self.quality.clamp(1, 100));
                }
                options.max_size = parse_max_size(&self.image_max_size);
            }
            "document" => {
                options.max_size = parse_max_size(&self.doc_max_size);
            }
            _ => {}
        }
        options
    }

    // ------------------------------------------------------------- actions

    fn start(&mut self) {
        self.start_with_outdir(None);
    }

    fn start_with_outdir(&mut self, one_time_outdir: Option<PathBuf>) {
        if self.target.is_empty() {
            self.dialog = Some(PendingDialog {
                title: "File Converter".into(),
                text: "No convertible files. Add audio, video, image or office files.".into(),
                level: rfd::MessageLevel::Info,
            });
            return;
        }
        if self.invalid_setting().is_some() {
            return;
        }

        let outdir = one_time_outdir.or_else(|| self.output_dir.clone());
        if let Some(directory) = &outdir {
            if !directory.is_dir() {
                self.dialog = Some(PendingDialog {
                    title: "File Converter".into(),
                    text: format!(
                        "The output folder no longer exists:\n{}",
                        directory.display()
                    ),
                    level: rfd::MessageLevel::Warning,
                });
                return;
            }
        }

        let target = self.target.clone();
        let options = self.collect_options();
        let mut jobs = Vec::new();
        let mut skipped = Vec::new();
        for entry in &self.files {
            let name = file_name(&entry.path);
            match entry.category {
                None => skipped.push(format!("{name}: unsupported input format")),
                Some(category) if !matrix::allows_target(category, &target) => {
                    skipped.push(format!("{name}: not convertible to {target}"));
                }
                Some(category) => jobs.push(Job {
                    source: entry.path.clone(),
                    target: target.clone(),
                    category: category.to_string(),
                    options: options.clone(),
                    outdir: outdir.clone(),
                }),
            }
        }

        if jobs.is_empty() {
            self.dialog = Some(PendingDialog {
                title: "File Converter".into(),
                text: format!(
                    "No files can be converted to {target}.\n\n{}",
                    skipped.join("\n")
                ),
                level: rfd::MessageLevel::Warning,
            });
            return;
        }

        let missing = engine::dependency_report(&jobs);
        if !missing.is_empty() {
            self.dialog = Some(PendingDialog {
                title: "Missing dependencies".into(),
                text: format!(
                    "These packages are required for the selected conversion:\n\n{}\n\nInstall them with:\n  {}",
                    missing
                        .iter()
                        .map(|package| format!("  - {package}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    system::INSTALL_HINT
                ),
                level: rfd::MessageLevel::Warning,
            });
            return;
        }

        self.busy = true;
        self.progress = 0.0;
        self.status = "Starting…".into();
        self.last_run = None;
        self.cancel.store(false, Ordering::SeqCst);

        let (sender, receiver) = mpsc::channel();
        let progress_sender = sender.clone();
        let cancel = Arc::clone(&self.cancel);
        let ctx = self.ctx.clone();
        let progress: Arc<ProgressFn> = Arc::new(move |pct, message| {
            let _ = progress_sender.send(WorkerMsg::Progress(pct, message));
            ctx.request_repaint();
        });
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let results = engine::run_batch(jobs, cancel, progress, 2);
            let _ = sender.send(WorkerMsg::Done(results));
            ctx.request_repaint();
        });
        self.receiver = Some(receiver);
    }

    fn stop(&mut self) {
        if self.busy {
            self.cancel.store(true, Ordering::SeqCst);
            self.status = "Cancelling…".into();
        }
    }

    fn poll_worker(&mut self, ctx: &egui::Context) {
        let mut messages = Vec::new();
        if let Some(receiver) = &self.receiver {
            loop {
                match receiver.try_recv() {
                    Ok(message) => messages.push(message),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => break,
                }
            }
        }
        let mut finished = None;
        for message in messages {
            match message {
                WorkerMsg::Progress(pct, text) => {
                    self.progress = pct as f32;
                    if !self.cancel.load(Ordering::SeqCst) {
                        self.status = strip_percent(&text).to_string();
                    }
                }
                WorkerMsg::Done(results) => finished = Some(results),
            }
        }
        if let Some(results) = finished {
            self.receiver = None;
            self.finish(results);
        }
        if self.busy {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn finish(&mut self, results: Vec<ConversionResult>) {
        self.busy = false;
        self.progress = 100.0;
        self.status.clear();

        let mut ok = Vec::new();
        let mut skipped = Vec::new();
        let mut failed = Vec::new();
        let mut folders: Vec<PathBuf> = Vec::new();
        for result in results {
            let source = file_name(&result.job.source);
            match result.status {
                Status::Ok => {
                    let output = result.output.as_deref().map(file_name).unwrap_or_default();
                    if let Some(parent) = result.output.as_deref().and_then(Path::parent) {
                        if !folders.iter().any(|folder| folder == parent) {
                            folders.push(parent.to_path_buf());
                        }
                    }
                    ok.push(format!(
                        "{source} -> {output}{}",
                        engine::quality_note(&result.job)
                    ));
                }
                Status::Skipped => skipped.push(format!("{source}: {}", result.message)),
                Status::Cancelled => failed.push(format!("{source}: cancelled")),
                Status::Error => failed.push(format!("{source}: {}", short_error(&result.message))),
            }
        }

        let mut lines = Vec::new();
        if !ok.is_empty() {
            lines.push(format!("Converted ({}):", ok.len()));
            lines.extend(ok.iter().map(|line| format!("  - {line}")));
        }
        if !skipped.is_empty() {
            lines.push(format!("Skipped ({}):", skipped.len()));
            lines.extend(skipped.iter().map(|line| format!("  - {line}")));
        }
        if !failed.is_empty() {
            lines.push(format!("Failed ({}):", failed.len()));
            lines.extend(failed.iter().map(|line| format!("  - {line}")));
        }
        if lines.is_empty() {
            lines.push("Nothing was converted.".into());
        }

        let cancelled = self.cancel.load(Ordering::SeqCst);
        let summary = RunSummary {
            converted: ok.len(),
            skipped: skipped.len(),
            failed: failed.len(),
            cancelled,
            report: lines.join("\n"),
            folder: folders.into_iter().next(),
        };
        // A clean run is reported in the window; problems also get a dialog
        // so they are not missed.
        if !cancelled && (summary.failed > 0 || summary.skipped > 0) {
            self.show_report(&summary);
        }
        self.last_run = Some(summary);
    }

    fn show_report(&mut self, summary: &RunSummary) {
        self.dialog = Some(PendingDialog {
            title: "File Converter - report".into(),
            text: summary.report.clone(),
            level: if summary.failed > 0 {
                rfd::MessageLevel::Warning
            } else {
                rfd::MessageLevel::Info
            },
        });
    }

    fn open_folder(&mut self, folder: PathBuf) {
        match system::open_folder(&folder) {
            Ok(mut child) => {
                thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(error) => {
                self.dialog = Some(PendingDialog {
                    title: "File Converter".into(),
                    text: format!("Could not open {}:\n{error}", folder.display()),
                    level: rfd::MessageLevel::Warning,
                });
            }
        }
    }

    // ------------------------------------------------------------------ UI

    fn show_files(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("files_panel")
            .resizable(true)
            .default_height(220.0)
            .min_height(130.0)
            .frame(panel_frame(ctx))
            .show(ctx, |ui| {
                let palette = theme::palette(ui.visuals());
                ui.horizontal(|ui| {
                    ui.heading("Files");
                    if !self.files.is_empty() {
                        ui.label(RichText::new(self.files_summary()).color(palette.muted));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let has_files = !self.files.is_empty();
                        if ui
                            .add_enabled(!self.busy && has_files, egui::Button::new("Clear"))
                            .on_hover_text("Remove every file from the list")
                            .clicked()
                        {
                            self.clear_files();
                        }
                        if ui
                            .add_enabled(!self.busy && has_files, egui::Button::new("Remove"))
                            .on_hover_text("Remove the selected file (Delete)")
                            .clicked()
                        {
                            self.remove_selected();
                        }
                        if ui
                            .add_enabled(!self.busy, egui::Button::new("Add files…"))
                            .on_hover_text("Ctrl+O")
                            .clicked()
                        {
                            self.pick_files();
                        }
                    });
                });
                ui.add_space(4.0);
                well_frame(&palette).show(ui, |ui| {
                    if self.files.is_empty() {
                        self.empty_drop_zone(ui, &palette);
                    } else {
                        self.file_rows(ui, &palette);
                    }
                });
            });
    }

    fn files_summary(&self) -> String {
        let total: u64 = self.files.iter().filter_map(|entry| entry.size).sum();
        format!(
            "{}, {}",
            plural(self.files.len(), "file", "files"),
            format_size(total)
        )
    }

    fn empty_drop_zone(&mut self, ui: &mut Ui, palette: &Palette) {
        let rect = ui.available_rect_before_wrap();
        let response = ui
            .allocate_rect(rect, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, !self.busy, "Add files")
        });
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 4, palette.row_hover);
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect.shrink(1.0),
                4,
                ui.visuals().widgets.active.bg_stroke,
                StrokeKind::Inside,
            );
        }

        let wrap = (rect.width() - 32.0).max(80.0);
        let title = egui::WidgetText::from(
            RichText::new("Drop files here")
                .color(palette.text)
                .family(FontFamily::Name(theme::BOLD.into())),
        )
        .into_galley(ui, Some(TextWrapMode::Wrap), wrap, TextStyle::Body);
        let detail = egui::WidgetText::from(
            RichText::new(
                "or click to browse. Audio, video, images, PDF and Office documents are supported.",
            )
            .color(palette.muted),
        )
        .into_galley(ui, Some(TextWrapMode::Wrap), wrap, TextStyle::Body);
        let gap = 4.0;
        let top = rect.center().y - (title.size().y + gap + detail.size().y) / 2.0;
        let title_pos = egui::pos2(rect.center().x - title.size().x / 2.0, top);
        let detail_pos = egui::pos2(
            rect.center().x - detail.size().x / 2.0,
            top + title.size().y + gap,
        );
        painter.galley(title_pos, title, palette.text);
        painter.galley(detail_pos, detail, palette.muted);

        if response.clicked() && !self.busy {
            self.pick_files();
        }
    }

    fn file_rows(&mut self, ui: &mut Ui, palette: &Palette) {
        let mut select = None;
        let mut remove = false;
        let focus_row = self.focus_row.take();
        let last = self.files.len().saturating_sub(1);
        egui::ScrollArea::vertical()
            .id_salt("files_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for (index, entry) in self.files.iter().enumerate() {
                    let response =
                        file_row(ui, entry, index == self.selected, &self.target, palette);
                    if focus_row.as_ref() == Some(&entry.path) {
                        response.request_focus();
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        select = Some(index);
                        // So arrow keys and Delete work after a mouse click.
                        response.request_focus();
                    }
                    if !response.has_focus() {
                        continue;
                    }
                    // The list handles Up/Down itself instead of egui's
                    // spatial focus movement, so the selection moves too.
                    ui.memory_mut(|memory| {
                        memory.set_focus_lock_filter(
                            response.id,
                            egui::EventFilter {
                                vertical_arrows: true,
                                ..Default::default()
                            },
                        )
                    });
                    let (up, down, delete) = ui.input(|input| {
                        (
                            input.key_pressed(Key::ArrowUp),
                            input.key_pressed(Key::ArrowDown),
                            input.key_pressed(Key::Delete),
                        )
                    });
                    if up {
                        select = Some(index.saturating_sub(1));
                    } else if down {
                        select = Some((index + 1).min(last));
                    } else if delete {
                        select = Some(index);
                        remove = true;
                    }
                }
            });
        if let Some(index) = select {
            if index != self.selected {
                self.selected = index;
                self.focus_row = Some(self.files[index].path.clone());
                self.refresh_info();
            }
        }
        if remove && !self.busy {
            self.remove_selected();
        }
    }

    fn show_options(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("options_panel")
            .resizable(false)
            .frame(panel_frame(ctx))
            .show(ctx, |ui| {
                let palette = theme::palette(ui.visuals());
                ui.heading("Output");
                ui.add_space(2.0);
                if self.targets.is_empty() {
                    ui.label(
                        RichText::new("Add a file to choose what to convert it to.")
                            .color(palette.muted),
                    );
                    return;
                }
                // Scrolls in a short window instead of covering the footer.
                let footer = egui::containers::panel::PanelState::load(
                    ui.ctx(),
                    egui::Id::new("footer_panel"),
                )
                .map_or(110.0, |state| state.rect.height());
                let room = ui.ctx().screen_rect().bottom() - ui.cursor().top() - footer - 110.0;
                // A bar that only shows on hover would hide that there is more.
                ui.spacing_mut().scroll = egui::style::ScrollStyle {
                    bar_width: 6.0,
                    ..egui::style::ScrollStyle::solid()
                };
                egui::ScrollArea::vertical()
                    .id_salt("options_scroll")
                    .max_height(room.max(80.0))
                    .show(ui, |ui| {
                        ui.add_enabled_ui(!self.busy, |ui| {
                            egui::Grid::new("options_grid")
                                .num_columns(2)
                                .spacing([18.0, 8.0])
                                .min_col_width(104.0)
                                .show(ui, |ui| self.options_rows(ui, &palette));
                        });
                        ui.set_min_width(ui.available_width());
                    });

                let hint = match self
                    .option_category(&self.target)
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "audio" => {
                        "Max file size works with lossy formats. FLAC and WAV are lossless, \
                         so they cannot be shrunk to fit."
                    }
                    "video" => {
                        "With a max file size, video and audio are encoded in two passes \
                         to fit under it without dropping frames."
                    }
                    "image" => "With a max file size, quality is lowered first, then the scale.",
                    "document" => {
                        "With a max file size, the PDF is recompressed with Ghostscript \
                         until it fits."
                    }
                    _ => "",
                };
                if !hint.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(hint).color(palette.muted));
                }
            });
    }

    fn options_rows(&mut self, ui: &mut Ui, palette: &Palette) {
        let targets = self.targets.clone();
        let mut target = self.target.clone();
        ui.label("Convert to");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("target_combo")
                .selected_text(target.to_ascii_uppercase())
                .width(140.0)
                .show_ui(ui, |ui| {
                    for format in &targets {
                        ui.selectable_value(
                            &mut target,
                            format.clone(),
                            format.to_ascii_uppercase(),
                        );
                    }
                });
            let convertible = self.convertible_count();
            if convertible < self.files.len() {
                ui.label(
                    RichText::new(format!(
                        "{} of {} can be converted",
                        convertible,
                        plural(self.files.len(), "file", "files")
                    ))
                    .color(palette.muted),
                );
            }
        });
        ui.end_row();
        if target != self.target && !target.is_empty() {
            self.target = target;
            self.preset_index = 0;
            self.apply_defaults();
            self.refresh_auto_hints();
        }

        let presets = self.store.presets().to_vec();
        let selected_name = presets
            .get(self.preset_index.wrapping_sub(1))
            .map(|preset| preset.name.clone())
            .unwrap_or_else(|| "Defaults".into());
        let mut preset_index = self.preset_index;
        ui.label("Preset");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("preset_combo")
                .selected_text(selected_name)
                .width(240.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut preset_index, 0, "Defaults");
                    for (index, preset) in presets.iter().enumerate() {
                        ui.selectable_value(&mut preset_index, index + 1, &preset.name);
                    }
                });
            if ui
                .button("Reload")
                .on_hover_text("Read ~/.config/file-converter/presets.json again")
                .clicked()
            {
                self.store.reload();
                self.preset_index = 0;
                preset_index = 0;
                self.rebuild_targets();
                if let Some(error) = self.store.error.clone() {
                    self.dialog = Some(PendingDialog {
                        title: "Presets".into(),
                        text: format!(
                            "Could not read presets.json:\n{error}\nUsing built-in defaults."
                        ),
                        level: rfd::MessageLevel::Warning,
                    });
                }
            }
        });
        ui.end_row();
        if preset_index != self.preset_index {
            self.preset_index = preset_index;
            self.apply_preset(preset_index);
        }

        let category = self.option_category(&self.target).to_ascii_lowercase();
        match category.as_str() {
            "audio" => self.audio_rows(ui, palette),
            "video" => self.video_rows(ui, palette),
            "image" => self.image_rows(ui, palette),
            "document" => max_size_row(ui, &mut self.doc_max_size, palette),
            _ => {}
        }
    }

    fn audio_rows(&mut self, ui: &mut Ui, palette: &Palette) {
        ui.label("Bitrate");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("bitrate_combo")
                .selected_text(match self.audio_bitrate {
                    None => "Match source".to_string(),
                    Some(rate) => format!("{rate} kbps"),
                })
                .width(140.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.audio_bitrate, None, "Match source");
                    for rate in engine::AUDIO_BITRATE_OPTIONS {
                        ui.selectable_value(
                            &mut self.audio_bitrate,
                            Some(*rate),
                            format!("{rate} kbps"),
                        );
                    }
                });
            if self.audio_bitrate.is_none() {
                let hint = match (self.auto_hints.audio_kbps, self.auto_hints.audio_source_bps) {
                    (Some(target), Some(source)) => {
                        format!("{target} kbps (source is {:.0} kbps)", source / 1000.0)
                    }
                    (Some(target), None) => format!("{target} kbps"),
                    _ => "192 kbps (source bitrate unknown)".into(),
                };
                ui.label(RichText::new(hint).color(palette.muted));
            }
        });
        ui.end_row();

        sample_rate_row(ui, &mut self.sample_rate, &self.target, palette);

        max_size_row(ui, &mut self.audio_max_size, palette);
    }

    fn video_rows(&mut self, ui: &mut Ui, palette: &Palette) {
        ui.label("Rate control");
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.rate_control_cbr, false, "Constant quality (CRF)");
            ui.radio_value(&mut self.rate_control_cbr, true, "Constant bitrate");
        });
        ui.end_row();

        if self.rate_control_cbr {
            ui.label("Video bitrate");
            ui.add(
                egui::DragValue::new(&mut self.vbitrate)
                    .range(50..=100_000)
                    .speed(10.0)
                    .suffix(" kbps"),
            );
            ui.end_row();
        } else {
            ui.label("Quality");
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.crf_auto, "Match source");
                if self.crf_auto {
                    let crf = self.auto_hints.video_crf.unwrap_or(23);
                    ui.label(RichText::new(format!("CRF {crf}")).color(palette.muted));
                } else {
                    ui.add(egui::Slider::new(&mut self.crf, 0..=51).text("CRF"))
                        .on_hover_text("Lower is higher quality and a bigger file. 23 is typical.");
                }
            });
            ui.end_row();
        }

        ui.label("Encoder speed");
        egui::ComboBox::from_id_salt("video_preset_combo")
            .selected_text(self.preset.clone())
            .width(140.0)
            .show_ui(ui, |ui| {
                for name in engine::VIDEO_PRESETS {
                    ui.selectable_value(&mut self.preset, (*name).to_string(), *name);
                }
            })
            .response
            .on_hover_text("Slower presets give smaller files at the same quality.");
        ui.end_row();

        self.video_size_row(ui, palette);
        self.frame_rate_row(ui, palette);
        if self.target != "gif" {
            self.video_audio_row(ui, palette);
            sample_rate_row(ui, &mut self.video_sample_rate, &self.target, palette);
        }

        max_size_row(ui, &mut self.video_max_size, palette);
    }

    fn video_size_row(&mut self, ui: &mut Ui, palette: &Palette) {
        ui.label("Video size");
        ui.horizontal(|ui| {
            let width = parse_pixels(&self.video_width, engine::MAX_VIDEO_WIDTH);
            let height = parse_pixels(&self.video_height, engine::MAX_VIDEO_HEIGHT);
            setting_edit(ui, &mut self.video_width, "Width", width.is_err(), palette)
                .on_hover_text("1 to 7680 pixels. Leave empty to keep the source or its shape.");
            ui.label(RichText::new("×").color(palette.muted));
            setting_edit(
                ui,
                &mut self.video_height,
                "Height",
                height.is_err(),
                palette,
            )
            .on_hover_text("1 to 4320 pixels. Leave empty to keep the source or its shape.");
            ui.label(RichText::new("px").color(palette.muted));
            let (text, color) = match (width, height) {
                (Err(()), _) => ("Width must be 1 to 7680".to_string(), palette.error),
                (_, Err(())) => ("Height must be 1 to 4320".to_string(), palette.error),
                (Ok(None), Ok(None)) => (
                    match self.auto_hints.video_shape {
                        Some(shape) => {
                            format!("Keeps source ({} × {})", shape.width, shape.height)
                        }
                        None => "Keeps source".to_string(),
                    },
                    palette.muted,
                ),
                (Ok(Some(_)), Ok(None)) => ("Height follows the source".into(), palette.muted),
                (Ok(None), Ok(Some(_))) => ("Width follows the source".into(), palette.muted),
                (Ok(Some(_)), Ok(Some(_))) => (
                    "Black bars are added if the shape differs".into(),
                    palette.muted,
                ),
            };
            ui.label(RichText::new(text).color(color));
        });
        ui.end_row();
    }

    fn frame_rate_row(&mut self, ui: &mut Ui, palette: &Palette) {
        let gif = self.target == "gif";
        ui.label("Frame rate");
        ui.horizontal(|ui| {
            let fps = parse_fps(&self.video_fps);
            setting_edit(
                ui,
                &mut self.video_fps,
                if gif { "15" } else { "Source" },
                fps.is_err(),
                palette,
            )
            .on_hover_text("1 to 120 frames per second. Decimals such as 23.976 also work.");
            ui.label(RichText::new("fps").color(palette.muted));
            let (text, color) = match (fps, self.auto_hints.video_shape) {
                (Err(()), _) => ("Use a number from 1 to 120".to_string(), palette.error),
                (Ok(Some(fps)), _) if gif && fps > engine::GIF_MAX_FPS => (
                    format!("GIF plays at up to {} fps", engine::GIF_MAX_FPS),
                    palette.muted,
                ),
                (Ok(None), Some(probe::VideoShape { fps: Some(fps), .. })) if !gif => (
                    format!(
                        "Keeps source ({} fps)",
                        engine::format_number((fps * 100.0).round() / 100.0)
                    ),
                    palette.muted,
                ),
                (Ok(None), _) if !gif => ("Keeps source".into(), palette.muted),
                _ => (String::new(), palette.muted),
            };
            ui.label(RichText::new(text).color(color));
        });
        ui.end_row();
    }

    fn video_audio_row(&mut self, ui: &mut Ui, palette: &Palette) {
        ui.label("Audio quality");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("video_audio_combo")
                .selected_text(match self.video_audio_bitrate {
                    None => "Match source".to_string(),
                    Some(rate) => format!("{rate} kbps"),
                })
                .width(140.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.video_audio_bitrate, None, "Match source");
                    for rate in engine::VIDEO_AUDIO_BITRATE_OPTIONS {
                        ui.selectable_value(
                            &mut self.video_audio_bitrate,
                            Some(*rate),
                            format!("{rate} kbps"),
                        );
                    }
                });
            let hint = if self.auto_hints.video_has_audio == Some(false) {
                "This video has no sound".to_string()
            } else if let (None, Some(rate)) =
                (self.video_audio_bitrate, self.auto_hints.video_audio_kbps)
            {
                format!("{rate} kbps")
            } else if self.target == "webm" && self.video_audio_bitrate > Some(256) {
                "WEBM uses up to 256 kbps".to_string()
            } else {
                String::new()
            };
            ui.label(RichText::new(hint).color(palette.muted));
        });
        ui.end_row();
    }

    fn image_rows(&mut self, ui: &mut Ui, palette: &Palette) {
        ui.label("Scale");
        ui.add(egui::Slider::new(&mut self.scale, 25..=100).suffix(" %"));
        ui.end_row();

        ui.label("Quality");
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.quality_auto, "Match source");
            if self.quality_auto {
                let quality = self.auto_hints.image_quality.unwrap_or(95);
                ui.label(RichText::new(format!("{quality} of 100")).color(palette.muted));
            } else {
                ui.add(egui::Slider::new(&mut self.quality, 1..=100));
            }
        });
        ui.end_row();

        max_size_row(ui, &mut self.image_max_size, palette);
    }

    fn show_details(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(panel_frame(ctx))
            .show(ctx, |ui| {
                let palette = theme::palette(ui.visuals());
                let entry = self.selected_entry().cloned();
                ui.horizontal(|ui| {
                    ui.heading("Details");
                    if let Some(entry) = &entry {
                        ui.add(
                            egui::Label::new(
                                RichText::new(file_name(&entry.path)).color(palette.muted),
                            )
                            .truncate(),
                        );
                    }
                });
                ui.add_space(4.0);
                well_frame(&palette).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("details_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add_space(4.0);
                            let Some(entry) = entry else {
                                ui.label(
                                    RichText::new(
                                        "Select a file to see its format, streams and bitrate.",
                                    )
                                    .color(palette.muted),
                                );
                                return;
                            };
                            match self.info_cache.get(&entry.path) {
                                Some(text) => info_view(ui, text, &palette),
                                None => {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label(
                                            RichText::new("Reading media info…")
                                                .color(palette.muted),
                                        );
                                    });
                                }
                            }
                        });
                });
            });
    }

    fn show_footer(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("footer_panel")
            .frame(panel_frame(ctx))
            .show(ctx, |ui| {
                let palette = theme::palette(ui.visuals());

                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.output_dir.is_some()
                            && ui
                                .add_enabled(!self.busy, egui::Button::new("Use source folder"))
                                .on_hover_text("Save each file next to its original")
                                .clicked()
                        {
                            self.output_dir = None;
                        }
                        if ui
                            .add_enabled(!self.busy, egui::Button::new("Change…"))
                            .on_hover_text("Choose where converted files are written")
                            .clicked()
                        {
                            self.pick_output_dir();
                        }
                        // Same layout as the path so both labels share one centre line.
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.label("Save to:");
                            let destination = self
                                .output_dir
                                .as_deref()
                                .map(display_dir)
                                .unwrap_or_else(|| "Same folder as each source file".into());
                            let response =
                                ui.add(egui::Label::new(RichText::new(&destination)).truncate());
                            if self.output_dir.is_some() {
                                response.on_hover_text(destination);
                            }
                        });
                    });
                });

                if self.busy {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(format!("{:.0}%", self.progress.clamp(0.0, 100.0)));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&self.status).color(palette.muted),
                                    )
                                    .truncate(),
                                );
                            });
                        });
                    });
                    progress_bar(ui, self.progress / 100.0, &palette);
                } else if let Some(summary) = &self.last_run {
                    ui.add_space(6.0);
                    let (text, color) = run_summary_text(summary, &palette);
                    let mut report = false;
                    let mut open = None;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(text).color(color));
                        if ui.button("Show report").clicked() {
                            report = true;
                        }
                        if let Some(folder) = &summary.folder {
                            if ui
                                .button("Open folder")
                                .on_hover_text(folder.display().to_string())
                                .clicked()
                            {
                                open = Some(folder.clone());
                            }
                        }
                    });
                    if report {
                        if let Some(summary) = self.last_run.take() {
                            self.show_report(&summary);
                            self.last_run = Some(summary);
                        }
                    }
                    if let Some(folder) = open {
                        self.open_folder(folder);
                    }
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.busy {
                            let cancelling = self.cancel.load(Ordering::SeqCst);
                            if ui
                                .add_enabled(
                                    !cancelling,
                                    egui::Button::new("Cancel").min_size(egui::vec2(132.0, 30.0)),
                                )
                                .clicked()
                            {
                                self.stop();
                            }
                        } else {
                            let label = if self.target.is_empty() {
                                "Convert".to_string()
                            } else {
                                format!("Convert to {}", self.target.to_ascii_uppercase())
                            };
                            if ui
                                .add_enabled(self.can_convert(), theme::primary_button(ui, &label))
                                .on_hover_text("Ctrl+Enter")
                                .clicked()
                            {
                                self.start();
                            }
                        }
                        if ui
                            .add_enabled(
                                self.can_convert(),
                                egui::Button::new("Convert to folder…")
                                    .min_size(egui::vec2(0.0, 30.0)),
                            )
                            .on_hover_text("Pick a folder for this run only")
                            .clicked()
                        {
                            self.start_one_time();
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            let (text, color) = self.ready_text(&palette);
                            ui.add(egui::Label::new(RichText::new(text).color(color)).truncate());
                        });
                    });
                });
            });
    }

    fn ready_text(&self, palette: &Palette) -> (String, egui::Color32) {
        if let Some(problem) = self.invalid_setting() {
            return (problem.into(), palette.error);
        }
        if self.files.is_empty() {
            return ("No files added yet.".into(), palette.muted);
        }
        let convertible = self.convertible_count();
        if convertible == 0 {
            return (
                "None of these files can be converted.".into(),
                palette.error,
            );
        }
        (
            format!("{} ready", plural(convertible, "file", "files")),
            palette.muted,
        )
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let open = ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::O));
        if open && !self.busy {
            self.pick_files();
        }
        let convert = ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter));
        if convert && self.can_convert() {
            self.start();
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        if !dropped.is_empty() && !self.busy {
            self.add_files(dropped);
        }
    }

    fn show_drop_overlay(&self, ctx: &egui::Context) {
        if self.busy || ctx.input(|input| input.raw.hovered_files.is_empty()) {
            return;
        }
        let palette = theme::palette(&ctx.style().visuals);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("drop_overlay"),
        ));
        let screen = ctx.screen_rect();
        let surface = ctx.style().visuals.panel_fill;
        painter.rect_filled(screen, 0, surface.gamma_multiply(0.92));
        painter.rect_stroke(
            screen.shrink(10.0),
            8,
            Stroke::new(2.0_f32, palette.accent),
            StrokeKind::Inside,
        );
        painter.text(
            screen.center(),
            egui::Align2::CENTER_CENTER,
            "Drop to add files",
            egui::FontId::new(18.0, FontFamily::Name(theme::BOLD.into())),
            palette.text,
        );
    }

    fn flush_dialog(&mut self, ctx: &egui::Context) {
        if self.dialog.is_none() {
            return;
        }
        // The native dialog blocks this thread. Paint one more frame first so
        // the window behind it shows the current state, not the last one.
        if !self.dialog_painted {
            self.dialog_painted = true;
            ctx.request_repaint();
            return;
        }
        self.dialog_painted = false;
        if let Some(dialog) = self.dialog.take() {
            rfd::MessageDialog::new()
                .set_title(dialog.title)
                .set_description(dialog.text)
                .set_level(dialog.level)
                .show();
        }
    }
}

impl eframe::App for ConverterApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker(ctx);
        self.poll_info();
        self.handle_dropped_files(ctx);
        self.handle_shortcuts(ctx);
        self.show_files(ctx);
        self.show_options(ctx);
        self.show_footer(ctx);
        self.show_details(ctx);
        self.show_drop_overlay(ctx);
        self.flush_dialog(ctx);
    }
}

// ------------------------------------------------------------------ widgets

fn panel_frame(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::side_top_panel(&ctx.style()).inner_margin(Margin::symmetric(16, 12))
}

fn well_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.well)
        .stroke(Stroke::new(1.0_f32, palette.well_stroke))
        .corner_radius(6)
        .inner_margin(Margin::same(4))
}

fn file_row(
    ui: &mut Ui,
    entry: &FileEntry,
    selected: bool,
    target: &str,
    palette: &Palette,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), Sense::hover());
    let id = egui::Id::new(("file_row", &entry.path));
    let response = ui.interact(rect, id, Sense::click());
    let name = file_name(&entry.path);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &name)
    });

    let (status, status_color) = match entry.category {
        None => ("Unsupported format".to_string(), palette.error),
        Some(category) if !target.is_empty() && !matrix::allows_target(category, target) => (
            format!("{category}, can't become {}", target.to_ascii_uppercase()),
            palette.muted,
        ),
        Some(category) => (
            match entry.size {
                Some(size) => format!("{category} · {}", format_size(size)),
                None => category.to_string(),
            },
            palette.muted,
        ),
    };

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, 4, palette.row_selected);
        } else if response.hovered() {
            painter.rect_filled(rect, 4, palette.row_hover);
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                4,
                ui.visuals().widgets.active.bg_stroke,
                StrokeKind::Inside,
            );
        }

        let (name_color, status_color) = if selected {
            (palette.row_selected_text, palette.row_selected_text)
        } else {
            (palette.text, status_color)
        };
        let padding = 10.0;
        let status_galley = egui::WidgetText::from(RichText::new(status).color(status_color))
            .into_galley(
                ui,
                Some(TextWrapMode::Extend),
                f32::INFINITY,
                TextStyle::Body,
            );
        let name_width = (rect.width() - status_galley.size().x - padding * 3.0).max(40.0);
        let name_galley = egui::WidgetText::from(RichText::new(&name).color(name_color))
            .into_galley(
                ui,
                Some(TextWrapMode::Truncate),
                name_width,
                TextStyle::Body,
            );

        let name_pos = egui::pos2(
            rect.left() + padding,
            rect.center().y - name_galley.size().y / 2.0,
        );
        let status_pos = egui::pos2(
            rect.right() - padding - status_galley.size().x,
            rect.center().y - status_galley.size().y / 2.0,
        );
        painter.galley(name_pos, name_galley, name_color);
        painter.galley(status_pos, status_galley, status_color);
    }

    response.on_hover_text(entry.path.display().to_string())
}

fn setting_edit(
    ui: &mut Ui,
    value: &mut String,
    hint: &str,
    invalid: bool,
    palette: &Palette,
) -> egui::Response {
    let mut edit = egui::TextEdit::singleline(value)
        .desired_width(60.0)
        .hint_text(hint);
    if invalid {
        edit = edit.text_color(palette.error);
    }
    ui.add(edit)
}

fn sample_rate_row(ui: &mut Ui, value: &mut Option<u32>, target: &str, palette: &Palette) {
    ui.label("Sample rate");
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("sample_rate_combo")
            .selected_text(match value {
                None => "Keep source".to_string(),
                Some(hz) => khz(*hz),
            })
            .width(140.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(value, None, "Keep source");
                for hz in engine::AUDIO_SAMPLE_RATES {
                    ui.selectable_value(value, Some(*hz), khz(*hz));
                }
            });
        if let Some(hz) = *value {
            let used = engine::codec_sample_rate(target, hz);
            if used != hz {
                let hint = format!("{} uses {}", target.to_ascii_uppercase(), khz(used));
                ui.label(RichText::new(hint).color(palette.muted));
            }
        }
    });
    ui.end_row();
}

fn max_size_row(ui: &mut Ui, value: &mut String, palette: &Palette) {
    ui.label("Max file size");
    ui.horizontal(|ui| {
        let invalid = !value.trim().is_empty() && parse_max_size(value).is_none();
        let mut edit = egui::TextEdit::singleline(value)
            .desired_width(110.0)
            .hint_text("No limit");
        if invalid {
            edit = edit.text_color(palette.error);
        }
        ui.add(edit)
            .on_hover_text("Plain numbers are MB. GB, MiB and GiB also work.");
        if invalid {
            ui.label(RichText::new("Use a number like 20, 1.5 GB or 500 MiB").color(palette.error));
        } else {
            ui.label(RichText::new("MB").color(palette.muted));
        }
    });
    ui.end_row();
}

fn progress_bar(ui: &mut Ui, fraction: f32, palette: &Palette) {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), Sense::hover());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::ProgressIndicator,
            true,
            "Conversion progress",
        )
    });
    let painter = ui.painter();
    painter.rect_filled(rect, 3, palette.track);
    let mut filled = rect;
    filled.set_width(rect.width() * fraction.clamp(0.0, 1.0));
    if filled.width() > 0.5 {
        painter.rect_filled(filled, 3, palette.accent);
    }
}

fn run_summary_text(summary: &RunSummary, palette: &Palette) -> (String, egui::Color32) {
    if summary.cancelled {
        let text = if summary.converted > 0 {
            format!(
                "Cancelled after converting {}.",
                plural(summary.converted, "file", "files")
            )
        } else {
            "Cancelled.".to_string()
        };
        return (text, palette.muted);
    }
    let mut parts = Vec::new();
    if summary.converted > 0 {
        parts.push(format!(
            "Converted {}",
            plural(summary.converted, "file", "files")
        ));
    }
    if summary.skipped > 0 {
        parts.push(format!("{} skipped", summary.skipped));
    }
    if summary.failed > 0 {
        parts.push(format!("{} failed", summary.failed));
    }
    if parts.is_empty() {
        return ("Nothing was converted.".into(), palette.muted);
    }
    let color = if summary.failed > 0 {
        palette.error
    } else {
        palette.text
    };
    (format!("{}.", parts.join(", ")), color)
}

enum InfoLine<'a> {
    Section(&'a str),
    Field(&'a str, &'a str),
}

/// mediainfo prints "Key   : value" lines under section names. Anything
/// else (ffprobe, ImageMagick, `file`) is shown as plain monospace text.
fn parse_info(text: &str) -> Option<Vec<InfoLine<'_>>> {
    let mut lines = Vec::new();
    let mut fields = 0;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((key, value)) = line.split_once(" : ") {
            lines.push(InfoLine::Field(key.trim(), value.trim()));
            fields += 1;
        } else if !trimmed.contains(':') {
            lines.push(InfoLine::Section(trimmed));
        } else {
            return None;
        }
    }
    (fields > 0).then_some(lines)
}

/// A section name and the key/value rows under it.
type InfoGroup<'a> = (Option<&'a str>, Vec<(&'a str, &'a str)>);

fn info_view(ui: &mut Ui, text: &str, palette: &Palette) {
    let Some(lines) = parse_info(text) else {
        ui.add(egui::Label::new(RichText::new(text).monospace()).wrap());
        return;
    };
    let mut groups: Vec<InfoGroup<'_>> = Vec::new();
    for line in lines {
        match line {
            InfoLine::Section(name) => groups.push((Some(name), Vec::new())),
            InfoLine::Field(key, value) => {
                if groups.is_empty() {
                    groups.push((None, Vec::new()));
                }
                if let Some((_, fields)) = groups.last_mut() {
                    fields.push((key, value));
                }
            }
        }
    }
    for (index, (section, fields)) in groups.iter().enumerate() {
        if index > 0 {
            ui.add_space(8.0);
        }
        if let Some(section) = section {
            ui.label(RichText::new(*section).family(FontFamily::Name(theme::BOLD.into())));
        }
        egui::Grid::new(("info_grid", index))
            .num_columns(2)
            .spacing([16.0, 3.0])
            .min_col_width(170.0)
            .show(ui, |ui| {
                for (key, value) in fields {
                    ui.label(RichText::new(*key).color(palette.muted));
                    ui.add(egui::Label::new(*value).wrap());
                    ui.end_row();
                }
            });
    }
}

// ------------------------------------------------------------------ helpers

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Tools print a page of diagnostics; the last few lines carry the reason.
fn short_error(message: &str) -> String {
    let lines: Vec<&str> = message
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return "failed".into();
    }
    lines[lines.len().saturating_sub(3)..].join("\n    ")
}

/// The footer shows the percentage on its own, so drop the engine's ": 15%".
fn strip_percent(text: &str) -> &str {
    match text.rsplit_once(": ") {
        Some((head, tail))
            if tail.ends_with('%')
                && tail[..tail.len() - 1]
                    .chars()
                    .all(|ch| ch.is_ascii_digit() || ch == '.') =>
        {
            head
        }
        _ => text,
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn khz(hz: u32) -> String {
    format!("{} kHz", engine::format_number(hz as f64 / 1000.0))
}

/// Decimal units, matching the MB used by Max file size.
fn format_size(bytes: u64) -> String {
    let value = bytes as f64;
    if value < 1_000.0 {
        format!("{bytes} B")
    } else if value < 1_000_000.0 {
        format!("{:.0} KB", value / 1_000.0)
    } else if value < 1_000_000_000.0 {
        format!("{:.1} MB", value / 1_000_000.0)
    } else {
        format!("{:.2} GB", value / 1_000_000_000.0)
    }
}

fn display_dir(path: &Path) -> String {
    if let Some(home) = dirs::home_dir() {
        if let Ok(rest) = path.strip_prefix(&home) {
            if rest.as_os_str().is_empty() {
                return "~".into();
            }
            let separator = std::path::MAIN_SEPARATOR;
            return format!("~{separator}{}", rest.display());
        }
    }
    path.display().to_string()
}

fn max_size_text(options: &Options) -> String {
    let Some(value) = options.max_size else {
        return String::new();
    };
    if value >= 1000.0 && (value / 1000.0).fract().abs() < 1e-9 {
        format!("{} GB", (value / 1000.0) as i64)
    } else {
        engine::format_number(value)
    }
}

/// Parses "20", "20 MB", "1.5 GB", "500 MiB" or "1 GiB" into decimal MB.
/// Returns `None` for anything else so typos are flagged instead of ignored.
fn parse_max_size(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let split = text
        .find(|ch: char| !(ch.is_ascii_digit() || ch == '.' || ch == ','))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let value: f64 = number.replace(',', ".").parse().ok()?;
    let multiplier = match unit.trim().to_ascii_lowercase().as_str() {
        "" | "m" | "mb" => 1000.0_f64.powi(2),
        "g" | "gb" => 1000.0_f64.powi(3),
        "mib" => 1024.0_f64.powi(2),
        "gib" => 1024.0_f64.powi(3),
        _ => return None,
    };
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    Some(value * multiplier / 1_000_000.0)
}

/// An empty field keeps the source value; `Err` marks a number out of range.
fn parse_pixels(text: &str, max: u32) -> Result<Option<u32>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<u32>() {
        Ok(value) if (1..=max).contains(&value) => Ok(Some(value)),
        _ => Err(()),
    }
}

fn parse_fps(text: &str) -> Result<Option<f64>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.replace(',', ".").parse::<f64>() {
        Ok(value) if (1.0..=engine::MAX_FPS).contains(&value) => Ok(Some(value)),
        _ => Err(()),
    }
}

pub fn run_gui(paths: Vec<PathBuf>) -> eframe::Result<()> {
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/fileconverter-256.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([720.0, 900.0])
        .with_min_inner_size([600.0, 600.0])
        .with_title("File Converter")
        .with_app_id("fileconverter");
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "fileconverter",
        options,
        Box::new(move |cc| Ok(Box::new(ConverterApp::new(cc, paths)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_decimal_and_binary_sizes() {
        assert_eq!(parse_max_size("20"), Some(20.0));
        assert_eq!(parse_max_size("500 MB"), Some(500.0));
        assert_eq!(parse_max_size("1.5 GB"), Some(1500.0));
        assert_eq!(parse_max_size("2,5"), Some(2.5));
        assert!((parse_max_size("1024 MiB").unwrap() - 1073.741824).abs() < 1e-6);
        assert_eq!(parse_max_size(""), None);
        assert_eq!(parse_max_size("0"), None);
    }

    #[test]
    fn video_fields_accept_empty_and_reject_out_of_range() {
        assert_eq!(parse_pixels(" ", 7680), Ok(None));
        assert_eq!(parse_pixels("1280", 7680), Ok(Some(1280)));
        assert_eq!(parse_pixels("7681", 7680), Err(()));
        assert_eq!(parse_pixels("0", 7680), Err(()));
        assert_eq!(parse_pixels("12a", 7680), Err(()));
        assert_eq!(parse_fps(""), Ok(None));
        assert_eq!(parse_fps("29,97"), Ok(Some(29.97)));
        assert_eq!(parse_fps("121"), Err(()));
        assert_eq!(parse_fps("nan"), Err(()));
    }

    #[test]
    fn rejects_unknown_units_and_garbage() {
        assert_eq!(parse_max_size("20 kb"), None);
        assert_eq!(parse_max_size("abc"), None);
        assert_eq!(parse_max_size("1.2.3"), None);
        assert_eq!(parse_max_size("-5"), None);
    }

    #[test]
    fn max_size_text_uses_gb_for_exact_multiples() {
        let options = Options {
            max_size: Some(2000.0),
            ..Options::default()
        };
        assert_eq!(max_size_text(&options), "2 GB");
        assert_eq!(parse_max_size(&max_size_text(&options)), Some(2000.0));
    }

    #[test]
    fn mediainfo_text_is_parsed_into_sections() {
        let text = "General\nFormat      : Wave\nFile size   : 345 KiB\n\nAudio\nCodec : PCM";
        let lines = parse_info(text).unwrap();
        assert!(matches!(lines[0], InfoLine::Section("General")));
        assert!(matches!(lines[1], InfoLine::Field("Format", "Wave")));
        assert!(matches!(lines[4], InfoLine::Field("Codec", "PCM")));
        assert!(parse_info("song.wav  (345 KB)\nRIFF data: WAVE").is_none());
    }
}
