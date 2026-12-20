# Build the MSI: ssgg-gui.exe with ssgg.exe next to it. Tauri bundles every enabled bin target, so the developer
# helpers sit behind the `dev-tools` feature.
# Needs tauri-cli 2 (`cargo install tauri-cli --version 2.13.1 --locked`, the version bundle.yml uses) and WiX, which tauri-cli downloads itself.
# Set $env:RUSTFLAGS = '-Ctarget-cpu=x86-64' for generic x86-64 (.cargo/config.toml defaults to x86-64-v3).
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
cargo tauri build --features desktop --bundles msi -- --locked
if ($LASTEXITCODE -ne 0) { throw 'cargo tauri build failed' }
Get-ChildItem target/release/bundle/msi
