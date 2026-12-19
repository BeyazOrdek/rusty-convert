use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{
    self, Align, Color32, CornerRadius, Layout, RichText, Stroke, Vec2,
};

use crate::convert::{self, ConvertOptions, ConvertResult, InputKind, ResizeOption, TargetFormat};

const BG_WINDOW: Color32 = Color32::from_rgb(17, 18, 20);
const BG_BAR: Color32 = Color32::from_rgb(17, 18, 20);
const BG_CARD: Color32 = Color32::from_rgb(23, 24, 28);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(38, 40, 46);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 238, 242);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(138, 143, 152);
const ACCENT: Color32 = Color32::from_rgb(236, 238, 242);
const SUCCESS: Color32 = Color32::from_rgb(74, 222, 128);
const DANGER: Color32 = Color32::from_rgb(248, 113, 113);

#[derive(Clone, Debug)]
enum JobState {
    Pending,
    Running,
    Done(ConvertResult),
    Failed(String),
}

struct QueueItem {
    id: u64,
    path: PathBuf,
    kind: InputKind,
    size: u64,
    state: JobState,
}

enum WorkerMsg {
    Started(u64),
    Finished(u64, Result<ConvertResult, String>),
}

pub struct RustyConvertApp {
    items: Vec<QueueItem>,
    next_id: u64,
    target_format: TargetFormat,
    quality: u8,
    resize: ResizeOption,
    output_dir: Option<PathBuf>,
    converting: bool,
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
    ffmpeg_available: bool,
    ctx: egui::Context,
}

impl RustyConvertApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_files: Vec<PathBuf>) -> Self {
        configure_theme(&cc.egui_ctx);
        let (tx, rx) = mpsc::channel();
        let ffmpeg_available = convert::find_ffmpeg().is_some();

        let mut app = Self {
            items: Vec::new(),
            next_id: 1,
            target_format: TargetFormat::WebP,
            quality: 85,
            resize: ResizeOption::Original,
            output_dir: None,
            converting: false,
            tx,
            rx,
            ffmpeg_available,
            ctx: cc.egui_ctx.clone(),
        };

        for p in initial_files {
            app.add_path(p);
        }
        app.auto_select_default_format();
        app
    }

    fn add_path(&mut self, path: PathBuf) {
        if !path.is_file() {
            return;
        }
        if self.items.iter().any(|i| i.path == path) {
            return;
        }
        let kind = InputKind::from_path(&path);
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(QueueItem {
            id,
            path,
            kind,
            size,
            state: JobState::Pending,
        });
    }

    fn auto_select_default_format(&mut self) {
        let Some(first) = self.items.first() else {
            return;
        };
        self.target_format = match first.kind {
            InputKind::Image => TargetFormat::WebP,
            InputKind::Video => TargetFormat::Mp4Small,
            InputKind::Audio => TargetFormat::Mp3,
            InputKind::Unknown => TargetFormat::WebP,
        };
    }

    fn pick_files(&mut self) {
        let all: Vec<&str> = convert::IMAGE_EXTS
            .iter()
            .chain(convert::VIDEO_EXTS.iter())
            .chain(convert::AUDIO_EXTS.iter())
            .copied()
            .collect();
        if let Some(files) = rfd::FileDialog::new()
            .set_title("Dönüştürülecek Dosyaları Seç")
            .add_filter("Medya", &all)
            .pick_files()
        {
            let was_empty = self.items.is_empty();
            for f in files {
                self.add_path(f);
            }
            if was_empty {
                self.auto_select_default_format();
            }
        }
    }

    fn pick_output_dir(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("Çıktı Klasörünü Seç")
            .pick_folder()
        {
            self.output_dir = Some(dir);
        }
    }

    fn start_convert(&mut self) {
        let pending: Vec<(u64, PathBuf)> = self
            .items
            .iter()
            .filter(|i| matches!(i.state, JobState::Pending | JobState::Failed(_)))
            .map(|i| (i.id, i.path.clone()))
            .collect();

        if pending.is_empty() {
            return;
        }

        let opts = ConvertOptions {
            format: self.target_format,
            quality: self.quality,
            resize: self.resize,
            output_dir: self.output_dir.clone(),
        };

        for (id, _) in &pending {
            if let Some(item) = self.items.iter_mut().find(|i| i.id == *id) {
                item.state = JobState::Running;
            }
        }

        self.converting = true;
        let max_workers = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(2);

        let tx = self.tx.clone();
        let ctx = self.ctx.clone();

        thread::spawn(move || {
            let mut handles = Vec::new();
            let queue = std::sync::Arc::new(std::sync::Mutex::new(pending));

            for _ in 0..max_workers {
                let q = queue.clone();
                let tx_w = tx.clone();
                let ctx_w = ctx.clone();
                let opts_w = opts.clone();
                handles.push(thread::spawn(move || loop {
                    let next = q.lock().ok().and_then(|mut g| g.pop());
                    let Some((id, path)) = next else { break };
                    let _ = tx_w.send(WorkerMsg::Started(id));
                    ctx_w.request_repaint();
                    let res = convert::convert_file(&path, &opts_w);
                    let _ = tx_w.send(WorkerMsg::Finished(id, res));
                    ctx_w.request_repaint();
                }));
            }

            for h in handles {
                let _ = h.join();
            }
        });
    }

    fn poll_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::Started(id) => {
                    if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
                        item.state = JobState::Running;
                    }
                }
                WorkerMsg::Finished(id, res) => {
                    if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
                        item.state = match res {
                            Ok(r) => JobState::Done(r),
                            Err(e) => JobState::Failed(e),
                        };
                    }
                }
            }
        }
        self.converting = self.items.iter().any(|i| matches!(i.state, JobState::Running));
    }

    fn active_kind(&self) -> InputKind {
        self.items
            .first()
            .map(|i| i.kind)
            .unwrap_or(InputKind::Image)
    }

    fn render_top_bar(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::NONE
            .fill(BG_BAR)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE));

        egui::TopBottomPanel::top("top")
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Rusty Convert")
                            .color(TEXT_PRIMARY)
                            .size(17.0)
                            .strong(),
                    );
                    ui.label(
                        RichText::new("Hızlı Toplu Dönüştürücü")
                            .color(TEXT_SECONDARY)
                            .size(12.5),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ff_text = if self.ffmpeg_available {
                            RichText::new("● ffmpeg hazır").color(SUCCESS).size(11.5)
                        } else {
                            RichText::new("● ffmpeg yok").color(DANGER).size(11.5)
                        };
                        ui.label(ff_text);

                        if !self.items.is_empty() && !self.converting {
                            if ui.button("Temizle").clicked() {
                                self.items.clear();
                            }
                        }
                        if ui.button("📂 Dosya Ekle").clicked() {
                            self.pick_files();
                        }
                    });
                });
            });
    }

    fn render_bottom_bar(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::NONE
            .fill(BG_BAR)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE));

        egui::TopBottomPanel::bottom("bottom")
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (total_in, total_out, done_count) = self.items.iter().fold(
                        (0u64, 0u64, 0usize),
                        |(ti, to, dc), item| match &item.state {
                            JobState::Done(r) => (ti + r.input_size, to + r.output_size, dc + 1),
                            _ => (ti, to, dc),
                        },
                    );

                    if done_count > 0 {
                        let diff = if total_in > 0 {
                            ((1.0 - (total_out as f64 / total_in as f64)) * 100.0).round() as i64
                        } else {
                            0
                        };
                        let summary = if diff > 0 {
                            format!(
                                "{done_count} tamamlandı · {} → {} (%{} daha küçük)",
                                convert::format_bytes(total_in),
                                convert::format_bytes(total_out),
                                diff
                            )
                        } else {
                            format!(
                                "{done_count} tamamlandı · {} → {}",
                                convert::format_bytes(total_in),
                                convert::format_bytes(total_out),
                            )
                        };
                        ui.label(RichText::new(summary).color(SUCCESS).size(12.5));
                    } else {
                        ui.label(
                            RichText::new(format!("{} dosya kuyrukta", self.items.len()))
                                .color(TEXT_SECONDARY)
                                .size(12.5),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let has_pending = self
                            .items
                            .iter()
                            .any(|i| matches!(i.state, JobState::Pending | JobState::Failed(_)));

                        let btn_label = if self.converting {
                            "  Dönüştürülüyor...  "
                        } else {
                            "  Dönüştür  "
                        };
                        let btn = egui::Button::new(
                            RichText::new(btn_label)
                                .color(Color32::from_rgb(16, 16, 16))
                                .size(13.5)
                                .strong(),
                        )
                        .fill(if has_pending && !self.converting {
                            ACCENT
                        } else {
                            Color32::from_rgb(80, 96, 105)
                        })
                        .corner_radius(CornerRadius::same(7))
                        .min_size(Vec2::new(130.0, 32.0));

                        if ui
                            .add_enabled(has_pending && !self.converting, btn)
                            .clicked()
                        {
                            self.start_convert();
                        }
                    });
                });
            });
    }

    fn render_controls(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .fill(BG_CARD)
            .inner_margin(egui::Margin::same(12))
            .corner_radius(CornerRadius::same(8))
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .show(ui, |ui| {
                // Format buttons
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Hedef:").color(TEXT_SECONDARY).size(12.5));
                    let choices = match self.active_kind() {
                        InputKind::Video => TargetFormat::VIDEO_TARGETS,
                        InputKind::Audio => TargetFormat::AUDIO_TARGETS,
                        _ => TargetFormat::IMAGE_TARGETS,
                    };
                    for &fmt in choices {
                        let selected = self.target_format == fmt;
                        let btn = egui::Button::new(
                            RichText::new(fmt.label())
                                .color(if selected {
                                    Color32::from_rgb(16, 16, 16)
                                } else {
                                    TEXT_PRIMARY
                                })
                                .size(12.0),
                        )
                        .fill(if selected {
                            ACCENT
                        } else {
                            Color32::from_rgb(52, 52, 52)
                        })
                        .corner_radius(CornerRadius::same(6));
                        if ui.add(btn).clicked() {
                            self.target_format = fmt;
                        }
                    }
                });

                ui.add_space(8.0);

                ui.horizontal_wrapped(|ui| {
                    if matches!(self.target_format, TargetFormat::Jpg | TargetFormat::WebP) {
                        ui.label(RichText::new("Kalite:").color(TEXT_SECONDARY).size(12.0));
                        ui.add(egui::Slider::new(&mut self.quality, 10..=100).suffix("%"));
                        ui.separator();
                    }

                    if !matches!(
                        self.target_format,
                        TargetFormat::Mp3
                            | TargetFormat::Wav
                            | TargetFormat::Ogg
                            | TargetFormat::Flac
                            | TargetFormat::M4a
                    ) {
                        ui.label(RichText::new("Boyut:").color(TEXT_SECONDARY).size(12.0));
                        egui::ComboBox::from_id_salt("resize_combo")
                            .selected_text(self.resize.label())
                            .show_ui(ui, |ui| {
                                for &opt in ResizeOption::ALL {
                                    ui.selectable_value(&mut self.resize, opt, opt.label());
                                }
                            });
                        ui.separator();
                    }

                    ui.label(RichText::new("Çıktı:").color(TEXT_SECONDARY).size(12.0));
                    let out_label = self
                        .output_dir
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("Aynı klasör");
                    if ui.button(format!("📁 {out_label}")).clicked() {
                        self.pick_output_dir();
                    }
                    if self.output_dir.is_some() && ui.small_button("Sıfırla").clicked() {
                        self.output_dir = None;
                    }
                });
            });
    }

    fn render_list(&mut self, ui: &mut egui::Ui) {
        if self.items.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("Dosyaları buraya sürükleyip bırak")
                        .color(TEXT_PRIMARY)
                        .size(22.0)
                        .strong(),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "PNG, JPG, WebP, HEIC, AVIF  •  MP4, MKV, WebM, MOV, AVI  •  MP3, WAV, FLAC, M4A",
                    )
                    .color(TEXT_SECONDARY)
                    .size(12.5),
                );
                ui.add_space(18.0);
                let btn = egui::Button::new(
                    RichText::new("  Dosya Seç  ")
                        .color(Color32::from_rgb(16, 16, 16))
                        .size(14.0)
                        .strong(),
                )
                .fill(ACCENT)
                .corner_radius(CornerRadius::same(8))
                .min_size(Vec2::new(170.0, 38.0));
                if ui.add(btn).clicked() {
                    self.pick_files();
                }
            });
            return;
        }

        let mut remove_id: Option<u64> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for item in &self.items {
                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .corner_radius(CornerRadius::same(7))
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let name = item
                                    .path
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("dosya");
                                ui.label(
                                    RichText::new(item.kind.label())
                                        .color(ACCENT)
                                        .size(11.0),
                                );
                                ui.label(
                                    RichText::new(name)
                                        .color(TEXT_PRIMARY)
                                        .size(13.0)
                                        .strong(),
                                );
                                ui.label(
                                    RichText::new(convert::format_bytes(item.size))
                                        .color(TEXT_SECONDARY)
                                        .size(11.5),
                                );

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if !matches!(item.state, JobState::Running) {
                                        if ui.small_button("✕").clicked() {
                                            remove_id = Some(item.id);
                                        }
                                    }
                                    match &item.state {
                                        JobState::Pending => {
                                            ui.label(
                                                RichText::new("Bekliyor")
                                                    .color(TEXT_SECONDARY)
                                                    .size(12.0),
                                            );
                                        }
                                        JobState::Running => {
                                            ui.spinner();
                                            ui.label(
                                                RichText::new("Dönüştürülüyor...")
                                                    .color(ACCENT)
                                                    .size(12.0),
                                            );
                                        }
                                        JobState::Done(r) => {
                                            if ui.small_button("Klasörde Göster").clicked() {
                                                reveal(&r.output_path);
                                            }
                                            let ms = r.elapsed.as_millis();
                                            let pct = if r.input_size > 0 {
                                                ((1.0 - (r.output_size as f64 / r.input_size as f64))
                                                    * 100.0)
                                                    .round() as i64
                                            } else {
                                                0
                                            };
                                            let info = if pct > 0 {
                                                format!(
                                                    "✓ {} (-%{pct}) · {ms} ms",
                                                    convert::format_bytes(r.output_size)
                                                )
                                            } else {
                                                format!(
                                                    "✓ {} · {ms} ms",
                                                    convert::format_bytes(r.output_size)
                                                )
                                            };
                                            ui.label(RichText::new(info).color(SUCCESS).size(12.0));
                                        }
                                        JobState::Failed(err) => {
                                            ui.label(
                                                RichText::new(format!("✕ {err}"))
                                                    .color(DANGER)
                                                    .size(11.5),
                                            );
                                        }
                                    }
                                });
                            });
                        });
                    ui.add_space(6.0);
                }
            });

        if let Some(id) = remove_id {
            self.items.retain(|i| i.id != id);
        }
    }
}

impl eframe::App for RustyConvertApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_messages();

        // Handle drag & drop files
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped.is_empty() {
            let was_empty = self.items.is_empty();
            for f in dropped {
                if let Some(p) = f.path {
                    self.add_path(p);
                }
            }
            if was_empty {
                self.auto_select_default_format();
            }
        }

        self.render_top_bar(ctx);
        self.render_bottom_bar(ctx);

        let frame = egui::Frame::NONE
            .fill(BG_WINDOW)
            .inner_margin(egui::Margin::same(14));

        egui::CentralPanel::default()
            .frame(frame)
            .show(ctx, |ui| {
                self.render_controls(ui);
                ui.add_space(12.0);
                self.render_list(ui);
            });
    }
}

fn configure_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_WINDOW;
    visuals.panel_fill = BG_BAR;
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(52, 52, 52);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(66, 66, 66);
    visuals.widgets.active.bg_fill = Color32::from_rgb(78, 78, 78);
    visuals.selection.bg_fill = ACCENT.linear_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    ctx.set_visuals(visuals);
}

fn reveal(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(parent) = path.parent() {
            let _ = Command::new("xdg-open").arg(parent).spawn();
        }
    }
}

pub fn initial_files_from_args() -> Vec<PathBuf> {
    std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .collect()
}
