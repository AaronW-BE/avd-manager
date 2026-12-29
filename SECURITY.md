# Security Policy / 安全说明

[English](#english) | [中文](#中文)

---

## English

### Supported Versions

Only the latest release on the `main` branch and the most recent tagged release receive security updates.

### Reporting a Vulnerability

**Please do NOT open a public GitHub Issue for security vulnerabilities.**

Instead, please report suspected vulnerabilities privately via **GitHub Security Advisories** on this repository:
<https://github.com/AaronW-BE/avd-manager/security/advisories/new>

Please include:
- A clear description of the issue and potential impact.
- Reproduction steps or a minimal proof of concept.
- Your OS, Android Emulator version, and `avd-manager` version.

### Security Architecture & Trust Model

- **Local-only gRPC communication**: The embedded viewport connects strictly to `http://127.0.0.1:<grpc.port>` (loopback only) using the per-session Bearer JWT/token read from the running emulator's `pid_*.ini` file. Tokens are never written to logs, config files, or sent over any external network.
- **No telemetry or external network calls**: `avd-manager` does not collect analytics, phone home, or make outbound internet connections on its own. (Creating a new AVD invokes the official `android` CLI, which downloads Google system images directly.)
- **Shell-free subprocess execution**: External binaries (`emulator`, `adb`, `android`, `avdmanager`, `taskkill`) are launched with explicit argument arrays (`std::process::Command::args`), avoiding shell command injection.
- **Scoped Windows Registry modification**: The optional `HIGHDPIAWARE` compatibility toggle writes only to `HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers` (current user only; no administrator privileges required). It can be removed at any time via the UI checkbox.
- **File operations**: AVD deletion and snapshot removal act directly on local directories under the detected `avd_home`. Always back up important data before deleting AVDs or snapshots.
- **APK installation trust**: Dragging and dropping an `.apk` executes `adb install -r` directly against the selected running emulator. Only install APK files from sources you trust.
- **Verifying downloaded binaries**: Always verify release archives against the published `SHA256SUMS.txt` file attached to each GitHub Release.
  - Windows (PowerShell): `Get-FileHash .\avd-manager-*.zip -Algorithm SHA256`
  - Linux: `sha256sum -c SHA256SUMS.txt --ignore-missing`
  - macOS: `shasum -a 256 -c SHA256SUMS.txt`

---

## 中文

### 支持的版本

目前仅针对 `main` 分支最新代码及最新发布的 Release 版本提供安全更新。

### 漏洞上报方式

**请勿在公开的 GitHub Issue 中提交安全漏洞细节。**

请通过本仓库的 **GitHub Security Advisories** 私密通道报告安全问题：
<https://github.com/AaronW-BE/avd-manager/security/advisories/new>

报告时请尽量提供：
- 问题描述及潜在影响范围。
- 复现步骤或最小验证示例（PoC）。
- 您的操作系统版本、Android Emulator 版本与 `avd-manager` 版本。

### 安全架构与信任边界

- **仅限本地回环 gRPC 通信**：内嵌画面与控制流仅连接 `http://127.0.0.1:<grpc.port>`（本机 loopback 地址），并使用从当前运行模拟器 `pid_*.ini` 中读取的会话级 `Bearer` Token 进行鉴权。Token 不会被写入日志、配置文件或发送到任何外部网络。
- **无遥测、无主动联网**：`avd-manager` 本身不包含任何数据上报、埋点或外部网络请求逻辑。（仅在点击“新建 AVD”时调用官方 `android` CLI，由官方 CLI 下载系统镜像。）
- **无 Shell 子进程调用**：所有外部命令（`emulator`、`adb`、`android`、`avdmanager`、`taskkill`）均通过 `std::process::Command::args` 显式参数数组调用，避免命令注入风险。
- **最小权限注册表修改（仅 Windows）**：可选的 `HIGHDPIAWARE` 高分屏修复仅修改当前用户键 `HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers`，无需管理员权限，并可随时在界面中取消勾选移除。
- **本地文件操作提示**：删除 AVD 或快照会直接删除对应本地目录，操作前请确认无重要未备份数据。
- **APK 安装信任提示**：拖拽 `.apk` 到窗口会直接执行 `adb install -r` 安装至当前选中的运行中虚拟机，请仅安装来源可信的 APK 文件。
- **校验 Release 安装包完整性**：下载 Release 产物后，建议使用同页附带的 `SHA256SUMS.txt` 校验文件哈希：
  - Windows (PowerShell)：`Get-FileHash .\avd-manager-*.zip -Algorithm SHA256`
  - Linux：`sha256sum -c SHA256SUMS.txt --ignore-missing`
  - macOS：`shasum -a 256 -c SHA256SUMS.txt`
