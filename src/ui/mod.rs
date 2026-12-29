mod inspector;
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
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub enum InspectorTab {
    Snapshots,
    DisplayConfig,
    DebugTools,
}

pub enum AppEvent {
    Log(String),
    RefreshAvds,
    RefreshSnapshots,
    EmulatorLogLoaded(String),
    TaskFinished { label: String, ok: bool },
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

    // Embedded viewport state
    pub stream: Option<GrpcStreamHandle>,
    pub screen_tex: Option<egui::TextureHandle>,
    pub last_frame_seq: Option<u32>,
    pub last_fps: f32,
    pub is_dragging_touch: bool,
    pub viewport_focused: bool,

    // Modals & UI helpers
    pub show_create_modal: bool,
    pub create_profile_idx: usize,
    pub confirm_delete_avd: Option<String>,
    pub busy_task: Option<String>,
    pub stopping_avd: Option<String>,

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
            stream: None,
            screen_tex: None,
            last_frame_seq: None,
            last_fps: 0.0,
            is_dragging_touch: false,
            viewport_focused: false,
            show_create_modal: false,
            create_profile_idx: 0,
            confirm_delete_avd: None,
            busy_task: None,
            stopping_avd: None,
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
        app.sync_grpc_stream();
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
        self.sync_grpc_stream();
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

    pub fn sync_grpc_stream(&mut self) {
        let Some(avd) = self.selected_avd_info().cloned() else {
            self.stream = None;
            self.screen_tex = None;
            self.last_frame_seq = None;
            return;
        };

        let target = if self.stopping_avd.as_deref() == Some(avd.name.as_str()) {
            None
        } else {
            avd.running
                .as_ref()
                .and_then(|r| r.grpc_port.map(|port| (port, r.grpc_token.clone())))
        };

        match target {
            Some((port, token)) => {
                let already_connected = self
                    .stream
                    .as_ref()
                    .map(|s| s.avd_name == avd.name && s.port == port)
                    .unwrap_or(false);
                if !already_connected {
                    self.screen_tex = None;
                    self.last_frame_seq = None;
                    self.last_fps = 0.0;
                    self.stream = Some(GrpcStreamHandle::start(
                        self.runtime.handle(),
                        self.egui_ctx.clone(),
                        avd.name.clone(),
                        port,
                        token,
                        avd.width,
                        avd.height,
                    ));
                    self.push_log(format!(
                        "正在连接 {} 的内嵌画面流 (gRPC 127.0.0.1:{port})",
                        avd.name
                    ));
                }
            }
            None => {
                if self.stream.is_some() {
                    self.stream = None;
                    self.screen_tex = None;
                    self.last_frame_seq = None;
                    self.last_fps = 0.0;
                }
            }
        }
    }

    pub fn launch_avd(&mut self, opts: StartOptions) {
        let Some(avd) = self.selected_avd_info().cloned() else {
            return;
        };
        if self.stopping_avd.is_some() {
            self.push_log("虚拟机正在停止中，请等待停止完成后再启动");
            return;
        }
        if avd.running.is_some() {
            self.push_log(format!("{} 已在运行中，请勿重复启动", avd.name));
            return;
        }
        let mode = if opts.embedded_headless {
            "嵌入无窗口模式"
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
                self.push_log(format!("模拟器进程已启动 (PID: {pid})，等待 gRPC 就绪..."));
                self.last_poll = Instant::now() - Duration::from_secs(10);
            }
            Err(e) => {
                self.push_log(format!("启动失败: {e}"));
            }
        }
    }

    pub fn stop_selected_avd(&mut self) {
        if self.stopping_avd.is_some() {
            return;
        }
        let Some(avd) = self.selected_avd_info().cloned() else {
            return;
        };
        let Some(running) = avd.running.clone() else {
            return;
        };
        // Detach and stop the gRPC stream first so it does not keep reconnecting or race shutdown.
        if let Some(stream) = self.stream.take() {
            stream.stop();
        }
        self.screen_tex = None;
        self.last_frame_seq = None;
        self.last_fps = 0.0;
        self.is_dragging_touch = false;
        self.viewport_focused = false;

        let sdk = self.sdk.clone();
        let tx = self.event_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.stopping_avd = Some(avd.name.clone());
        self.busy_task = Some(format!("正在停止 {}...", avd.name));
        self.push_log(format!("正在停止 {} (PID {})...", avd.name, running.pid));
        self.runtime.spawn(async move {
            let res = tokio::task::spawn_blocking(move || avd::stop_avd_via_adb(&sdk, &running))
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
            match res {
                Ok(msg) => {
                    let _ = tx.send(AppEvent::Log(msg));
                    let _ = tx.send(AppEvent::TaskFinished {
                        label: "停止完成".into(),
                        ok: true,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::Log(format!("停止失败: {e}")));
                    let _ = tx.send(AppEvent::TaskFinished {
                        label: "停止失败".into(),
                        ok: false,
                    });
                }
            }
            let _ = tx.send(AppEvent::RefreshAvds);
            ctx.request_repaint();
        });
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
                AppEvent::EmulatorLogLoaded(content) => {
                    self.emulator_log_view = content;
                }
                AppEvent::TaskFinished { label, ok } => {
                    self.busy_task = None;
                    self.stopping_avd = None;
                    if !ok {
                        self.push_log(format!("任务异常结束: {label}"));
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
            self.sync_grpc_stream();
        }
        ctx.request_repaint_after(Duration::from_secs(2));

        // Left sidebar: AVD list & lifecycle actions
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

        // Right inspector: Snapshots / Display & Config / Debug tools
        egui::SidePanel::right("avd_inspector")
            .resizable(true)
            .default_width(390.0)
            .width_range(330.0..=500.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::BG_PANEL)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ctx, |ui| {
                inspector::show(self, ui);
            });

        // Center viewport: Live embedded emulator screen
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
                "将通过 adb install -r 安装至当前运行中的虚拟机",
                egui::FontId::proportional(12.5),
                theme::TEXT_SECONDARY,
            );
        }

        // Create AVD modal
        sidebar::show_modals(self, ctx);
    }
}
