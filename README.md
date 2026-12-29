# AVD Manager

[![CI](https://github.com/AaronW-BE/avd-manager/actions/workflows/ci.yml/badge.svg)](https://github.com/AaronW-BE/avd-manager/actions/workflows/ci.yml)
[![Release](https://github.com/AaronW-BE/avd-manager/actions/workflows/release.yml/badge.svg)](https://github.com/AaronW-BE/avd-manager/releases)
[![License: Non-Commercial / No Redistribution](https://img.shields.io/badge/License-Non--Commercial%20%7C%20No%20Redistribution-red.svg)](./LICENSE)

[English](#english) | [中文](#中文)

---

## English

A native GPU-rendered **Android Virtual Device (AVD) Manager** built in Rust with `eframe`/`egui`, `tokio`, and `tonic` gRPC. **Zero WebView / Zero Electron** — lightweight, fast, crisp on HiDPI displays, and embeds the Android Emulator screen directly inside the main application window.

### Features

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

### Download Prebuilt Releases

Download prebuilt archives from the [Releases](https://github.com/AaronW-BE/avd-manager/releases) page:

| Platform | Target | Archive |
| :--- | :--- | :--- |
| Windows (x64) | `x86_64-pc-windows-msvc` | `avd-manager-<tag>-windows-x86_64.zip` |
| Linux (x64) | `x86_64-unknown-linux-gnu` | `avd-manager-<tag>-linux-x86_64.tar.gz` |
| macOS (Apple Silicon) | `aarch64-apple-darwin` | `avd-manager-<tag>-macos-arm64.tar.gz` |
| macOS (Intel) | `x86_64-apple-darwin` | `avd-manager-<tag>-macos-x86_64.tar.gz` |

Verify downloads using the published `SHA256SUMS.txt` (see [SECURITY.md](./SECURITY.md)).

### Build from Source

Prerequisites: Rust stable toolchain (and on Linux: `libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev libgl1-mesa-dev libwayland-dev pkg-config`).

```bash
git clone https://github.com/AaronW-BE/avd-manager.git
cd avd-manager

cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

### Project Layout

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
│   └── ui/                       # theme.rs, mod.rs, sidebar.rs, viewport.rs, inspector.rs
├── CONTRIBUTING.md               # Coding standards & contribution guide
├── SECURITY.md                   # Security policy & trust model
└── LICENSE                       # Non-commercial, no-redistribution license
```

### Documentation

- [Coding Standards & Contributing](./CONTRIBUTING.md)
- [Security Policy](./SECURITY.md)
- [License](./LICENSE)

### License

Copyright © 2026 AaronW-BE. All Rights Reserved.

This software is provided under a **Source-Available Non-Commercial & No-Redistribution License**. You may view, compile, and run it solely for personal, non-commercial study, research, and local testing. **Commercial use and any public or private redistribution of source code or binaries (original or modified) are strictly prohibited without prior written permission.** See [LICENSE](./LICENSE) for full terms.

---

## 中文

基于 Rust（`eframe`/`egui` + `tokio` + `tonic` gRPC）构建的原生 GPU 渲染 **Android 虚拟机（AVD）管理器**。**零 WebView / 零 Electron 套壳**，体积小、启动快、高分屏清晰，并将模拟器画面直接嵌入本地主窗口。

### 核心功能

- **AVD 生命周期管理**
  - 自动扫描本地 AVD 与运行状态（在线/离线指示、API/ABI、分辨率、DPI、RAM、gRPC 端口、PID）。
  - 支持 **嵌入启动**（`-qt-hide-window -no-boot-anim`，保留硬件 GPU 加速并隐藏原生 AVD 窗口）、**冷启动**（`-no-snapshot-load`）、**独立窗口启动**、**优雅停止**（单路径 `adb emu kill` + 进程退出轮询与超时强杀兜底）、**创建**（调用 `android emulator create`）与**删除**。
- **内嵌实时画面与交互**
  - 通过 Android Emulator gRPC `EmulatorController::streamScreenshot`（`RGBA8888`）拉取实时帧并渲染到 GPU 纹理。
  - 等比缩放适配任意窗口尺寸与高分屏，告别模拟器自带窗口溢出裁切。
  - 支持鼠标点击/拖拽触控映射（`sendTouch`）、视口聚焦后键盘/文本输入（`sendKey`）及底部浮动硬件按键栏（返回、主页、多任务、电源、音量±、截屏保存）。
- **快照 / 检查点管理**
  - 离线扫描 `snapshots/` 目录体积与修改时间。
  - 在线保存、回滚加载、删除；离线支持**只读快照启动**（`-snapshot <name> -no-snapshot-save`）与目录删除。
- **高分屏与配置编辑**
  - 可视化编辑分辨率、DPI、内存、`showDeviceFrame`、`window.scale`（自动过滤如 `-1.000000` 等无效负值缩放）。
  - 可选 Windows `HIGHDPIAWARE` 兼容修复（仅修改当前用户注册表 `HKCU\...\AppCompatFlags\Layers`）。
  - 内置可折叠的原始 `config.ini` 编辑器。
- **调试工具**
  - 选择或**直接拖拽 `.apk` 到窗口**即可安装（`adb install -r`）。
  - 优先从当前实时帧无损导出 PNG 截图（或回退 `adb exec-out screencap -p`）。
  - 内置操作日志控制台、`emulator.log` / `adb logcat` 查看器及一键打开 AVD 目录。

### 下载预编译版本

请前往 [Releases](https://github.com/AaronW-BE/avd-manager/releases) 页面下载对应平台的压缩包：

| 平台 | 目标三元组 | 压缩包 |
| :--- | :--- | :--- |
| Windows (x64) | `x86_64-pc-windows-msvc` | `avd-manager-<tag>-windows-x86_64.zip` |
| Linux (x64) | `x86_64-unknown-linux-gnu` | `avd-manager-<tag>-linux-x86_64.tar.gz` |
| macOS (Apple Silicon) | `aarch64-apple-darwin` | `avd-manager-<tag>-macos-arm64.tar.gz` |
| macOS (Intel) | `x86_64-apple-darwin` | `avd-manager-<tag>-macos-x86_64.tar.gz` |

下载后请使用同页提供的 `SHA256SUMS.txt` 校验完整性（详见 [SECURITY.md](./SECURITY.md)）。

### 从源码构建

前置条件：Rust stable 工具链（Linux 下需额外安装 `libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev libgl1-mesa-dev libwayland-dev pkg-config`）。

> Windows 提示：若 Rust 工具链未加入默认 `PATH`，执行前可先运行 `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"`。

```bash
git clone https://github.com/AaronW-BE/avd-manager.git
cd avd-manager

cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

### 相关文档

- [编码规范与贡献指南（CONTRIBUTING.md）](./CONTRIBUTING.md)
- [安全说明（SECURITY.md）](./SECURITY.md)
- [开源/使用许可（LICENSE）](./LICENSE)

### 许可说明

版权所有 © 2026 AaronW-BE。保留所有权利。

本仓库采用**非商业、禁止私自分发的源代码可见许可协议**。仅允许出于个人非商业目的的学习、研究与本地测试而查看、编译和运行。**未经版权持有人事先书面许可，严禁任何商业用途以及任何形式（公开或私下）的源代码或二进制文件分发。** 完整条款请参阅 [LICENSE](./LICENSE)。
