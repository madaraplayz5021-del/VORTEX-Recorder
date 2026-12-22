use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

#[derive(Clone, Copy, PartialEq)]
pub enum Source {
    Desktop,
    Monitor,
    Window,
    Region,
}

#[derive(Clone)]
pub struct Config {
    pub ffmpeg: String,
    pub out_dir: String,
    pub source: Source,
    pub monitor: u32,
    pub window: String,
    pub region: [i32; 4],
    pub fps: u32,
    pub height: u32,
    pub cursor: bool,
    pub encoder: String,
    pub crf: u32,
    pub audio: [String; 2],
    pub mp4: bool,
}

pub fn ffmpeg(path: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(path);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    c.args(["-hide_banner", "-y"]);
    c
}

fn video_input(c: &Config) -> Vec<String> {
    let mouse = u8::from(c.cursor);
    if c.source == Source::Monitor {
        let graph = format!(
            "ddagrab=output_idx={}:framerate={}:draw_mouse={mouse},hwdownload,format=bgra",
            c.monitor, c.fps
        );
        return vec!["-f".into(), "lavfi".into(), "-i".into(), graph];
    }
    let mut a: Vec<String> = ["-f", "gdigrab", "-thread_queue_size", "512"]
        .map(String::from)
        .to_vec();
    a.extend([
        "-framerate".into(),
        c.fps.to_string(),
        "-draw_mouse".into(),
        mouse.to_string(),
    ]);
    if c.source == Source::Region {
        let [x, y, w, h] = c.region;
        a.extend([
            "-offset_x".into(),
            x.to_string(),
            "-offset_y".into(),
            y.to_string(),
        ]);
        a.extend(["-video_size".into(), format!("{w}x{h}")]);
    }
    let input = if c.source == Source::Window {
        format!("title={}", c.window)
    } else {
        "desktop".into()
    };
    a.extend(["-i".into(), input]);
    a
}

pub fn record_args(c: &Config, out: &Path) -> Vec<String> {
    let mut a = video_input(c);
    let devices: Vec<&String> = c.audio.iter().filter(|d| !d.is_empty()).collect();
    for d in &devices {
        a.extend(["-f", "dshow", "-thread_queue_size", "512", "-i"].map(String::from));
        a.push(format!("audio={d}"));
    }
    a.extend(["-map".into(), "0:v".into()]);
    for i in 1..=devices.len() {
        a.extend(["-map".into(), format!("{i}:a")]);
    }
    let scale = if c.height == 0 {
        "crop=trunc(iw/2)*2:trunc(ih/2)*2".into()
    } else {
        format!("scale=-2:{}", c.height)
    };
    a.extend([
        "-vf".into(),
        scale,
        "-c:v".into(),
        c.encoder.clone(),
        "-pix_fmt".into(),
        "yuv420p".into(),
    ]);
    let q = c.crf.to_string();
    match c.encoder.as_str() {
        "libx264" | "libx265" => a.extend(["-preset".into(), "ultrafast".into(), "-crf".into(), q]),
        "libsvtav1" => a.extend(["-preset".into(), "12".into(), "-crf".into(), q]),
        _ => a.extend(["-b:v".into(), "5M".into()]),
    }
    a.extend(["-c:a", "aac", "-b:a", "160k"].map(String::from));
    a.push(out.to_string_lossy().into_owned());
    a
}

pub fn start(c: &Config, session: &Path, index: usize) -> Result<Child, String> {
    fs::create_dir_all(session).map_err(|e| e.to_string())?;
    let log = fs::File::create(session.join("ffmpeg.log")).map_err(|e| e.to_string())?;
    ffmpeg(&c.ffmpeg)
        .args(record_args(c, &session.join(format!("seg{index:03}.mkv"))))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .map_err(|e| format!("Cannot run FFmpeg: {e}"))
}

pub fn stop(mut child: Child) {
    if let Some(mut pipe) = child.stdin.take() {
        let _ = pipe.write_all(b"q\n");
    }
    let _ = child.wait();
}

/// Joins the segments without re-encoding. Segments are kept if this fails.
pub fn finalize(ff: &str, session: &Path, mp4: bool) -> Result<PathBuf, String> {
    let mut segs: Vec<PathBuf> = fs::read_dir(session)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "mkv") && p.metadata().is_ok_and(|m| m.len() > 0)
        })
        .collect();
    segs.sort();
    if segs.is_empty() {
        return Err(format!(
            "Nothing was recorded. See {}",
            session.join("ffmpeg.log").display()
        ));
    }
    let list: String = segs
        .iter()
        .map(|p| {
            format!(
                "file '{}'\n",
                p.file_name().unwrap_or_default().to_string_lossy()
            )
        })
        .collect();
    fs::write(session.join("list.txt"), list).map_err(|e| e.to_string())?;
    let name = session
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .trim_start_matches('.')
        .to_string();
    let out = session.with_file_name(format!("{name}.{}", if mp4 { "mp4" } else { "mkv" }));
    let status = ffmpeg(ff)
        .args(["-f", "concat", "-safe", "0", "-i"])
        .arg(session.join("list.txt"))
        .args(["-map", "0", "-c", "copy"])
        .arg(&out)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!(
            "Saving failed; segments are in {}",
            session.display()
        ));
    }
    let _ = fs::remove_dir_all(session);
    Ok(out)
}

/// Keeps only encoders that really encode a frame on this PC.
pub fn working_encoders(ff: &str) -> Vec<String> {
    [
        "libx264",
        "libx265",
        "libsvtav1",
        "h264_amf",
        "hevc_amf",
        "av1_amf",
    ]
    .into_iter()
    .filter(|enc| {
        ffmpeg(ff)
            .args([
                "-f",
                "lavfi",
                "-i",
                "color=s=640x360",
                "-frames:v",
                "1",
                "-pix_fmt",
                "yuv420p",
                "-c:v",
                enc,
                "-f",
                "null",
                "-",
            ])
            .output()
            .is_ok_and(|o| o.status.success())
    })
    .map(String::from)
    .collect()
}

pub fn audio_devices(ff: &str) -> Vec<String> {
    let Ok(o) = ffmpeg(ff)
        .args(["-list_devices", "true", "-f", "dshow", "-i", "dummy"])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&o.stderr)
        .lines()
        .filter(|l| l.contains("(audio)"))
        .filter_map(|l| l.split('"').nth(1).map(String::from))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_region_args_with_two_audio_tracks() {
        let c = Config {
            ffmpeg: "ffmpeg".into(),
            out_dir: ".".into(),
            source: Source::Region,
            monitor: 0,
            window: String::new(),
            region: [1, 2, 640, 480],
            fps: 30,
            height: 720,
            cursor: true,
            encoder: "libx264".into(),
            crf: 26,
            audio: ["Mic".into(), "Mix".into()],
            mp4: true,
        };
        let a = record_args(&c, Path::new("o.mkv")).join(" ");
        assert!(a.contains("-video_size 640x480"));
        assert!(a.contains("-map 2:a"));
    }
}
