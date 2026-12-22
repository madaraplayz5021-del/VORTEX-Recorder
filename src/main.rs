#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod recorder;

use eframe::egui;
use recorder::{Config, Source};
use std::{
    path::PathBuf,
    process::Child,
    sync::mpsc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct App {
    cfg: Config,
    child: Option<Child>,
    session: Option<PathBuf>,
    segment: usize,
    elapsed: Duration,
    since: Option<Instant>,
    encoders: Vec<String>,
    devices: Vec<String>,
    saving: Option<mpsc::Receiver<String>>,
    status: String,
}

impl App {
    fn new() -> Self {
        let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
        let cfg = Config {
            ffmpeg: "ffmpeg".into(),
            out_dir: format!("{home}\\Videos\\VORTEX"),
            source: Source::Desktop,
            monitor: 0,
            window: String::new(),
            region: [0, 0, 1280, 720],
            fps: 30,
            height: 720,
            cursor: true,
            encoder: "libx264".into(),
            crf: 26,
            audio: Default::default(),
            mp4: true,
        };
        Self {
            cfg,
            child: None,
            session: None,
            segment: 0,
            elapsed: Duration::ZERO,
            since: None,
            encoders: vec![],
            devices: vec![],
            saving: None,
            status: "Click Detect before your first recording.".into(),
        }
    }

    fn detect(&mut self) {
        self.encoders = recorder::working_encoders(&self.cfg.ffmpeg);
        self.devices = recorder::audio_devices(&self.cfg.ffmpeg);
        self.status = if self.encoders.is_empty() {
            "FFmpeg not found or unusable. Enter the full path to ffmpeg.exe.".into()
        } else {
            format!(
                "Ready: {} encoder(s), {} audio device(s).",
                self.encoders.len(),
                self.devices.len()
            )
        };
    }

    fn resume(&mut self) {
        let session = self.session.get_or_insert_with(|| {
            let t = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            PathBuf::from(&self.cfg.out_dir).join(format!(".vortex_{t}"))
        });
        match recorder::start(&self.cfg, session, self.segment) {
            Ok(c) => {
                self.child = Some(c);
                self.segment += 1;
                self.since = Some(Instant::now());
                self.status = "Recording".into();
            }
            Err(e) => self.status = e,
        }
    }

    fn pause(&mut self) {
        if let Some(c) = self.child.take() {
            recorder::stop(c);
        }
        if let Some(s) = self.since.take() {
            self.elapsed += s.elapsed();
        }
        self.status = "Paused".into();
    }

    fn save(&mut self, session: PathBuf) {
        let (tx, rx) = mpsc::channel();
        let (ff, mp4) = (self.cfg.ffmpeg.clone(), self.cfg.mp4);
        std::thread::spawn(move || {
            let msg = match recorder::finalize(&ff, &session, mp4) {
                Ok(p) => format!("Saved {}", p.display()),
                Err(e) => e,
            };
            let _ = tx.send(msg);
        });
        self.saving = Some(rx);
        self.status = "Saving...".into();
    }

    fn stop(&mut self) {
        self.pause();
        self.segment = 0;
        self.elapsed = Duration::ZERO;
        if let Some(s) = self.session.take() {
            self.save(s);
        }
    }

    fn recover(&mut self) {
        let found = std::fs::read_dir(&self.cfg.out_dir).ok().and_then(|d| {
            d.flatten().map(|e| e.path()).find(|p| {
                p.is_dir()
                    && p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with(".vortex_"))
            })
        });
        match found {
            Some(p) => self.save(p),
            None => self.status = "No unfinished recordings.".into(),
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Preset");
            for (name, fps, height, crf) in [
                ("Low-End", 30, 720, 28),
                ("Balanced", 30, 720, 23),
                ("High", 60, 1080, 20),
            ] {
                if ui.button(name).clicked() {
                    (self.cfg.fps, self.cfg.height, self.cfg.crf) = (fps, height, crf);
                }
            }
        });
        let c = &mut self.cfg;
        ui.horizontal(|ui| {
            ui.label("Source");
            for (s, n) in [
                (Source::Desktop, "All screens"),
                (Source::Monitor, "Monitor"),
                (Source::Window, "Window"),
                (Source::Region, "Region"),
            ] {
                ui.selectable_value(&mut c.source, s, n);
            }
        });
        match c.source {
            Source::Monitor => {
                ui.add(egui::Slider::new(&mut c.monitor, 0..=3).text("Monitor number"));
            }
            Source::Window => {
                ui.horizontal(|ui| {
                    ui.label("Exact window title");
                    ui.text_edit_singleline(&mut c.window);
                });
            }
            Source::Region => {
                ui.horizontal(|ui| {
                    for (v, n) in c.region.iter_mut().zip(["x ", "y ", "w ", "h "]) {
                        ui.add(egui::DragValue::new(v).prefix(n));
                    }
                });
            }
            Source::Desktop => {}
        }
        ui.horizontal(|ui| {
            ui.label("FPS");
            for f in [15, 24, 30, 60] {
                ui.selectable_value(&mut c.fps, f, f.to_string());
            }
            ui.checkbox(&mut c.cursor, "Show cursor");
        });
        ui.add(
            egui::DragValue::new(&mut c.height)
                .range(0..=2160)
                .prefix("Output height (0 = native): "),
        );
        ui.add(egui::Slider::new(&mut c.crf, 16..=40).text("CRF (lower = better)"));
        egui::ComboBox::from_label("Video encoder")
            .selected_text(&c.encoder)
            .show_ui(ui, |ui| {
                for e in &self.encoders {
                    ui.selectable_value(&mut c.encoder, e.clone(), e);
                }
            });
        for (i, slot) in c.audio.iter_mut().enumerate() {
            egui::ComboBox::from_label(format!("Audio track {}", i + 1))
                .selected_text(if slot.is_empty() {
                    "Off"
                } else {
                    slot.as_str()
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(slot, String::new(), "Off");
                    for d in &self.devices {
                        ui.selectable_value(slot, d.clone(), d);
                    }
                });
        }
        ui.checkbox(&mut c.mp4, "Save as MP4 (off = MKV)");
        ui.horizontal(|ui| {
            ui.label("Save folder");
            ui.text_edit_singleline(&mut c.out_dir);
        });
        ui.horizontal(|ui| {
            ui.label("FFmpeg");
            ui.text_edit_singleline(&mut c.ffmpeg);
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self
            .child
            .as_mut()
            .is_some_and(|c| !matches!(c.try_wait(), Ok(None)))
        {
            self.pause();
            let log = self
                .session
                .as_ref()
                .and_then(|s| std::fs::read_to_string(s.join("ffmpeg.log")).ok())
                .unwrap_or_default();
            let tail: Vec<&str> = log.lines().rev().take(4).collect();
            self.status = format!(
                "FFmpeg stopped: {}",
                tail.into_iter().rev().collect::<Vec<_>>().join("\n")
            );
        }
        if let Some(msg) = self.saving.as_ref().and_then(|r| r.try_recv().ok()) {
            self.status = msg;
            self.saving = None;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.session.is_some() || self.saving.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if self.session.is_some() {
                    self.stop();
                }
            }
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(
                egui::RichText::new("VORTEX Recorder")
                    .color(egui::Color32::from_rgb(150, 120, 255)),
            );
            let secs =
                (self.elapsed + self.since.map_or(Duration::ZERO, |s| s.elapsed())).as_secs();
            ui.monospace(format!(
                "{:02}:{:02}:{:02}",
                secs / 3600,
                secs / 60 % 60,
                secs % 60
            ));
            let idle = self.session.is_none() && self.saving.is_none();
            ui.horizontal(|ui| {
                if ui.add_enabled(idle, egui::Button::new("Record")).clicked() {
                    self.resume();
                }
                let label = if self.child.is_some() {
                    "Pause"
                } else {
                    "Resume"
                };
                if ui
                    .add_enabled(self.session.is_some(), egui::Button::new(label))
                    .clicked()
                {
                    if self.child.is_some() {
                        self.pause()
                    } else {
                        self.resume()
                    }
                }
                if ui
                    .add_enabled(self.session.is_some(), egui::Button::new("Stop"))
                    .clicked()
                {
                    self.stop();
                }
                if ui.add_enabled(idle, egui::Button::new("Detect")).clicked() {
                    self.detect();
                }
                if ui.add_enabled(idle, egui::Button::new("Recover")).clicked() {
                    self.recover();
                }
            });
            ui.label(&self.status);
            ui.separator();
            ui.add_enabled_ui(idle, |ui| self.settings(ui));
        });
        if self.child.is_some() || self.saving.is_some() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([520.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "VORTEX Recorder",
        options,
        Box::new(|_| Ok(Box::new(App::new()))),
    )
}
