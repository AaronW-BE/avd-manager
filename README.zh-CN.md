# AVD Manager

[![CI](https://github.com/AaronW-BE/avd-manager/actions/workflows/ci.yml/badge.svg)](https://github.com/AaronW-BE/avd-manager/actions/workflows/ci.yml)
[![Release](https://github.com/AaronW-BE/avd-manager/actions/workflows/release.yml/badge.svg)](https://github.com/AaronW-BE/avd-manager/releases)
[![License: Non-Commercial / No Redistribution](https://img.shields.io/badge/License-Non--Commercial%20%7C%20No%20Redistribution-red.svg)](./LICENSE)

[English](./README.md) | 简体中文

---

基于 Rust（`eframe`/`egui` + `tokio` + `tonic` gRPC）构建的原生 GPU 渲染 **Android 虚拟机（AVD）管理器**。**零 WebView / 零 Electron 套壳**，体积小、启动快、高分屏清晰，并将模拟器画面直接嵌入本地主窗口。

## 核心功能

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

## 下载预编译版本

请前往 [Releases](https://github.com/AaronW-BE/avd-manager/releases) 页面下载对应平台的压缩包：

| 平台 | 目标三元组 | 压缩包 |
| :--- | :--- | :--- |
| Windows (x64) | `x86_64-pc-windows-msvc` | `avd-manager-<tag>-windows-x86_64.zip` |
| Linux (x64) | `x86_64-unknown-linux-gnu` | `avd-manager-<tag>-linux-x86_64.tar.gz` |
| macOS (Apple Silicon) | `aarch64-apple-darwin` | `avd-manager-<tag>-macos-arm64.tar.gz` |
| macOS (Intel) | `x86_64-apple-darwin` | `avd-manager-<tag>-macos-x86_64.tar.gz` |

下载后请使用同页提供的 `SHA256SUMS.txt` 校验完整性（详见 [SECURITY.md](./SECURITY.md)）。

## 从源码构建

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

## 项目结构

```text
avd-manager/
├── .github/workflows/
│   ├── ci.yml                    # 跨平台 fmt、clippy 与测试 CI
│   └── release.yml               # 多平台构建发布与 SHA256 校验和
├── proto/
│   └── emulator_controller.proto # 精简的 gRPC proto 协议子集
├── src/
│   ├── main.rs                   # 程序入口、tokio 运行时与窗口配置
│   ├── sdk.rs                    # 跨平台 SDK/AVD 扫描与 pid_*.ini 发现
│   ├── avd.rs                    # 生命周期、安全停止流程与 HiDPI 设置
│   ├── snapshot.rs               # 快照扫描与 adb emu snapshot 命令
│   ├── grpc_client.rs            # gRPC 截图流与输入事件转发
│   ├── debug_tools.rs            # APK 安装、截图、日志与目录打开
│   └── ui/                       # theme.rs、mod.rs、sidebar.rs、viewport.rs、inspector.rs、modals.rs
├── README.md                     # 英文文档
├── README.zh-CN.md               # 简体中文文档
├── CONTRIBUTING.md               # 编码规范与贡献指南
├── SECURITY.md                   # 安全说明与信任模型
└── LICENSE                       # 非商业、禁止私自分发许可协议
```

## 相关文档

- [English Documentation（README.md）](./README.md)
- [编码规范与贡献指南（CONTRIBUTING.md）](./CONTRIBUTING.md)
- [安全说明（SECURITY.md）](./SECURITY.md)
- [开源/使用许可（LICENSE）](./LICENSE)

## 许可说明

版权所有 © 2026 AaronW-BE。保留所有权利。

本仓库采用**非商业、禁止私自分发的源代码可见许可协议**。仅允许出于个人非商业目的的学习、研究与本地测试而查看、编译和运行。**未经版权持有人事先书面许可，严禁任何商业用途以及任何形式（公开或私下）的源代码或二进制文件分发。** 完整条款请参阅 [LICENSE](./LICENSE)。
