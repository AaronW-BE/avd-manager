#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod avd;
mod debug_tools;
mod grpc_client;
mod sdk;
mod snapshot;
mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()
        .expect("failed to initialize tokio runtime");

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("AVD Manager - Android 虚拟机管理器")
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([1020.0, 620.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "AVD Manager",
        native_options,
        Box::new(move |cc| {
            ui::theme::apply_theme(&cc.egui_ctx);
            Ok(Box::new(ui::AvdManagerApp::new(
                runtime,
                cc.egui_ctx.clone(),
            )))
        }),
    )
}
