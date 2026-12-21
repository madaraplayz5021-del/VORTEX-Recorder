#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use chrono::Local;
use directories::ProjectDirs;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum CaptureMode { Display, Window, Region }

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Quality { Compact, Balanced, High }

#[derive(Clone, Serialize, Deserialize)]
struct Settings {
    output_dir: String,
    ffmpeg_path: String,
    mode: CaptureMode,
    window_title: String,
    region_x: u32,
    region_y: u32,
    region_w: u32,
    region_h: u32,
    fps: u32,
    quality: Quality,
    system_audio: bool,
    microphone: bool,
    microphone_device: String,
    show_cursor: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            output_dir: dirs_fallback(),
            ffmpeg_path: "ffmpeg".into(),
            mode: CaptureMode::Display,
            window_title: String::new(),
            region_x: 0, region_y: 0, region_w: 1280, region_h: 720,
            fps: 30, quality: Quality::Balanced,
            system_audio: true, microphone: false,
            microphone_device: "Microphone".into(),
            show_cursor: true,
        }
    }
}
fn dirs_fallback() -> String {
    std::env::var("USERPROFILE").map(|p| format!("{p}\\Videos\\VORTEX")).unwrap_or_else(|_| ".".into())
}

struct VortexApp {
    settings: Settings,
    child: Option<Child>,
    started: Option<Instant>,
    paused: bool,
    status: String,
    error: String,
    tab: usize,
    last_output: Option<PathBuf>,
}
impl Default for VortexApp {
    fn default() -> Self {
        Self {
            settings: load_settings(),
            child: None, started: None, paused: false,
            status: "Ready to record".into(), error: String::new(),
            tab: 0, last_output: None,
        }
    }
}
impl VortexApp {
    fn is_recording(&self) -> bool { self.child.is_some() }

    fn output_path(&self) -> PathBuf {
        let dir = PathBuf::from(&self.settings.output_dir);
        let stamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
        dir.join(format!("VORTEX_{stamp}.mkv"))
    }

    fn start_recording(&mut self) {
        self.error.clear();
        let ffmpeg = self.settings.ffmpeg_path.trim();
        if ffmpeg.is_empty() {
            self.error = "Set the FFmpeg executable path first.".into();
            return;
        }
        let output = self.output_path();
        if let Some(parent) = output.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                self.error = format!("Cannot create output folder: {e}");
                return;
            }
        }
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-hide_banner", "-y", "-thread_queue_size", "512"]);

        match self.settings.mode {
            CaptureMode::Display => {
                cmd.args(["-f", "gdigrab"]);
                cmd.arg("-framerate").arg(self.settings.fps.to_string());
                cmd.arg("-draw_mouse").arg(if self.settings.show_cursor { "1" } else { "0" });
                cmd.args(["-i", "desktop"]);
            }
            CaptureMode::Window => {
                if self.settings.window_title.trim().is_empty() {
                    self.error = "Enter part of the target window title.".into();
                    return;
                }
                cmd.args(["-f", "gdigrab"]);
                cmd.arg("-framerate").arg(self.settings.fps.to_string());
                cmd.arg("-draw_mouse").arg(if self.settings.show_cursor { "1" } else { "0" });
                cmd.arg("-i").arg(format!("title={}", self.settings.window_title.trim()));
            }
            CaptureMode::Region => {
                if self.settings.region_w < 2 || self.settings.region_h < 2 {
                    self.error = "Region width and height must be at least 2 pixels.".into();
                    return;
                }
                cmd.args(["-f", "gdigrab"]);
                cmd.arg("-framerate").arg(self.settings.fps.to_string());
                cmd.arg("-draw_mouse").arg(if self.settings.show_cursor { "1" } else { "0" });
                cmd.arg("-offset_x").arg(self.settings.region_x.to_string());
                cmd.arg("-offset_y").arg(self.settings.region_y.to_string());
                cmd.arg("-video_size").arg(format!("{}x{}", self.settings.region_w, self.settings.region_h));
                cmd.args(["-i", "desktop"]);
            }
        }

        let has_audio = self.settings.system_audio || self.settings.microphone;
        if self.settings.system_audio {
            cmd.args(["-thread_queue_size", "512", "-f", "wasapi", "-loopback", "1", "-i", "default"]);
        }
        if self.settings.microphone {
            cmd.args(["-thread_queue_size", "512", "-f", "dshow", "-i"]);
            cmd.arg(format!("audio={}", self.settings.microphone_device));
        }

        let (preset, crf) = match self.settings.quality {
            Quality::Compact => ("ultrafast", "28"),
            Quality::Balanced => ("veryfast", "23"),
            Quality::High => ("fast", "19"),
        };
        cmd.args(["-c:v", "libx264", "-preset", preset, "-crf", crf, "-pix_fmt", "yuv420p"]);
        cmd.args(["-r", &self.settings.fps.to_string()]);
        if self.settings.system_audio && self.settings.microphone {
            cmd.args(["-filter_complex", "[1:a][2:a]amix=inputs=2:duration=longest:dropout_transition=2[aout]",
                      "-map", "0:v", "-map", "[aout]"]);
        } else if has_audio {
            cmd.args(["-map", "0:v", "-map", "1:a"]);
        } else {
            cmd.args(["-map", "0:v"]);
        }
        if has_audio {
            cmd.args(["-c:a", "aac", "-b:a", "160k"]);
        }
        cmd.arg("-max_muxing_queue_size").arg("1024");
        cmd.arg(&output);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());

        match cmd.spawn() {
            Ok(child) => {
                self.child = Some(child);
                self.started = Some(Instant::now());
                self.paused = false;
                self.last_output = Some(output);
                self.status = "Recording".into();
                self.save();
            }
            Err(e) => self.error = format!("Could not start FFmpeg: {e}. Check the FFmpeg path."),
        }
    }

    fn stop_recording(&mut self) {
        if let Some(mut child) = self.child.take() {
            #[cfg(windows)]
            if self.paused { let _ = process_resume(child.id()); }
            let _ = child.kill();
            let _ = child.wait();
        }
        self.started = None;
        self.paused = false;
        self.status = "Recording stopped".into();
    }

    fn toggle_pause(&mut self) {
        let Some(child) = self.child.as_ref() else { return; };
        #[cfg(windows)]
        {
            let result = if self.paused { process_resume(child.id()) } else { process_suspend(child.id()) };
            match result {
                Ok(()) => {
                    self.paused = !self.paused;
                    self.status = if self.paused { "Paused".into() } else { "Recording".into() };
                }
                Err(e) => self.error = format!("Pause/resume failed: {e}"),
            }
        }
        #[cfg(not(windows))]
        { self.error = "Pause/resume is currently implemented for Windows.".into(); }
    }

    fn save(&self) {
        if let Some(p) = config_path() {
            if let Some(parent) = p.parent() { let _ = fs::create_dir_all(parent); }
            if let Ok(data) = serde_json::to_vec_pretty(&self.settings) { let _ = fs::write(p, data); }
        }
    }

    fn poll_child(&mut self) {
        if let Some(child) = self.child.as_mut() {
            if let Ok(Some(_)) = child.try_wait() {
                self.child = None;
                self.started = None;
                self.paused = false;
                self.status = "FFmpeg exited".into();
            }
        }
    }
}

#[cfg(windows)]
fn process_handle(pid: u32) -> Result<windows_sys::Win32::Foundation::HANDLE, String> {
    use windows_sys::Win32::System::Threading::OpenProcess;
    const PROCESS_SUSPEND_RESUME: u32 = 0x0800;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    let h = unsafe { OpenProcess(PROCESS_SUSPEND_RESUME | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() { Err("Windows denied access to the recorder process".into()) } else { Ok(h) }
}
#[cfg(windows)]
fn process_suspend(pid: u32) -> Result<(), String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    let h = process_handle(pid)?;
    #[link(name = "ntdll")]
    unsafe extern "system" { fn NtSuspendProcess(process_handle: windows_sys::Win32::Foundation::HANDLE) -> i32; }
    let status = unsafe { NtSuspendProcess(h) };
    unsafe { CloseHandle(h); }
    if status < 0 { Err(format!("NTSTATUS {status:#x}")) } else { Ok(()) }
}
#[cfg(windows)]
fn process_resume(pid: u32) -> Result<(), String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    let h = process_handle(pid)?;
    #[link(name = "ntdll")]
    unsafe extern "system" { fn NtResumeProcess(process_handle: windows_sys::Win32::Foundation::HANDLE) -> i32; }
    let status = unsafe { NtResumeProcess(h) };
    unsafe { CloseHandle(h); }
    if status < 0 { Err(format!("NTSTATUS {status:#x}")) } else { Ok(()) }
}

fn config_path() -> Option<PathBuf> {
    ProjectDirs::from("com", "VORTEX", "Recorder").map(|p| p.config_dir().join("settings.json"))
}
fn load_settings() -> Settings {
    config_path().and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

impl eframe::App for VortexApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_child();
        ctx.request_repaint_after(Duration::from_millis(500));

        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(egui::RichText::new("VORTEX").strong().size(25.0).color(egui::Color32::from_rgb(125, 165, 255)));
                ui.label(egui::RichText::new("RECORDER").size(13.0).strong().color(egui::Color32::from_gray(170)));
                ui.add_space(16.0);
                let color = if self.is_recording() { egui::Color32::from_rgb(240, 75, 75) } else { egui::Color32::from_rgb(100, 190, 130) };
                ui.colored_label(color, if self.is_recording() { "● RECORDING" } else { "● READY" });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new("RUST  /  FFmpeg").small().color(egui::Color32::GRAY));
                });
            });
        });

        egui::SidePanel::left("navigation").resizable(false).default_width(155.0).show(ctx, |ui| {
            ui.add_space(12.0);
            for (i, label) in ["Studio", "Settings", "Recordings", "About"].iter().enumerate() {
                if ui.selectable_label(self.tab == i, format!("   {label}")).clicked() { self.tab = i; }
                ui.add_space(4.0);
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.separator();
                ui.label(egui::RichText::new("VORTEX 0.1.0").small().color(egui::Color32::GRAY));
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            match self.tab {
                0 => self.studio_ui(ui),
                1 => self.settings_ui(ui),
                2 => self.recordings_ui(ui),
                _ => self.about_ui(ui),
            }
        });
    }
}

impl VortexApp {
    fn studio_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Studio");
        ui.label("Configure your capture, then start recording.");
        ui.add_space(12.0);

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Capture source");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new("VIDEO INPUT").small().color(egui::Color32::GRAY));
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.settings.mode, CaptureMode::Display, "Display");
                ui.selectable_value(&mut self.settings.mode, CaptureMode::Window, "Window");
                ui.selectable_value(&mut self.settings.mode, CaptureMode::Region, "Region");
            });
            match self.settings.mode {
                CaptureMode::Window => {
                    ui.label("Window title (or a distinctive part of it)");
                    ui.text_edit_singleline(&mut self.settings.window_title);
                }
                CaptureMode::Region => {
                    ui.label("Capture rectangle in screen coordinates");
                    egui::Grid::new("region_grid").num_columns(4).show(ui, |ui| {
                        ui.label("X"); ui.add(egui::DragValue::new(&mut self.settings.region_x).range(0..=10000));
                        ui.label("Y"); ui.add(egui::DragValue::new(&mut self.settings.region_y).range(0..=10000)); ui.end_row();
                        ui.label("Width"); ui.add(egui::DragValue::new(&mut self.settings.region_w).range(2..=10000));
                        ui.label("Height"); ui.add(egui::DragValue::new(&mut self.settings.region_h).range(2..=10000)); ui.end_row();
                    });
                }
                CaptureMode::Display => { ui.label("Captures the full desktop using Windows GDI capture."); }
            }
            ui.checkbox(&mut self.settings.show_cursor, "Include mouse cursor");
        });

        ui.add_space(10.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("Recording profile");
            ui.horizontal(|ui| {
                ui.label("Frame rate");
                egui::ComboBox::from_id_salt("fps").selected_text(format!("{} FPS", self.settings.fps))
                    .show_ui(ui, |ui| { for fps in [15, 24, 30, 60] { ui.selectable_value(&mut self.settings.fps, fps, format!("{fps} FPS")); } });
                ui.add_space(16.0);
                ui.label("Quality");
                egui::ComboBox::from_id_salt("quality").selected_text(match self.settings.quality { Quality::Compact=>"Compact", Quality::Balanced=>"Balanced", Quality::High=>"High" })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.settings.quality, Quality::Compact, "Compact — smaller files");
                        ui.selectable_value(&mut self.settings.quality, Quality::Balanced, "Balanced — recommended");
                        ui.selectable_value(&mut self.settings.quality, Quality::High, "High — larger files");
                    });
            });
            ui.label("Encoder: H.264 software encoding (libx264) · Container: MKV");
        });

        ui.add_space(10.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("Audio");
            ui.checkbox(&mut self.settings.system_audio, "Capture desktop / system audio (WASAPI loopback)");
            ui.checkbox(&mut self.settings.microphone, "Capture microphone (DirectShow)");
            if self.settings.microphone {
                ui.horizontal(|ui| { ui.label("Device name"); ui.text_edit_singleline(&mut self.settings.microphone_device); });
                ui.label(egui::RichText::new("Use the exact FFmpeg DirectShow audio device name.").small().color(egui::Color32::GRAY));
            }
        });

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let enabled = !self.is_recording();
            if ui.add_enabled(enabled, egui::Button::new(egui::RichText::new("●  Start recording").strong()).fill(egui::Color32::from_rgb(170, 48, 58))).clicked() {
                self.start_recording();
            }
            if ui.add_enabled(self.is_recording(), egui::Button::new(if self.paused { "▶  Resume" } else { "Ⅱ  Pause" })).clicked() {
                self.toggle_pause();
            }
            if ui.add_enabled(self.is_recording(), egui::Button::new("■  Stop").fill(egui::Color32::from_rgb(65, 70, 82))).clicked() {
                self.stop_recording();
            }
        });
        ui.add_space(8.0);
        ui.label(format!("Status: {}", self.status));
        if let Some(start) = self.started {
            ui.label(format!("Session time: {:02}:{:02}:{:02}", start.elapsed().as_secs()/3600, (start.elapsed().as_secs()/60)%60, start.elapsed().as_secs()%60));
        }
        if let Some(path) = &self.last_output { ui.label(format!("Output: {}", path.display())); }
        if !self.error.is_empty() { ui.colored_label(egui::Color32::from_rgb(255, 110, 110), &self.error); }
    }

    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.label("Application and output configuration");
        ui.add_space(12.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("Output");
            ui.horizontal(|ui| {
                ui.label("Save recordings to");
                ui.text_edit_singleline(&mut self.settings.output_dir);
                if ui.button("Browse…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() { self.settings.output_dir = p.display().to_string(); }
                }
            });
            ui.horizontal(|ui| {
                ui.label("FFmpeg executable");
                ui.text_edit_singleline(&mut self.settings.ffmpeg_path);
                if ui.button("Locate…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("FFmpeg executable", &["exe"]).pick_file() {
                        self.settings.ffmpeg_path = p.display().to_string();
                    }
                }
            });
            ui.label("The default 'ffmpeg' works when FFmpeg is available on PATH.");
        });
        ui.add_space(10.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("Performance notes");
            ui.label("Compact uses x264 ultrafast / CRF 28. Balanced uses veryfast / CRF 23.");
            ui.label("High uses fast / CRF 19. Higher quality can increase CPU load and file size.");
            ui.label("For older CPUs, start with 720p or a smaller region at 30 FPS.");
        });
        if ui.button("Save settings").clicked() { self.save(); self.status = "Settings saved".into(); }
    }

    fn recordings_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Recordings");
        ui.label("Your saved recordings are stored in the selected output folder.");
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button("Open output folder").clicked() {
                let path = Path::new(&self.settings.output_dir);
                let _ = fs::create_dir_all(path);
                #[cfg(windows)] { let _ = Command::new("explorer").arg(path).spawn(); }
            }
            if ui.button("Change folder").clicked() {
                if let Some(p) = rfd::FileDialog::new().pick_folder() { self.settings.output_dir = p.display().to_string(); self.save(); }
            }
        });
        ui.add_space(8.0);
        let path = Path::new(&self.settings.output_dir);
        if path.exists() {
            if let Ok(entries) = fs::read_dir(path) {
                let mut items: Vec<_> = entries.flatten().filter(|e| e.path().extension().map(|x| x == "mkv" || x == "mp4").unwrap_or(false)).collect();
                items.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
                for item in items.iter().take(30) {
                    ui.horizontal(|ui| {
                        ui.label(item.file_name().to_string_lossy().to_string());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Open").clicked() {
                                #[cfg(windows)] { let _ = Command::new("explorer").arg(item.path()).spawn(); }
                            }
                        });
                    });
                }
            }
        } else { ui.label("No recordings folder yet."); }
    }

    fn about_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("About VORTEX Recorder");
        ui.label("A lightweight recording studio built with Rust, egui and FFmpeg.");
        ui.add_space(8.0);
        ui.label("Current build: 0.1.0 · Recording only");
        ui.label("Capture backend: FFmpeg gdigrab · Audio: WASAPI / DirectShow");
        ui.label("This is an early development build. It does not yet provide OBS-style scene composition, webcam overlays, replay buffer, filters, or multi-track audio routing.");
        ui.add_space(8.0);
        ui.label("FFmpeg is a separate dependency and must be installed by the user.");
    }
}

fn main() -> eframe::Result<()> {
    let mut style = egui::Style::default();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = egui::Color32::from_rgb(19, 22, 29);
    style.visuals.window_fill = egui::Color32::from_rgb(24, 28, 37);
    style.visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(38, 44, 56);
    style.visuals.selection.bg_fill = egui::Color32::from_rgb(65, 103, 180);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("VORTEX Recorder")
            .with_inner_size([940.0, 720.0])
            .with_min_inner_size([760.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native("VORTEX Recorder", options, Box::new(|cc| {
        cc.egui_ctx.set_style(style);
        Ok(Box::new(VortexApp::default()))
    }))
}
