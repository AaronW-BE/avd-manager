# Coding Standards & Contributing / 编码规范与贡献指南

[English](#english) | [中文](#中文)

> **License Note / 许可提示**: All source code and contributions are governed by the non-commercial, no-redistribution [LICENSE](./LICENSE). Please read it before contributing.

---

## English

### 1. Formatting & Static Analysis

All code must pass the following checks (enforced automatically by CI):

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

- Formatting follows [`rustfmt.toml`](./rustfmt.toml) (`edition = "2021"`, `max_width = 100`, 4 spaces, LF line endings) and [`.editorconfig`](./.editorconfig).
- Zero warnings policy: do not leave unused imports, variables, or unresolved compiler/clippy warnings. Only use `#[allow(dead_code)]` with clear justification for intentionally reserved fields.

### 2. Error Handling & Safety

- Prefer `anyhow::Result<T>` with `.with_context(...)` for application/backend errors; avoid `.unwrap()` or `.expect()` in runtime code paths (acceptable only in tests or guaranteed startup invariants).
- Always validate untrusted/external data (e.g., `pid_*.ini` fields, `config.ini` numeric values, `window.scale` ranges, RGBA buffer lengths).
- Never pass dynamic strings through a shell (`cmd /c`, `sh -c`). Always invoke subprocesses via `std::process::Command::args`.
- Never log or persist secrets (such as `grpc.token`).

### 3. Cross-Platform Discipline

- Gate platform-specific dependencies under `[target.'cfg(...)'.dependencies]` in `Cargo.toml` (e.g., `winreg` is Windows-only).
- Gate OS-specific behavior cleanly with `cfg!(windows)` / `#[cfg(target_os = "...")]` (file openers, binary extensions, SDK discovery paths, PID liveness checks, CJK font paths).
- Use `crate::sdk::user_home_dir()` instead of hardcoding `USERPROFILE` or `HOME`.

### 4. UI & Architecture Conventions

- Keep UI code (`src/ui/`) thin and non-blocking: offload subprocess calls (`adb`, `android`, `avdmanager`), disk scans, and blocking operations to `tokio::task::spawn_blocking` and communicate back via `AppEvent`.
- Centralize all colors, spacing, typography, headers, cards, pills, and buttons in [`src/ui/theme.rs`](./src/ui/theme.rs). Avoid hardcoded colors or emoji glyphs inside UI views (use crisp text and vector painter primitives).
- Use explicit `f32` suffixes where needed for `egui::Stroke::new` (e.g., `1.0_f32`).
- Keep `src/sdk.rs`, `src/avd.rs`, `src/snapshot.rs`, `src/grpc_client.rs`, and `src/debug_tools.rs` cleanly separated and covered by unit tests for parsing/mapping logic.
- Mark live emulator end-to-end tests with `#[ignore]` so CI stays fast and deterministic.

### 5. Git Commit Convention

Use [Conventional Commits](https://www.conventionalcommits.org/):

- `feat:` new feature
- `fix:` bug fix
- `docs:` documentation updates
- `ci:` CI/CD workflow changes
- `refactor:` refactoring without behavior change
- `chore:` maintenance / tooling

---

## 中文

### 1. 格式化与静态检查

所有代码提交前必须通过以下检查（GitHub Actions CI 会自动校验）：

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

- 代码格式遵循 [`rustfmt.toml`](./rustfmt.toml)（Rust 2021、最大行宽 `100`、4 空格缩进、LF 换行）与 [`.editorconfig`](./.editorconfig)。
- 零警告原则：禁止遗留无用导入、变量或编译器/Clippy 警告。仅在确有预留用途时添加 `#[allow(dead_code)]`。

### 2. 错误处理与安全规范

- 业务与后端逻辑统一使用 `anyhow::Result<T>` 并附带 `.with_context(...)`；运行路径避免 `.unwrap()` / `.expect()`（仅允许出现在测试或启动期不可恢复不变量中）。
- 严格校验外部输入与解析值（如 `pid_*.ini`、`config.ini` 数值、`window.scale` 范围、RGBA 帧缓冲区长度等）。
- 严禁通过 Shell（`cmd /c`、`sh -c`）拼接执行外部命令；一律使用 `std::process::Command::args` 传参。
- 严禁将敏感信息（如 `grpc.token`）写入日志或持久化文件。

### 3. 跨平台规范

- 平台专属依赖必须放在 `Cargo.toml` 的 `[target.'cfg(...)'.dependencies]` 下（例如 `winreg` 仅限 Windows）。
- 平台差异统一通过 `cfg!(windows)` / `#[cfg(target_os = "...")]` 隔离（如打开目录命令、可执行文件后缀、SDK/AVD 路径、进程存活检查、中文字体候选列表）。
- 获取用户主目录请统一调用 `crate::sdk::user_home_dir()`，不要硬编码 `USERPROFILE` 或 `HOME`。

### 4. UI 与模块架构规范

- UI 层（`src/ui/`）保持轻量且不阻塞渲染线程：所有耗时子进程调用（`adb`、`android`、`avdmanager`）与磁盘操作放到 `tokio::task::spawn_blocking`，通过 `AppEvent` 回传主线程。
- 颜色、间距、字号、顶栏、卡片、胶囊标签和按钮统一收口到 [`src/ui/theme.rs`](./src/ui/theme.rs)；界面中避免硬编码色值和易乱码的 emoji，优先使用纯文本与矢量绘制图标。
- `egui::Stroke::new` 参数使用显式 `f32` 字面量（如 `1.0_f32`）。
- 保持 `sdk.rs`、`avd.rs`、`snapshot.rs`、`grpc_client.rs`、`debug_tools.rs` 职责单一，核心解析与坐标映射逻辑需附带单元测试。
- 依赖本地真实模拟器的端到端联调测试统一标记 `#[ignore]`，确保 CI 可无模拟器稳定通过。

### 5. 提交信息规范

采用 [Conventional Commits](https://www.conventionalcommits.org/) 格式：

- `feat:` 新增功能
- `fix:` 修复问题
- `docs:` 文档更新
- `ci:` CI/CD 工作流变更
- `refactor:` 重构（不改变外部行为）
- `chore:` 日常维护 / 工具链调整
