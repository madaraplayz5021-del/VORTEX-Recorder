# VORTEX Recorder 0.1

## Build (no local tools needed)
1. Extract the ZIP and create a GitHub repository.
2. Upload everything inside `VORTEX-Recorder`, including the `.github` and `.cargo` folders.
3. Open Actions > Build VORTEX > Run workflow.
4. Download the `VORTEX-Recorder-win64` artifact and unzip it.

## Run
Download a Windows FFmpeg build (gyan.dev "release essentials" or "release full"), extract it,
and put the full path to `ffmpeg.exe` in the FFmpeg box. Click Detect, then Record.

System audio needs a DirectShow loopback device such as "Stereo Mix" or a virtual audio cable.

## Features
| Status | Features |
|---|---|
| Implemented | All-screens, monitor, window, region capture; pause/resume; FPS, height, CRF; cursor; up to 2 audio tracks; encoder detection; MP4/MKV; presets; timer; manual recovery |
| Partial | System audio (needs loopback device); AMD hardware encoders (fixed 5 Mbps) |
| Not implemented | Preview, scenes, sources, overlays, webcam, transitions, audio meters and mute, screenshots, replay buffer, hotkeys, tray, scheduling, history, saved settings, performance monitor, countdown, extra pages |

Next milestones: saved settings and hotkeys, native WASAPI loopback, then preview and scenes.

## Troubleshooting
- FFmpeg not found: use the full path, then Detect.
- Monitor mode fails: use All screens or Region (your driver may lack Desktop Duplication).
- Window mode fails or is black: match the title exactly, or use Region.
- Choppy video: use Low-End, 24 or 15 FPS, and libx264.
- Actions build fails: open the failed step and copy the first `error` lines.
