mod inspector;
mod modals;
mod sidebar;
pub mod theme;
mod viewport;

use crate::avd::{self, StartOptions};
use crate::debug_tools;
use crate::grpc_client::GrpcStreamHandle;
use crate::sdk::{AvdInfo, SdkEnv};
use crate::snapshot::{self, SnapshotInfo};
use chrono::Local;
use eframe::egui;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub enum InspectorTab {
    Snapshots,
    DisplayConfig,
    DebugTools,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewportMode {
    Single,
    MultiGrid,
}

pub struct ViewportSession {
    pub stream: GrpcStreamHandle,
    pub screen_tex: Option<egui::TextureHandle>,
    pub last_frame_seq: Option<u32>,
    pub last_fps: f32,
    pub is_dragging_touch: bool,
}

pub struct EditAvdModalState {
    pub original_name: String,
    pub new_name: String,
    pub display_name: String,
    pub width: String,
    pub height: String,
    pub density: String,
    pub initial_orientation: String,
    pub show_device_frame: bool,
    pub window_scale: f32,
    pub cpu_cores: String,
    pub ram_mb: String,
    pub vm_heap_mb: String,
    pub data_partition: String,
    pub sdcard_size: String,
    pub gpu_mode: String,
    pub fast_boot: bool,
    pub keyboard: bool,
    pub camera_front: String,
    pub camera_back: String,
    pub network_speed: String,
    pub network_latency: String,
    pub is_running: bool,
    pub error: Option<String>,
}

impl EditAvdModalState {
    pub fn from_avd(avd: &AvdInfo) -> Self {
        Self {
            original_name: avd.name.clone(),
            new_name: avd.name.clone(),
            display_name: avd.display_name.clone(),
            width: avd.width.to_string(),
            height: avd.height.to_string(),
            density: avd.density.to_string(),
            initial_orientation: avd.initial_orientation.clone(),
            show_device_frame: avd.show_device_frame,
            window_scale: avd.window_scale,
            cpu_cores: avd.cpu_cores.to_string(),
            ram_mb: avd.ram_mb.to_string(),
            vm_heap_mb: avd.vm_heap_mb.to_string(),
            data_partition: avd.data_partition.clone(),
            sdcard_size: avd.sdcard_size.clone(),
            gpu_mode: avd.gpu_mode.clone(),
            fast_boot: avd.fast_boot,
            keyboard: avd.keyboard,
            camera_front: avd.camera_front.clone(),
            camera_back: avd.camera_back.clone(),
            network_speed: avd.network_speed.clone(),
            network_latency: avd.network_latency.clone(),
            is_running: avd.running.is_some(),
            error: None,
        }
    }
}

pub struct CloneAvdModalState {
    pub source_name: String,
    pub new_name: String,
    pub include_snapshots: bool,
    pub error: Option<String>,
}

pub enum AppEvent {
    Log(String),
    RefreshAvds,
    RefreshSnapshots,
    SelectAvd(String),
    EmulatorLogLoaded(String),
    TaskFinished { label: String, ok: bool },
    StopFinished { avd_name: String, ok: bool },
}

pub struct DisplayForm {
    pub avd_name: String,
    pub width: String,
    pub height: String,
    pub density: String,
    pub ram_mb: String,
    pub show_device_frame: bool,
    pub window_scale: f32,
    pub raw_config_ini: String,
}

impl DisplayForm {
    pub fn from_avd(avd: &AvdInfo) -> Self {
        let raw_config_ini = avd::read_raw_config_ini(&avd.avd_dir).unwrap_or_default();
        Self {
            avd_name: avd.name.clone(),
            width: avd.width.to_string(),
            height: avd.height.to_string(),
            density: avd.density.to_string(),
            ram_mb: avd.ram_mb.to_string(),
            show_device_frame: avd.show_device_frame,
            window_scale: avd.window_scale,
            raw_config_ini,
        }
    }
}

pub struct AvdManagerApp {
    pub runtime: tokio::runtime::Runtime,
    pub egui_ctx: egui::Context,
    pub sdk: SdkEnv,
    pub avds: Vec<AvdInfo>,
    pub selected_avd: Option<String>,
    pub snapshots: Vec<SnapshotInfo>,
    pub new_snapshot_name: String,
    pub inspector_tab: InspectorTab,
    pub display_form: Option<DisplayForm>,
    pub high_dpi_fix: bool,

    // Multi-AVD embedded viewport state
    pub sessions: BTreeMap<String, ViewportSession>,
    pub focused_avd: Option<String>,
    pub viewport_mode: ViewportMode,
    pub multi_grid_columns: usize,
    pub sync_broadcast_input: bool,
    pub stopping_avds: BTreeSet<String>,

    // Layout state
    pub show_left_sidebar: bool,
    pub show_right_inspector: bool,

    // Modals & UI helpers
    pub show_create_modal: bool,
    pub create_profile_idx: usize,
    pub confirm_delete_avd: Option<String>,
    pub edit_modal: Option<EditAvdModalState>,
    pub clone_modal: Option<CloneAvdModalState>,
    pub busy_task: Option<String>,

    // Logs
    pub action_logs: Vec<String>,
    pub emulator_log_view: String,

    // Async messaging & timers
    pub event_tx: mpsc::UnboundedSender<AppEvent>,
    pub event_rx: mpsc::UnboundedReceiver<AppEvent>,
    last_poll: Instant,
}

impl AvdManagerApp {
    pub fn new(runtime: tokio::runtime::Runtime, egui_ctx: egui::Context) -> Self {
        let sdk = SdkEnv::detect();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let high_dpi_fix = avd::get_high_dpi_fix(&sdk);
        let avds = sdk.scan_avds();
        let selected_avd = avds.first().map(|a| a.name.clone());

        let mut app = Self {
            runtime,
            egui_ctx,
            sdk,
            avds,
            selected_avd,
            snapshots: Vec::new(),
            new_snapshot_name: "clean_state".to_string(),
            inspector_tab: InspectorTab::Snapshots,
            display_form: None,
            high_dpi_fix,
            sessions: BTreeMap::new(),
            focused_avd: None,
            viewport_mode: ViewportMode::Single,
            multi_grid_columns: 0,
            sync_broadcast_input: false,
            stopping_avds: BTreeSet::new(),
            show_left_sidebar: true,
            show_right_inspector: true,
            show_create_modal: false,
            create_profile_idx: 0,
            confirm_delete_avd: None,
            edit_modal: None,
            clone_modal: None,
            busy_task: None,
            action_logs: Vec::new(),
            emulator_log_view: String::new(),
            event_tx,
            event_rx,
            last_poll: Instant::now() - Duration::from_secs(10),
        };

        app.push_log(format!(
            "SDK 目录: {} | 发现 {} 个 AVD",
            app.sdk.sdk_root.display(),
            app.avds.len()
        ));
        app.sync_selected_metadata();
        app.sync_grpc_streams();
        app
    }

    pub fn push_log(&mut self, msg: impl Into<String>) {
        let ts = Local::now().format("%H:%M:%S");
        self.action_logs.push(format!("[{ts}] {}", msg.into()));
        if self.action_logs.len() > 300 {
            let drain = self.action_logs.len() - 300;
            self.action_logs.drain(0..drain);
        }
    }

    pub fn selected_avd_info(&self) -> Option<&AvdInfo> {
        let name = self.selected_avd.as_deref()?;
        self.avds.iter().find(|a| a.name == name)
    }

    pub fn running_avd_count(&self) -> usize {
        self.avds.iter().filter(|a| a.running.is_some()).count()
    }

    pub fn refresh_avds(&mut self) {
        self.avds = self.sdk.scan_avds();
        if let Some(sel) = &self.selected_avd {
            if !self.avds.iter().any(|a| &a.name == sel) {
                self.selected_avd = self.avds.first().map(|a| a.name.clone());
            }
        } else {
            self.selected_avd = self.avds.first().map(|a| a.name.clone());
        }
        self.high_dpi_fix = avd::get_high_dpi_fix(&self.sdk);
        self.sync_selected_metadata();
        self.sync_grpc_streams();
    }

    pub fn sync_selected_metadata(&mut self) {
        if let Some(avd) = self.selected_avd_info().cloned() {
            self.snapshots = snapshot::list_snapshots(&avd.avd_dir);
            let need_reload = self
                .display_form
                .as_ref()
                .map(|f| f.avd_name != avd.name)
                .unwrap_or(true);
            if need_reload {
                self.display_form = Some(DisplayForm::from_avd(&avd));
            }
        } else {
            self.snapshots.clear();
            self.display_form = None;
        }
    }

    pub fn sync_grpc_streams(&mut self) {
        let mut active_names = BTreeSet::new();
        let mut connect_logs = Vec::new();

        for avd in &self.avds {
            if self.stopping_avds.contains(&avd.name) {
                continue;
            }
            let Some(running) = &avd.running else {
                continue;
            };
            let Some(port) = running.grpc_port else {
                continue;
            };
            active_names.insert(avd.name.clone());

            let already_connected = self
                .sessions
                .get(&avd.name)
                .map(|s| s.stream.port == port)
                .unwrap_or(false);

            if !already_connected {
                let handle = GrpcStreamHandle::start(
                    self.runtime.handle(),
                    self.egui_ctx.clone(),
                    avd.name.clone(),
                    port,
                    running.grpc_token.clone(),
                    avd.width,
                    avd.height,
                );
                self.sessions.insert(
                    avd.name.clone(),
                    ViewportSession {
                        stream: handle,
                        screen_tex: None,
                        last_frame_seq: None,
                        last_fps: 0.0,
                        is_dragging_touch: false,
                    },
                );
                connect_logs.push(format!(
                    "正在连接 {} 的内嵌画面流 (gRPC 127.0.0.1:{port})",
                    avd.name
                ));
            }
        }

        for msg in connect_logs {
            self.push_log(msg);
        }

        // Remove sessions that stopped or are stopping.
        self.sessions.retain(|name, session| {
            let keep = active_names.contains(name);
            if !keep {
                session.stream.stop();
            }
            keep
        });

        // Clear stale focus.
        if let Some(focused) = &self.focused_avd {
            if !self.sessions.contains_key(focused) {
                self.focused_avd = None;
            }
        }
    }

    pub fn launch_avd(&mut self, opts: StartOptions) {
        let Some(name) = self.selected_avd.clone() else {
            return;
        };
        self.launch_avd_by_name(&name, opts);
    }

    pub fn launch_avd_by_name(&mut self, avd_name: &str, opts: StartOptions) {
        let Some(avd) = self.avds.iter().find(|a| a.name == avd_name).cloned() else {
            return;
        };
        if self.stopping_avds.contains(avd_name) {
            self.push_log(format!("{avd_name} 正在停止中，请等待停止完成后再启动"));
            return;
        }
        if avd.running.is_some() {
            self.push_log(format!("{} 已在运行中，请勿重复启动", avd.name));
            return;
        }
        let mode = if opts.embedded_headless {
            "嵌入隐藏窗口模式"
        } else {
            "独立窗口模式"
        };
        let extra = if opts.cold_boot {
            " (冷启动)".to_string()
        } else if let Some(s) = &opts.snapshot_name {
            if opts.read_only_snapshot {
                format!(" (只读快照: {s})")
            } else {
                format!(" (快照: {s})")
            }
        } else {
            String::new()
        };
        self.push_log(format!("正在启动 {} [{mode}]{extra}...", avd.name));

        match avd::start_avd(&self.sdk, &avd.name, &opts) {
            Ok(pid) => {
                self.push_log(format!(
                    "{} 模拟器进程已启动 (PID: {pid})，等待 gRPC 就绪...",
                    avd.name
                ));
                self.last_poll = Instant::now() - Duration::from_secs(10);
            }
            Err(e) => {
                self.push_log(format!("启动 {} 失败: {e}", avd.name));
            }
        }
    }

    pub fn stop_avd_by_name(&mut self, avd_name: &str) {
        if self.stopping_avds.contains(avd_name) {
            return;
        }
        let Some(avd) = self.avds.iter().find(|a| a.name == avd_name).cloned() else {
            return;
        };
        let Some(running) = avd.running.clone() else {
            return;
        };

        // Detach and stop only this AVD's gRPC stream so other running VMs stay live.
        if let Some(session) = self.sessions.remove(avd_name) {
            session.stream.stop();
        }
        if self.focused_avd.as_deref() == Some(avd_name) {
            self.focused_avd = None;
        }

        let name = avd.name.clone();
        let sdk = self.sdk.clone();
        let tx = self.event_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.stopping_avds.insert(name.clone());
        self.busy_task = Some(format!("正在停止 {name}..."));
        self.push_log(format!("正在停止 {name} (PID {})...", running.pid));
        self.runtime.spawn(async move {
            let res = tokio::task::spawn_blocking(move || avd::stop_avd_via_adb(&sdk, &running))
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
            match res {
                Ok(msg) => {
                    let _ = tx.send(AppEvent::Log(format!("[{name}] {msg}")));
                    let _ = tx.send(AppEvent::StopFinished {
                        avd_name: name,
                        ok: true,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::Log(format!("[{name}] 停止失败: {e}")));
                    let _ = tx.send(AppEvent::StopFinished {
                        avd_name: name,
                        ok: false,
                    });
                }
            }
            let _ = tx.send(AppEvent::RefreshAvds);
            ctx.request_repaint();
        });
    }

    pub fn stop_all_running_avds(&mut self) {
        let names: Vec<String> = self
            .avds
            .iter()
            .filter(|a| a.running.is_some() && !self.stopping_avds.contains(&a.name))
            .map(|a| a.name.clone())
            .collect();
        for name in names {
            self.stop_avd_by_name(&name);
        }
    }

    pub fn open_edit_modal(&mut self, avd_name: &str) {
        if let Some(avd) = self.avds.iter().find(|a| a.name == avd_name) {
            self.edit_modal = Some(EditAvdModalState::from_avd(avd));
        }
    }

    pub fn open_clone_modal(&mut self, avd_name: &str) {
        if self.avds.iter().any(|a| a.name == avd_name) {
            let mut candidate = format!("{avd_name}_copy");
            let mut idx = 2u32;
            while self
                .avds
                .iter()
                .any(|a| a.name.eq_ignore_ascii_case(&candidate))
            {
                candidate = format!("{avd_name}_copy{idx}");
                idx += 1;
            }
            self.clone_modal = Some(CloneAvdModalState {
                source_name: avd_name.to_string(),
                new_name: candidate,
                include_snapshots: false,
                error: None,
            });
        }
    }

    pub fn install_apk_path(&mut self, apk_path: PathBuf) {
        let Some(avd) = self.selected_avd_info().cloned() else {
            self.push_log("请先选择一个 AVD");
            return;
        };
        let Some(serial) = avd.running.as_ref().and_then(|r| r.adb_serial()) else {
            self.push_log("模拟器未运行，请先启动后再安装 APK");
            return;
        };
        let fname = apk_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("app.apk")
            .to_string();
        let sdk = self.sdk.clone();
        let tx = self.event_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.busy_task = Some(format!("正在安装 {fname}"));
        self.push_log(format!("开始安装 APK: {} -> {serial}", apk_path.display()));
        self.runtime.spawn(async move {
            let res = tokio::task::spawn_blocking(move || {
                debug_tools::install_apk(&sdk, &serial, &apk_path)
            })
            .await
            .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
            match res {
                Ok(msg) => {
                    let _ = tx.send(AppEvent::Log(format!("APK 安装成功: {msg}")));
                    let _ = tx.send(AppEvent::TaskFinished {
                        label: "APK 安装成功".into(),
                        ok: true,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::Log(format!("{e}")));
                    let _ = tx.send(AppEvent::TaskFinished {
                        label: "APK 安装失败".into(),
                        ok: false,
                    });
                }
            }
            ctx.request_repaint();
        });
    }

    fn drain_events(&mut self) {
        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                AppEvent::Log(line) => self.push_log(line),
                AppEvent::RefreshAvds => self.refresh_avds(),
                AppEvent::RefreshSnapshots => {
                    if let Some(avd) = self.selected_avd_info() {
                        self.snapshots = snapshot::list_snapshots(&avd.avd_dir);
                    }
                }
                AppEvent::SelectAvd(name) => {
                    self.selected_avd = Some(name);
                    self.display_form = None;
                    self.sync_selected_metadata();
                }
                AppEvent::EmulatorLogLoaded(content) => {
                    self.emulator_log_view = content;
                }
                AppEvent::TaskFinished { label, ok } => {
                    self.busy_task = None;
                    if !ok {
                        self.push_log(format!("任务异常结束: {label}"));
                    }
                }
                AppEvent::StopFinished { avd_name, ok } => {
                    self.stopping_avds.remove(&avd_name);
                    if self.stopping_avds.is_empty() {
                        self.busy_task = None;
                    }
                    if !ok {
                        self.push_log(format!("停止任务异常结束: {avd_name}"));
                    }
                }
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            if path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("apk"))
                .unwrap_or(false)
            {
                self.install_apk_path(path);
            } else {
                self.push_log(format!("忽略非 APK 文件: {}", path.display()));
            }
        }
    }
}

impl eframe::App for AvdManagerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        self.handle_dropped_files(ctx);

        // Lightweight periodic poll for running emulator pid_*.ini discovery.
        if self.last_poll.elapsed() >= Duration::from_secs(2) {
            self.last_poll = Instant::now();
            self.avds = self.sdk.scan_avds();
            self.sync_grpc_streams();
        }
        ctx.request_repaint_after(Duration::from_secs(2));

        // Sidebar toggle shortcuts (Ctrl+B for left sidebar, Ctrl+I for right inspector)
        if !ctx.wants_keyboard_input() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::B)) {
                self.show_left_sidebar = !self.show_left_sidebar;
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::I)) {
                self.show_right_inspector = !self.show_right_inspector;
            }
        }

        // Left sidebar: AVD list & lifecycle actions
        if self.show_left_sidebar {
            egui::SidePanel::left("avd_sidebar")
                .resizable(true)
                .default_width(268.0)
                .width_range(230.0..=340.0)
                .frame(
                    egui::Frame::new()
                        .fill(theme::BG_PANEL)
                        .inner_margin(egui::Margin::ZERO),
                )
                .show(ctx, |ui| {
                    sidebar::show(self, ui);
                });
        }

        // Right inspector: Snapshots / Display & Config / Debug tools
        if self.show_right_inspector {
            egui::SidePanel::right("avd_inspector")
                .resizable(true)
                .default_width(370.0)
                .width_range(310.0..=500.0)
                .frame(
                    egui::Frame::new()
                        .fill(theme::BG_PANEL)
                        .inner_margin(egui::Margin::ZERO),
                )
                .show(ctx, |ui| {
                    inspector::show(self, ui);
                });
        }

        // Center viewport: Single or Multi-AVD live screen(s)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG_STAGE)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ctx, |ui| {
                viewport::show(self, ui);
            });

        // Drag-and-drop overlay hint
        let is_hovering_file = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if is_hovering_file {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_overlay"),
            ));
            let rect = ctx.screen_rect();
            painter.rect_filled(
                rect,
                0.0,
                egui::Color32::from_rgba_unmultiplied(11, 13, 17, 210),
            );
            let card = egui::Rect::from_center_size(rect.center(), egui::vec2(420.0, 140.0));
            painter.rect_filled(card, 14.0, theme::BG_CARD);
            painter.rect_stroke(
                card,
                14.0,
                egui::Stroke::new(1.5_f32, theme::ACCENT_BLUE),
                egui::StrokeKind::Inside,
            );
            painter.text(
                card.center() - egui::vec2(0.0, 14.0),
                egui::Align2::CENTER_CENTER,
                "释放鼠标以安装 APK",
                egui::FontId::proportional(18.0),
                theme::TEXT_PRIMARY,
            );
            painter.text(
                card.center() + egui::vec2(0.0, 18.0),
                egui::Align2::CENTER_CENTER,
                "将通过 adb install -r 安装至当前选中的运行中虚拟机",
                egui::FontId::proportional(12.5),
                theme::TEXT_SECONDARY,
            );
        }

        // All modals (Create / Delete / Edit / Clone)
        modals::show_all(self, ctx);
    }
}
