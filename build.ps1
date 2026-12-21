$ErrorActionPreference = "Stop"
Write-Host "Checking Rust toolchain..."
cargo --version
Write-Host "Checking project..."
cargo check
Write-Host "Building VORTEX Recorder..."
cargo build --release
Write-Host ""
Write-Host "Build complete: target\release\vortex-recorder.exe" -ForegroundColor Green
