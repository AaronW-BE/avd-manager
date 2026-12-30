# AVD Manager

[![CI](https://github.com/AaronW-BE/avd-manager/actions/workflows/ci.yml/badge.svg)](https://github.com/AaronW-BE/avd-manager/actions/workflows/ci.yml)
[![Release](https://github.com/AaronW-BE/avd-manager/actions/workflows/release.yml/badge.svg)](https://github.com/AaronW-BE/avd-manager/releases)
[![License: Non-Commercial / No Redistribution](https://img.shields.io/badge/License-Non--Commercial%20%7C%20No%20Redistribution-red.svg)](./LICENSE)

English | [简体中文](./README.zh-CN.md)

---

A native GPU-rendered **Android Virtual Device (AVD) Manager** built in Rust with `eframe`/`egui`, `tokio`, and `tonic` gRPC. **Zero WebView / Zero Electron** — lightweight, fast, crisp on HiDPI displays, and embeds the Android Emulator screen directly inside the main application window.

## Features

- **AVD Lifecycle Management**
  - Auto-discovers installed AVDs and live running status (online/offline indicator, API/ABI, resolution, DPI, RAM, gRPC port, PID).
  - Supports **Embedded launch** (`-qt-hide-window -no-boot-anim`, keeps hardware GPU acceleration with the native AVD window hidden), **Cold boot** (`-no-snapshot-load`), **Standalone window launch**, **Graceful stop** (single-path `adb emu kill` with PID polling and timeout fallback), **Create** (`android emulator create`), and **Delete**.
- **Embedded Live Viewport & Input**
  - Streams `RGBA8888` frames over Android Emulator gRPC (`EmulatorController::streamScreenshot`) directly into a GPU texture.
  - Scales smoothly to any window size or HiDPI monitor without native window clipping.
  - Forwards mouse click/drag touch events (`sendTouch`), keyboard/text input (`sendKey`), and bottom hardware dock keys (Back, Home, Recents, Power, Volume +/-, Screenshot).
- **Snapshot / Checkpoint Management**
  - Scans `snapshots/` offline for size and modified timestamp.
  - Supports online save, rollback/load, delete, and offline **read-only snapshot boot** (`-snapshot <name> -no-snapshot-save`).
- **Display & HiDPI Configuration**
  - Visual editor for width, height, DPI, RAM, `showDeviceFrame`, and `window.scale` (auto-sanitizes invalid negative values like `-1.000000`).
  - Optional Windows `HIGHDPIAWARE` compatibility toggle (`HKCU\...\AppCompatFlags\Layers`).
  - Collapsible raw `config.ini` editor.
- **Debug Tools**
  - File picker and **drag-and-drop `.apk` installation** (`adb install -r`).
  - PNG screenshot export (live frame first, `adb exec-out screencap -p` fallback).
  - Built-in action log console, `emulator.log` viewer, `adb logcat` tail viewer, and one-click AVD folder opening.

## Download Prebuilt Releases

Download prebuilt archives from the [Releases](https://github.com/AaronW-BE/avd-manager/releases) page:

| Platform | Target | Archive |
| :--- | :--- | :--- |
| Windows (x64) | `x86_64-pc-windows-msvc` | `avd-manager-<tag>-windows-x86_64.zip` |
| Linux (x64) | `x86_64-unknown-linux-gnu` | `avd-manager-<tag>-linux-x86_64.tar.gz` |
| macOS (Apple Silicon) | `aarch64-apple-darwin` | `avd-manager-<tag>-macos-arm64.tar.gz` |
| macOS (Intel) | `x86_64-apple-darwin` | `avd-manager-<tag>-macos-x86_64.tar.gz` |

Verify downloads using the published `SHA256SUMS.txt` (see [SECURITY.md](./SECURITY.md)).

## Build from Source

Prerequisites: Rust stable toolchain (and on Linux: `libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev libgl1-mesa-dev libwayland-dev pkg-config`).

```bash
git clone https://github.com/AaronW-BE/avd-manager.git
cd avd-manager

cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

## Project Layout

```text
avd-manager/
├── .github/workflows/
│   ├── ci.yml                    # Cross-platform fmt, clippy & test CI
│   └── release.yml               # Multi-platform release build & SHA256 publish
├── proto/
│   └── emulator_controller.proto # Minimal wire-compatible gRPC proto subset
├── src/
│   ├── main.rs                   # Entrypoint, tokio runtime & viewport config
│   ├── sdk.rs                    # Cross-platform SDK/AVD scan & pid_*.ini discovery
│   ├── avd.rs                    # Lifecycle, safe stop sequence & HiDPI settings
│   ├── snapshot.rs               # Snapshot scan & adb emu snapshot commands
│   ├── grpc_client.rs            # gRPC screenshot stream & input forwarding
│   ├── debug_tools.rs            # APK install, screenshots, logs & folder opener
│   └── ui/                       # theme.rs, mod.rs, sidebar.rs, viewport.rs, inspector.rs, modals.rs
├── README.md                     # English documentation
├── README.zh-CN.md               # Simplified Chinese documentation
├── CONTRIBUTING.md               # Coding standards & contribution guide
├── SECURITY.md                   # Security policy & trust model
└── LICENSE                       # Non-commercial, no-redistribution license
```

## Documentation

- [简体中文文档（README.zh-CN.md）](./README.zh-CN.md)
- [Coding Standards & Contributing](./CONTRIBUTING.md)
- [Security Policy](./SECURITY.md)
- [License](./LICENSE)

## License

Copyright © 2026 AaronW-BE. All Rights Reserved.

This software is provided under a **Source-Available Non-Commercial & No-Redistribution License**. You may view, compile, and run it solely for personal, non-commercial study, research, and local testing. **Commercial use and any public or private redistribution of source code or binaries (original or modified) are strictly prohibited without prior written permission.** See [LICENSE](./LICENSE) for full terms.
