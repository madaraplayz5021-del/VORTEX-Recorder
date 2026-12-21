# VORTEX Recorder (development build)

A Windows-first screen recorder written in Rust with an egui desktop interface and FFmpeg as the capture/encoding backend.

## Included in this build

- Full desktop capture
- Window capture by title text
- Custom rectangular capture region
- 15 / 24 / 30 / 60 FPS selection
- Compact / Balanced / High H.264 quality presets
- System audio loopback (FFmpeg WASAPI)
- Microphone capture through DirectShow
- Pause / resume by suspending the FFmpeg process on Windows
- Stop recording
- MKV output
- Recording folder browser and recent file listing
- Persistent settings

## Requirements

- Windows 10 or Windows 11
- Rust stable (install from https://rustup.rs/)
- FFmpeg build that includes `gdigrab`, `wasapi`, `dshow`, and `libx264`
- Microsoft C++ Build Tools may be required by Rust dependencies on a fresh machine

## Install FFmpeg

Download a Windows FFmpeg build from https://www.gyan.dev/ffmpeg/builds/ or https://ffmpeg.org/download.html.
Extract it and either:
1. Add the folder containing `ffmpeg.exe` to your Windows PATH, or
2. Open VORTEX > Settings > Locate and select `ffmpeg.exe`.

To verify, open Command Prompt and run:

```powershell
ffmpeg -hide_banner -devices
ffmpeg -hide_banner -encoders
```

Look for `gdigrab`, `wasapi`, `dshow`, and `libx264`.

## Build and run

Open PowerShell in this folder:

```powershell
cargo check
cargo run --release
```

Build a release executable:

```powershell
cargo build --release
```

The executable will be at:

`target\release\vortex-recorder.exe`

## Audio device names

For microphone capture, the DirectShow name must match FFmpeg's device name. List devices with:

```powershell
ffmpeg -list_devices true -f dshow -i dummy
```

Copy the exact microphone name into VORTEX > Studio > Audio.

System audio uses FFmpeg WASAPI loopback with the default playback endpoint. If your FFmpeg build does not expose WASAPI, disable system audio or install a build with WASAPI support.

## Performance suggestions for older PCs

For an older dual-core laptop:
- Start with 720p, 30 FPS, Balanced.
- If the game slows down, use Compact quality and 30 FPS.
- Record a smaller region when possible.
- Close browser tabs and other CPU-heavy applications.
- Avoid 60 FPS unless the machine can sustain it.

VORTEX does not promise a particular FPS or recording quality on every machine. The capture and encode load depends on resolution, frame rate, driver, codec and the workload being recorded.

## Important limitations in this development build

This is a functional starter recorder, not a feature-complete OBS replacement. Not yet included:
- Multiple scenes and layered source composition
- Webcam/image/text overlays
- Browser source
- Replay buffer / instant replay
- Audio filters, per-source mixer and separate audio tracks
- Hardware encoder selection
- Live preview
- Hotkeys and scheduled recording
- MP4 remuxing and crash-recovery finalization

Pause/resume suspends the FFmpeg process at OS level. This freezes capture and encoding during the pause; very long pauses or system pressure may affect recording continuity. Stop recording before shutting down Windows.

## Project structure

```text
VORTEX-Recorder/
├── Cargo.toml
├── README.md
├── build.ps1
└── src/
    └── main.rs
```

## Troubleshooting

**"Could not start FFmpeg"**  
Check the executable path in Settings. Try running `ffmpeg -version` in PowerShell.

**No system audio**  
Confirm your FFmpeg build has WASAPI support. Disable system audio to test video-only recording.

**Microphone not found**  
Run the DirectShow device-list command above and copy the exact device name.

**Black or missing capture**  
Try Display mode first. Window capture requires a matching window title. Some protected content cannot be captured.

**Recording has high CPU usage**  
Use Compact quality, reduce FPS, or capture a smaller region. H.264 software encoding can be demanding on older processors.
