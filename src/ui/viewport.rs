use crate::avd::StartOptions;
use crate::debug_tools;
use crate::grpc_client::{map_pointer_to_device, InputCommand, StreamStatus};
use crate::sdk::AvdInfo;
use crate::ui::{theme, AvdManagerApp, ViewportMode};
use chrono::Local;
use eframe::egui;

pub fn show(app: &mut AvdManagerApp, ui: &mut egui::Ui) {
    // Poll and upload latest RGBA frame for EVERY active session each frame.
    let ctx = ui.ctx().clone();
    for (name, session) in &mut app.sessions {
        if let Some(frame) = session.stream.take_latest_frame() {
            if session.last_frame_seq != Some(frame.seq) {
                session.last_frame_seq = Some(frame.seq);
                session.last_fps = frame.fps;
                let color_image = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width, frame.height],
                    &frame.rgba,
                );
                if let Some(tex) = &mut session.screen_tex {
                    tex.set(color_image, egui::TextureOptions::LINEAR);
                } else {
                    session.screen_tex = Some(ctx.load_texture(
                        format!("emulator_screen_{name}"),
                        color_image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
        }
    }

    let running_avds: Vec<AvdInfo> = app
        .avds
        .iter()
        .filter(|a| a.running.is_some())
        .cloned()
        .collect();
    let running_count = running_avds.len();

    // Unified 48px header bar with Single / MultiGrid switcher
    theme::panel_header(ui, |ui| {
        if !app.show_left_sidebar {
            if ui
                .add(theme::ghost_button("» 设备"))
                .on_hover_text("展开左侧栏 (Ctrl+B)")
                .clicked()
            {
                app.show_left_sidebar = true;
            }
            ui.add_space(4.0);
        }

        // Segmented view mode switcher
        egui::Frame::new()
            .fill(theme::BG_DOCK)
            .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius::same(7))
            .inner_margin(egui::Margin::same(2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (mode, label) in [
                        (ViewportMode::Single, "单屏".to_string()),
                        (ViewportMode::MultiGrid, format!("多屏 ({running_count})")),
                    ] {
                        let active = app.viewport_mode == mode;
                        let btn = egui::Button::new(egui::RichText::new(label).size(11.5).color(
                            if active {
                                theme::TEXT_PRIMARY
                            } else {
                                theme::TEXT_SECONDARY
                            },
                        ))
                        .fill(if active {
                            theme::BG_TAB_ACTIVE
                        } else {
                            egui::Color32::TRANSPARENT
                        })
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(egui::CornerRadius::same(5))
                        .min_size(egui::vec2(52.0, 24.0))
                        .wrap_mode(egui::TextWrapMode::Truncate);
                        if ui.add(btn).clicked() {
                            app.viewport_mode = mode;
                        }
                    }
                });
            });

        ui.add_space(6.0);
        match app.viewport_mode {
            ViewportMode::Single => show_single_header_controls(app, ui),
            ViewportMode::MultiGrid => show_multi_header_controls(app, ui, running_count),
        }
    });

    // Reserve space for floating hardware dock at bottom
    let dock_area_h = 56.0;
    let avail = ui.available_size();
    let canvas_size = egui::vec2(avail.x.max(100.0), (avail.y - dock_area_h).max(120.0));
    let (canvas_rect, _) = ui.allocate_exact_size(canvas_size, egui::Sense::hover());

    paint_dot_grid(ui.painter(), canvas_rect);

    match app.viewport_mode {
        ViewportMode::Single => show_single_canvas(app, ui, canvas_rect),
        ViewportMode::MultiGrid => show_multi_canvas(app, ui, canvas_rect, &running_avds),
    }

    // Floating bottom hardware dock
    let dock_rect = egui::Rect::from_min_size(
        egui::pos2(canvas_rect.left(), canvas_rect.bottom()),
        egui::vec2(avail.x, dock_area_h),
    );
    show_hardware_dock(app, ui, dock_rect, &running_avds);
}

fn show_single_header_controls(app: &mut AvdManagerApp, ui: &mut egui::Ui) {
    let Some(avd) = app.selected_avd_info().cloned() else {
        ui.label(egui::RichText::new("未选择虚拟机").color(theme::TEXT_MUTED));
        if !app.show_right_inspector {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(theme::ghost_button("面板 «"))
                    .on_hover_text("展开右侧面板 (Ctrl+I)")
                    .clicked()
                {
                    app.show_right_inspector = true;
                }
            });
        }
        return;
    };
    let is_running = avd.running.is_some();
    let is_stopping = app.stopping_avds.contains(&avd.name);

    let title_max_w = (ui.available_width() - 320.0).max(80.0);
    ui.allocate_ui_with_layout(
        egui::vec2(title_max_w, 28.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_clip_rect(ui.max_rect());
            ui.add(
                egui::Label::new(
                    egui::RichText::new(avd.title())
                        .strong()
                        .size(14.5)
                        .color(theme::TEXT_PRIMARY),
                )
                .truncate(),
            )
            .on_hover_text(avd.title());
        },
    );

    let (pill_text, fg, bg, dot) = if is_stopping {
        (
            "正在停止...".into(),
            theme::ACCENT_AMBER_LIGHT,
            theme::ACCENT_AMBER_SOFT,
            theme::ACCENT_AMBER_LIGHT,
        )
    } else if is_running {
        let session = app.sessions.get(&avd.name);
        match session.map(|s| s.stream.status()) {
            Some(StreamStatus::Connected) => (
                format!(
                    "在线 · {:.0} FPS",
                    session.map(|s| s.last_fps).unwrap_or(0.0)
                ),
                theme::ACCENT_GREEN_LIGHT,
                theme::ACCENT_GREEN_SOFT,
                theme::ACCENT_GREEN,
            ),
            Some(StreamStatus::Connecting) => (
                "连接中...".into(),
                theme::ACCENT_AMBER_LIGHT,
                theme::ACCENT_AMBER_SOFT,
                theme::ACCENT_AMBER_LIGHT,
            ),
            Some(StreamStatus::Error(_)) => (
                "等待画面...".into(),
                theme::ACCENT_AMBER_LIGHT,
                theme::ACCENT_AMBER_SOFT,
                theme::ACCENT_AMBER_LIGHT,
            ),
            _ => (
                "运行中".into(),
                theme::ACCENT_GREEN_LIGHT,
                theme::ACCENT_GREEN_SOFT,
                theme::ACCENT_GREEN,
            ),
        }
    } else {
        (
            "已关闭".into(),
            theme::TEXT_MUTED,
            theme::BG_CARD,
            theme::TEXT_MUTED,
        )
    };
    theme::status_pill(ui, &pill_text, fg, bg, Some(dot));

    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if !app.show_right_inspector
            && ui
                .add(theme::ghost_button("面板 «"))
                .on_hover_text("展开右侧面板 (Ctrl+I)")
                .clicked()
        {
            app.show_right_inspector = true;
        }
        if is_stopping {
            ui.add_enabled(false, theme::danger_soft_button("正在停止..."));
        } else if is_running {
            if ui.add(theme::danger_soft_button("停止虚拟机")).clicked() {
                app.stop_avd_by_name(&avd.name);
            }
        } else {
            if ui
                .add(theme::ghost_button("独立窗口"))
                .on_hover_text("使用 AVD 自带窗口启动（应用缩放设置）")
                .clicked()
            {
                app.launch_avd_by_name(
                    &avd.name,
                    StartOptions {
                        embedded_headless: false,
                        cold_boot: false,
                        custom_scale: Some(avd.window_scale),
                        ..Default::default()
                    },
                );
            }
            if ui
                .add(theme::ghost_button("冷启动"))
                .on_hover_text("忽略快启快照，嵌入隐藏窗口冷启动")
                .clicked()
            {
                app.launch_avd_by_name(
                    &avd.name,
                    StartOptions {
                        embedded_headless: true,
                        cold_boot: true,
                        ..Default::default()
                    },
                );
            }
            if ui
                .add(theme::success_button("嵌入启动"))
                .on_hover_text(
                    "隐藏 AVD 原生窗口 (-qt-hide-window)，保留硬件 GPU 加速并将画面嵌入本窗口",
                )
                .clicked()
            {
                app.launch_avd_by_name(
                    &avd.name,
                    StartOptions {
                        embedded_headless: true,
                        cold_boot: false,
                        ..Default::default()
                    },
                );
            }
        }
    });
}

fn show_multi_header_controls(app: &mut AvdManagerApp, ui: &mut egui::Ui, running_count: usize) {
    if running_count > 0 {
        theme::status_pill(
            ui,
            &format!("同时运行 {running_count} 台"),
            theme::ACCENT_GREEN_LIGHT,
            theme::ACCENT_GREEN_SOFT,
            Some(theme::ACCENT_GREEN),
        );
    } else {
        theme::status_pill(ui, "无运行中设备", theme::TEXT_MUTED, theme::BG_CARD, None);
    }

    ui.add_space(4.0);
    ui.checkbox(&mut app.sync_broadcast_input, "同步群控")
        .on_hover_text("开启后，触控、键盘和底部硬件按键将同时广播到所有运行中的虚拟机");

    ui.add_space(6.0);
    ui.label(
        egui::RichText::new("并排")
            .size(11.5)
            .color(theme::TEXT_MUTED),
    );
    egui::Frame::new()
        .fill(theme::BG_DOCK)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(egui::CornerRadius::same(7))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
                for (val, label) in [(0, "自动"), (1, "1"), (2, "2"), (3, "3"), (4, "4")] {
                    let active = app.multi_grid_columns == val;
                    let min_w = if val == 0 { 36.0 } else { 22.0 };
                    let btn =
                        egui::Button::new(egui::RichText::new(label).size(11.5).color(if active {
                            theme::TEXT_PRIMARY
                        } else {
                            theme::TEXT_SECONDARY
                        }))
                        .fill(if active {
                            theme::BG_TAB_ACTIVE
                        } else {
                            egui::Color32::TRANSPARENT
                        })
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(egui::CornerRadius::same(5))
                        .min_size(egui::vec2(min_w, 22.0))
                        .wrap_mode(egui::TextWrapMode::Truncate);
                    if ui
                        .add(btn)
                        .on_hover_text("调整多屏模式下每行并排显示的虚拟机数量（自动 / 1~4 列）")
                        .clicked()
                    {
                        app.multi_grid_columns = val;
                    }
                }
            });
        });

    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if !app.show_right_inspector
            && ui
                .add(theme::ghost_button("面板 «"))
                .on_hover_text("展开右侧面板 (Ctrl+I)")
                .clicked()
        {
            app.show_right_inspector = true;
        }
        if running_count > 0 && ui.add(theme::danger_soft_button("全部停止")).clicked() {
            app.stop_all_running_avds();
        }
    });
}

fn show_single_canvas(app: &mut AvdManagerApp, ui: &mut egui::Ui, canvas_rect: egui::Rect) {
    let Some(avd) = app.selected_avd_info().cloned() else {
        ui.allocate_new_ui(
            egui::UiBuilder::new().max_rect(canvas_rect).layout(
                egui::Layout::centered_and_justified(egui::Direction::TopDown),
            ),
            |ui| {
                ui.label(
                    egui::RichText::new("请在左侧选择一个 AVD 虚拟机")
                        .size(14.0)
                        .color(theme::TEXT_MUTED),
                );
            },
        );
        return;
    };

    let is_running = avd.running.is_some();
    let is_stopping = app.stopping_avds.contains(&avd.name);
    let tex_info = app
        .sessions
        .get(&avd.name)
        .and_then(|s| s.screen_tex.as_ref().map(|t| (t.id(), t.size_vec2())));

    if let Some((tex_id, tex_size)) = tex_info {
        let aspect = (tex_size.x / tex_size.y.max(1.0)).max(0.1);
        let pad_v = 20.0;
        let pad_h = 24.0;
        let bezel_pad = 10.0;
        let max_w = (canvas_rect.width() - pad_h * 2.0 - bezel_pad * 2.0).max(50.0);
        let max_h = (canvas_rect.height() - pad_v * 2.0 - bezel_pad * 2.0).max(50.0);

        let (draw_w, draw_h) = if max_w / max_h > aspect {
            (max_h * aspect, max_h)
        } else {
            (max_w, max_w / aspect)
        };

        let img_rect =
            egui::Rect::from_center_size(canvas_rect.center(), egui::vec2(draw_w, draw_h));
        let bezel_rect = img_rect.expand(bezel_pad);
        let is_focused = app.focused_avd.as_deref() == Some(avd.name.as_str());

        // Drop shadow + graphite bezel
        ui.painter().rect_filled(
            bezel_rect.translate(egui::vec2(0.0, 10.0)),
            22.0,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 110),
        );
        ui.painter().rect_filled(bezel_rect, 20.0, theme::BG_BEZEL);
        let bezel_stroke = if is_focused {
            egui::Stroke::new(1.5_f32, theme::ACCENT_BLUE)
        } else {
            egui::Stroke::new(1.0_f32, theme::BORDER_CARD)
        };
        ui.painter()
            .rect_stroke(bezel_rect, 20.0, bezel_stroke, egui::StrokeKind::Outside);

        ui.painter()
            .rect_filled(img_rect.expand(1.0), 10.0, egui::Color32::BLACK);
        ui.painter().image(
            tex_id,
            img_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );

        if is_focused {
            ui.painter().text(
                egui::pos2(bezel_rect.center().x, bezel_rect.bottom() + 8.0),
                egui::Align2::CENTER_TOP,
                "已聚焦 · 键盘输入将直接发送到虚拟机",
                egui::FontId::proportional(10.5),
                theme::ACCENT_BLUE_LIGHT,
            );
        }

        handle_viewport_pointer(app, ui, &avd, img_rect, false);
        handle_focused_keyboard(app, ui, &avd.name, false);
    } else {
        let card_rect = egui::Rect::from_center_size(
            canvas_rect.center(),
            egui::vec2(360.0_f32.min(canvas_rect.width() - 40.0), 310.0),
        );
        ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(card_rect)
                .layout(egui::Layout::top_down(egui::Align::Center)),
            |ui| {
                egui::Frame::new()
                    .fill(theme::BG_CARD)
                    .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(egui::CornerRadius::same(16))
                    .inner_margin(egui::Margin::symmetric(28, 30))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            let (icon_rect, _) = ui
                                .allocate_exact_size(egui::vec2(52.0, 88.0), egui::Sense::hover());
                            paint_phone_icon(ui.painter(), icon_rect, is_running && !is_stopping);
                            ui.add_space(16.0);

                            if is_stopping {
                                ui.label(
                                    egui::RichText::new(avd.title())
                                        .size(16.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(6.0);
                                ui.spinner();
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new("正在保存状态并等待进程退出...")
                                        .size(12.5)
                                        .color(theme::TEXT_SECONDARY),
                                );
                            } else if is_running {
                                let status_line =
                                    match app.sessions.get(&avd.name).map(|s| s.stream.status()) {
                                        Some(StreamStatus::Error(err)) => {
                                            format!("正在等待画面就绪\n{err}")
                                        }
                                        _ => "正在建立 gRPC 实时画面流...".to_string(),
                                    };
                                ui.label(
                                    egui::RichText::new(avd.title())
                                        .size(16.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(6.0);
                                ui.spinner();
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(status_line)
                                        .size(12.5)
                                        .color(theme::TEXT_SECONDARY),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(avd.title())
                                        .size(17.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(6.0);
                                let pills_w_id = ui.make_persistent_id("empty_pills_width");
                                let cached_pw = ui
                                    .ctx()
                                    .data(|d| d.get_temp::<f32>(pills_w_id))
                                    .unwrap_or(210.0);
                                let left_pad = ((ui.available_width() - cached_pw) * 0.5).max(0.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(left_pad);
                                    let row = ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        theme::status_pill(
                                            ui,
                                            &avd.target,
                                            theme::TEXT_SECONDARY,
                                            theme::BG_INPUT,
                                            None,
                                        );
                                        theme::status_pill(
                                            ui,
                                            &format!("{}×{}", avd.width, avd.height),
                                            theme::TEXT_SECONDARY,
                                            theme::BG_INPUT,
                                            None,
                                        );
                                        theme::status_pill(
                                            ui,
                                            &avd.abi,
                                            theme::TEXT_SECONDARY,
                                            theme::BG_INPUT,
                                            None,
                                        );
                                    });
                                    ui.ctx().data_mut(|d| {
                                        d.insert_temp(pills_w_id, row.response.rect.width());
                                    });
                                });
                                ui.add_space(10.0);
                                ui.label(
                                    egui::RichText::new(
                                        "隐藏原生窗口，保留硬件 GPU 加速并直接在此处渲染",
                                    )
                                    .size(12.0)
                                    .color(theme::TEXT_MUTED),
                                );
                                ui.add_space(16.0);
                                if ui
                                    .add(
                                        theme::success_button("启动并嵌入画面")
                                            .min_size(egui::vec2(200.0, 36.0)),
                                    )
                                    .clicked()
                                {
                                    app.launch_avd_by_name(
                                        &avd.name,
                                        StartOptions {
                                            embedded_headless: true,
                                            cold_boot: false,
                                            ..Default::default()
                                        },
                                    );
                                }
                            }
                        });
                    });
            },
        );
    }
}

fn show_multi_canvas(
    app: &mut AvdManagerApp,
    ui: &mut egui::Ui,
    canvas_rect: egui::Rect,
    running_avds: &[AvdInfo],
) {
    if running_avds.is_empty() {
        let card_rect = egui::Rect::from_center_size(
            canvas_rect.center(),
            egui::vec2(440.0_f32.min(canvas_rect.width() - 40.0), 215.0),
        );
        ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(card_rect)
                .layout(egui::Layout::top_down(egui::Align::Center)),
            |ui| {
                theme::section_card(ui, None, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new("多虚拟机同屏模式")
                                .size(16.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(
                                "可同时启动多台虚拟机在此网格内并排预览与操作，支持独立控制或一键“同步群控”。",
                            )
                            .size(12.0)
                            .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(14.0);
                        if let Some(sel) = app.selected_avd.clone() {
                            let label = app
                                .avds
                                .iter()
                                .find(|a| a.name == sel)
                                .map(|a| format!("启动 {}", a.title()))
                                .unwrap_or_else(|| format!("启动 {sel}"));
                            if ui
                                .add(
                                    theme::success_button(&label)
                                        .min_size(egui::vec2(180.0, 36.0))
                                        .wrap_mode(egui::TextWrapMode::Truncate),
                                )
                                .on_hover_text(&label)
                                .clicked()
                            {
                                app.launch_avd_by_name(
                                    &sel,
                                    StartOptions {
                                        embedded_headless: true,
                                        cold_boot: false,
                                        ..Default::default()
                                    },
                                );
                            }
                        }
                        ui.add_space(8.0);
                    });
                });
            },
        );
        return;
    }

    let cols = resolve_multi_grid_columns(app.multi_grid_columns, running_avds.len());
    let tile_pad = 12.0;
    let grid_rect = canvas_rect.shrink(12.0);
    let col_w = ((grid_rect.width() - tile_pad * (cols - 1) as f32) / cols as f32).max(160.0);
    let rows = running_avds.len().div_ceil(cols);
    let (tile_h, needs_scroll) = compute_multi_grid_metrics(grid_rect.height(), rows, tile_pad);
    let any_dragging = app.sessions.values().any(|s| s.is_dragging_touch);

    let mut stop_request: Option<String> = None;
    let mut focus_single: Option<String> = None;
    let mut select_request: Option<String> = None;
    let mut screenshot_request: Option<AvdInfo> = None;
    let mut key_request: Option<(String, &'static str)> = None;

    let mut render_rows = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for row_idx in 0..rows {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = tile_pad;
                for col_idx in 0..cols {
                    let idx = row_idx * cols + col_idx;
                    let Some(avd) = running_avds.get(idx) else {
                        break;
                    };
                    let is_stopping = app.stopping_avds.contains(&avd.name);
                    let is_focused = app.focused_avd.as_deref() == Some(avd.name.as_str())
                        || app.sync_broadcast_input;
                    let border = if is_focused {
                        egui::Stroke::new(1.5_f32, theme::ACCENT_BLUE)
                    } else {
                        egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
                    };

                    let connected_fps = app.sessions.get(&avd.name).and_then(|s| {
                        matches!(s.stream.status(), StreamStatus::Connected).then_some(s.last_fps)
                    });
                    let has_stream = app.sessions.contains_key(&avd.name);
                    let tex_info = app
                        .sessions
                        .get(&avd.name)
                        .and_then(|s| s.screen_tex.as_ref().map(|t| (t.id(), t.size_vec2())));
                    let broadcast = app.sync_broadcast_input;

                    let _ = multi_tile_shell(
                        ui,
                        col_w,
                        tile_h,
                        border,
                        |ui| {
                            let header_w = ui.available_width();
                            let right_reserved = if connected_fps.is_some() {
                                172.0
                            } else {
                                116.0
                            };
                            let title_max_w = (header_w - right_reserved).max(48.0);

                            ui.allocate_ui_with_layout(
                                egui::vec2(title_max_w, 28.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.set_clip_rect(ui.max_rect());
                                    let (dr, _) = ui.allocate_exact_size(
                                        egui::vec2(8.0, 8.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().circle_filled(
                                        dr.center(),
                                        3.5,
                                        if is_stopping {
                                            theme::ACCENT_AMBER_LIGHT
                                        } else {
                                            theme::ACCENT_GREEN
                                        },
                                    );
                                    if ui
                                        .add(
                                            egui::Label::new(
                                                egui::RichText::new(avd.title())
                                                    .strong()
                                                    .size(12.5)
                                                    .color(theme::TEXT_PRIMARY),
                                            )
                                            .truncate()
                                            .sense(egui::Sense::click()),
                                        )
                                        .on_hover_text(avd.title())
                                        .clicked()
                                    {
                                        select_request = Some(avd.name.clone());
                                    }
                                },
                            );

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if ui
                                        .add_enabled(
                                            !is_stopping,
                                            theme::danger_soft_button("停止"),
                                        )
                                        .clicked()
                                    {
                                        stop_request = Some(avd.name.clone());
                                    }
                                    if ui.add(theme::ghost_button("单屏")).clicked() {
                                        focus_single = Some(avd.name.clone());
                                    }
                                    if let Some(fps) = connected_fps {
                                        theme::status_pill(
                                            ui,
                                            &format!("{fps:.0} FPS"),
                                            theme::ACCENT_GREEN_LIGHT,
                                            theme::ACCENT_GREEN_SOFT,
                                            None,
                                        );
                                    }
                                },
                            );
                        },
                        |ui, tile_canvas| {
                            if let Some((tex_id, tex_size)) = tex_info {
                                let aspect = (tex_size.x / tex_size.y.max(1.0)).max(0.1);
                                let max_w = (tile_canvas.width() - 12.0).max(40.0);
                                let max_h = (tile_canvas.height() - 12.0).max(40.0);
                                let (dw, dh) = if max_w / max_h > aspect {
                                    (max_h * aspect, max_h)
                                } else {
                                    (max_w, max_w / aspect)
                                };
                                let img_rect = egui::Rect::from_center_size(
                                    tile_canvas.center(),
                                    egui::vec2(dw, dh),
                                );
                                ui.painter().rect_filled(
                                    img_rect.expand(2.0),
                                    6.0,
                                    egui::Color32::BLACK,
                                );
                                ui.painter().image(
                                    tex_id,
                                    img_rect,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    egui::Color32::WHITE,
                                );

                                handle_viewport_pointer(app, ui, avd, img_rect, broadcast);
                            } else {
                                let msg = if is_stopping {
                                    "正在停止..."
                                } else {
                                    "等待画面流..."
                                };
                                ui.painter().text(
                                    tile_canvas.center(),
                                    egui::Align2::CENTER_CENTER,
                                    msg,
                                    egui::FontId::proportional(12.0),
                                    theme::TEXT_MUTED,
                                );
                            }
                        },
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.add_enabled_ui(has_stream, |ui| {
                                for (lbl, key) in [
                                    ("返回", "GoBack"),
                                    ("主页", "GoHome"),
                                    ("多任务", "AppSwitch"),
                                ] {
                                    if ui.add(theme::dock_button(lbl)).clicked() {
                                        key_request = Some((avd.name.clone(), key));
                                    }
                                }
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.add(theme::dock_button("截屏")).clicked() {
                                        screenshot_request = Some(avd.clone());
                                    }
                                },
                            );
                        },
                    );
                }
            });
            if row_idx + 1 < rows {
                ui.add_space(tile_pad);
            }
        }
    };

    ui.allocate_new_ui(
        egui::UiBuilder::new()
            .max_rect(grid_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            if needs_scroll {
                egui::ScrollArea::vertical()
                    .id_salt("multi_grid_scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .enable_scrolling(!any_dragging)
                    .show(ui, |ui| {
                        render_rows(ui);
                    });
            } else {
                render_rows(ui);
            }
        },
    );

    if let Some(name) = app.focused_avd.clone() {
        handle_focused_keyboard(app, ui, &name, app.sync_broadcast_input);
    }

    if let Some((name, key)) = key_request {
        send_key_to_target(app, &name, key, app.sync_broadcast_input);
    }
    if let Some(name) = stop_request {
        app.stop_avd_by_name(&name);
    }
    if let Some(name) = focus_single {
        app.selected_avd = Some(name.clone());
        app.focused_avd = Some(name);
        app.viewport_mode = ViewportMode::Single;
        app.sync_selected_metadata();
    }
    if let Some(name) = select_request {
        app.selected_avd = Some(name.clone());
        app.focused_avd = Some(name);
        app.sync_selected_metadata();
    }
    if let Some(avd) = screenshot_request {
        save_avd_screenshot(app, &avd);
    }
}

fn show_hardware_dock(
    app: &mut AvdManagerApp,
    ui: &mut egui::Ui,
    dock_rect: egui::Rect,
    running_avds: &[AvdInfo],
) {
    ui.painter().rect_filled(dock_rect, 0.0, theme::BG_STAGE);

    let broadcast = app.viewport_mode == ViewportMode::MultiGrid && app.sync_broadcast_input;
    let target_name = match app.viewport_mode {
        ViewportMode::Single => app.selected_avd.clone(),
        ViewportMode::MultiGrid => app
            .focused_avd
            .clone()
            .or_else(|| running_avds.first().map(|a| a.name.clone())),
    };
    let can_control = if broadcast {
        !app.sessions.is_empty()
    } else {
        target_name
            .as_ref()
            .map(|n| app.sessions.contains_key(n))
            .unwrap_or(false)
    };
    let can_screenshot = target_name
        .as_ref()
        .and_then(|n| running_avds.iter().find(|a| &a.name == n))
        .is_some();

    ui.allocate_new_ui(
        egui::UiBuilder::new()
            .max_rect(dock_rect)
            .layout(egui::Layout::top_down(egui::Align::Center)),
        |ui| {
            ui.add_space(6.0);
            let dock_w_id = ui.make_persistent_id("hw_dock_width");
            let cached_w = ui
                .ctx()
                .data(|d| d.get_temp::<f32>(dock_w_id))
                .unwrap_or(440.0);
            let side_pad = ((dock_rect.width() - cached_w) * 0.5).max(8.0);
            ui.horizontal(|ui| {
                ui.add_space(side_pad);

                let dock_frame_resp = egui::Frame::new()
                    .fill(theme::BG_DOCK)
                    .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;

                            if broadcast {
                                theme::status_pill(
                                    ui,
                                    &format!("群控 {}", app.sessions.len()),
                                    theme::ACCENT_BLUE_LIGHT,
                                    theme::ACCENT_BLUE_SOFT,
                                    None,
                                );
                                ui.add_space(4.0);
                                theme::v_hairline(ui, 18.0);
                                ui.add_space(4.0);
                            }

                            ui.add_enabled_ui(can_control, |ui| {
                                for (label, key_name) in [
                                    ("返回", "GoBack"),
                                    ("主页", "GoHome"),
                                    ("多任务", "AppSwitch"),
                                ] {
                                    if ui.add(theme::dock_button(label)).clicked() {
                                        if let Some(name) = &target_name {
                                            send_key_to_target(app, name, key_name, broadcast);
                                        }
                                    }
                                }
                            });

                            ui.add_space(4.0);
                            theme::v_hairline(ui, 18.0);
                            ui.add_space(4.0);

                            ui.add_enabled_ui(can_control, |ui| {
                                for (label, key_name) in [
                                    ("电源", "Power"),
                                    ("音量+", "AudioVolumeUp"),
                                    ("音量-", "AudioVolumeDown"),
                                ] {
                                    if ui.add(theme::dock_button(label)).clicked() {
                                        if let Some(name) = &target_name {
                                            send_key_to_target(app, name, key_name, broadcast);
                                        }
                                    }
                                }
                            });

                            ui.add_space(4.0);
                            theme::v_hairline(ui, 18.0);
                            ui.add_space(4.0);

                            if ui
                                .add_enabled(can_screenshot, theme::dock_button("截屏保存"))
                                .clicked()
                            {
                                if let Some(name) = &target_name {
                                    if let Some(avd) =
                                        app.avds.iter().find(|a| &a.name == name).cloned()
                                    {
                                        save_avd_screenshot(app, &avd);
                                    }
                                }
                            }
                        });
                    });
                ui.ctx()
                    .data_mut(|d| d.insert_temp(dock_w_id, dock_frame_resp.response.rect.width()));
            });
        },
    );
}

fn handle_viewport_pointer(
    app: &mut AvdManagerApp,
    ui: &mut egui::Ui,
    source_avd: &AvdInfo,
    img_rect: egui::Rect,
    broadcast: bool,
) {
    // Capture click-and-drag directly on the screen rect so swiping inside Android
    // never drags or scrolls parent containers.
    let _ = ui.interact(
        img_rect,
        ui.make_persistent_id(("vm_screen_touch", &source_avd.name)),
        egui::Sense::click_and_drag(),
    );

    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
    let primary_down = ui.input(|i| i.pointer.primary_pressed());
    let primary_released = ui.input(|i| i.pointer.primary_released());
    let primary_held = ui.input(|i| i.pointer.primary_down());

    let is_dragging = app
        .sessions
        .get(&source_avd.name)
        .map(|s| s.is_dragging_touch)
        .unwrap_or(false);

    if primary_down {
        if let Some(pos) = pointer_pos {
            if img_rect.contains(pos) {
                app.focused_avd = Some(source_avd.name.clone());
                app.selected_avd = Some(source_avd.name.clone());
                if let Some(s) = app.sessions.get_mut(&source_avd.name) {
                    s.is_dragging_touch = true;
                }
                dispatch_touch(app, source_avd, pos, img_rect, broadcast, TouchKind::Down);
            }
        }
    } else if is_dragging && primary_held {
        if let Some(pos) = pointer_pos {
            dispatch_touch(app, source_avd, pos, img_rect, broadcast, TouchKind::Move);
        }
    } else if is_dragging && primary_released {
        if let Some(s) = app.sessions.get_mut(&source_avd.name) {
            s.is_dragging_touch = false;
        }
        if let Some(pos) = pointer_pos {
            dispatch_touch(app, source_avd, pos, img_rect, broadcast, TouchKind::Up);
        }
    }
}

enum TouchKind {
    Down,
    Move,
    Up,
}

fn dispatch_touch(
    app: &AvdManagerApp,
    source_avd: &AvdInfo,
    pos: egui::Pos2,
    img_rect: egui::Rect,
    broadcast: bool,
    kind: TouchKind,
) {
    if broadcast {
        let nx = ((pos.x - img_rect.left()) / img_rect.width().max(1.0)).clamp(0.0, 1.0);
        let ny = ((pos.y - img_rect.top()) / img_rect.height().max(1.0)).clamp(0.0, 1.0);
        for (name, session) in &app.sessions {
            let (dev_w, dev_h) = app
                .avds
                .iter()
                .find(|a| &a.name == name)
                .map(|a| (a.width, a.height))
                .unwrap_or((source_avd.width, source_avd.height));
            let x = (nx * dev_w.saturating_sub(1) as f32).round() as i32;
            let y = (ny * dev_h.saturating_sub(1) as f32).round() as i32;
            let cmd = match kind {
                TouchKind::Down => InputCommand::TouchDown { x, y },
                TouchKind::Move => InputCommand::TouchMove { x, y },
                TouchKind::Up => InputCommand::TouchUp { x, y },
            };
            session.stream.send(cmd);
        }
    } else if let Some(session) = app.sessions.get(&source_avd.name) {
        let (x, y) = map_pointer_to_device(pos, img_rect, source_avd.width, source_avd.height);
        let cmd = match kind {
            TouchKind::Down => InputCommand::TouchDown { x, y },
            TouchKind::Move => InputCommand::TouchMove { x, y },
            TouchKind::Up => InputCommand::TouchUp { x, y },
        };
        session.stream.send(cmd);
    }
}

fn send_key_to_target(app: &AvdManagerApp, target_name: &str, key_name: &str, broadcast: bool) {
    if broadcast {
        for session in app.sessions.values() {
            session.stream.send(InputCommand::KeyPress {
                key: key_name.to_string(),
            });
        }
    } else if let Some(session) = app.sessions.get(target_name) {
        session.stream.send(InputCommand::KeyPress {
            key: key_name.to_string(),
        });
    }
}

fn handle_focused_keyboard(
    app: &AvdManagerApp,
    ui: &egui::Ui,
    focused_name: &str,
    broadcast: bool,
) {
    if ui.ctx().wants_keyboard_input() {
        return;
    }
    let events = ui.input(|i| i.events.clone());
    for ev in events {
        match ev {
            egui::Event::Text(text) => {
                if !text.is_empty() {
                    if broadcast {
                        for session in app.sessions.values() {
                            session
                                .stream
                                .send(InputCommand::Text { text: text.clone() });
                        }
                    } else if let Some(session) = app.sessions.get(focused_name) {
                        session.stream.send(InputCommand::Text { text });
                    }
                }
            }
            egui::Event::Key {
                key, pressed: true, ..
            } => {
                let mapped = match key {
                    egui::Key::Enter => Some("Enter"),
                    egui::Key::Backspace => Some("Backspace"),
                    egui::Key::Delete => Some("Delete"),
                    egui::Key::Tab => Some("Tab"),
                    egui::Key::Escape => Some("GoBack"),
                    egui::Key::Home => Some("GoHome"),
                    egui::Key::ArrowUp => Some("ArrowUp"),
                    egui::Key::ArrowDown => Some("ArrowDown"),
                    egui::Key::ArrowLeft => Some("ArrowLeft"),
                    egui::Key::ArrowRight => Some("ArrowRight"),
                    _ => None,
                };
                if let Some(k) = mapped {
                    send_key_to_target(app, focused_name, k, broadcast);
                }
            }
            _ => {}
        }
    }
}

fn save_avd_screenshot(app: &mut AvdManagerApp, avd: &AvdInfo) {
    let default_name = format!("{}_{}.png", avd.name, Local::now().format("%Y%m%d_%H%M%S"));
    if let Some(path) = rfd::FileDialog::new()
        .set_file_name(&default_name)
        .add_filter("PNG 图片", &["png"])
        .save_file()
    {
        let frame = app
            .sessions
            .get(&avd.name)
            .and_then(|s| s.stream.take_latest_frame());
        let serial = avd.running.as_ref().and_then(|r| r.adb_serial());
        match debug_tools::save_screenshot_png(&app.sdk, serial.as_deref(), frame.as_ref(), &path) {
            Ok(msg) => app.push_log(msg),
            Err(e) => app.push_log(format!("{e}")),
        }
    }
}

fn paint_dot_grid(painter: &egui::Painter, rect: egui::Rect) {
    let step = 24.0;
    let dot_color = egui::Color32::from_rgb(26, 31, 42);
    let mut y = rect.top() + 12.0;
    while y < rect.bottom() - 8.0 {
        let mut x = rect.left() + 12.0;
        while x < rect.right() - 8.0 {
            painter.circle_filled(egui::pos2(x, y), 1.0, dot_color);
            x += step;
        }
        y += step;
    }
}

fn paint_phone_icon(painter: &egui::Painter, rect: egui::Rect, active: bool) {
    let stroke_color = if active {
        theme::ACCENT_GREEN
    } else {
        theme::BORDER_CARD
    };
    let screen_fill = if active {
        theme::ACCENT_GREEN_SOFT
    } else {
        theme::BG_INPUT
    };
    painter.rect_filled(rect, 10.0, theme::BG_BEZEL);
    painter.rect_stroke(
        rect,
        10.0,
        egui::Stroke::new(1.5_f32, stroke_color),
        egui::StrokeKind::Inside,
    );
    let screen = rect.shrink2(egui::vec2(5.0, 9.0));
    painter.rect_filled(screen, 4.0, screen_fill);
    let notch = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + 4.5),
        egui::vec2(14.0, 2.0),
    );
    painter.rect_filled(notch, 1.0, stroke_color);
    let bar = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.bottom() - 4.5),
        egui::vec2(16.0, 2.0),
    );
    painter.rect_filled(bar, 1.0, stroke_color);
}

fn resolve_multi_grid_columns(setting: usize, running_count: usize) -> usize {
    if setting == 0 {
        match running_count {
            0 | 1 => 1,
            2..=4 => 2,
            _ => 3,
        }
    } else {
        setting.clamp(1, 4)
    }
}

fn compute_multi_grid_metrics(grid_h: f32, rows: usize, tile_pad: f32) -> (f32, bool) {
    if rows <= 1 {
        let tile_h = grid_h.max(300.0);
        let needs_scroll = tile_h > grid_h + 1.0;
        (tile_h, needs_scroll)
    } else {
        let gap_total = tile_pad * (rows - 1) as f32;
        let ideal_h = (grid_h - gap_total) / rows as f32;
        let tile_h = ideal_h.max(260.0);
        let total_h = tile_h * rows as f32 + gap_total;
        (tile_h, total_h > grid_h + 1.0)
    }
}

fn multi_tile_shell(
    ui: &mut egui::Ui,
    col_w: f32,
    tile_h: f32,
    border: egui::Stroke,
    header_fn: impl FnOnce(&mut egui::Ui),
    canvas_fn: impl FnOnce(&mut egui::Ui, egui::Rect),
    footer_fn: impl FnOnce(&mut egui::Ui),
) -> (egui::Rect, egui::Rect, egui::Rect) {
    // Allocate a fixed outer rect so every tile in the row is mathematically identical in size and alignment.
    let (tile_rect, _) = ui.allocate_exact_size(egui::vec2(col_w, tile_h), egui::Sense::hover());
    ui.painter().rect_filled(tile_rect, 12.0, theme::BG_CARD);
    ui.painter()
        .rect_stroke(tile_rect, 12.0, border, egui::StrokeKind::Inside);

    let inner = tile_rect.shrink(8.0);
    let header_h = 30.0;
    let footer_h = 30.0;
    let gap = 6.0;

    let header_rect = egui::Rect::from_min_size(inner.min, egui::vec2(inner.width(), header_h));
    let footer_rect = egui::Rect::from_min_size(
        egui::pos2(inner.left(), inner.bottom() - footer_h),
        egui::vec2(inner.width(), footer_h),
    );
    let canvas_top = (header_rect.bottom() + gap).min(footer_rect.top());
    let canvas_bottom = (footer_rect.top() - gap).max(canvas_top);
    let canvas_rect = egui::Rect::from_min_max(
        egui::pos2(inner.left(), canvas_top),
        egui::pos2(inner.right(), canvas_bottom),
    );

    ui.allocate_new_ui(
        egui::UiBuilder::new()
            .max_rect(header_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.set_clip_rect(header_rect);
            header_fn(ui);
        },
    );

    ui.painter().rect_filled(canvas_rect, 8.0, theme::BG_STAGE);
    ui.allocate_new_ui(
        egui::UiBuilder::new()
            .max_rect(canvas_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            ui.set_clip_rect(canvas_rect);
            canvas_fn(ui, canvas_rect);
        },
    );

    ui.allocate_new_ui(
        egui::UiBuilder::new()
            .max_rect(footer_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.set_clip_rect(footer_rect);
            footer_fn(ui);
        },
    );

    (header_rect, canvas_rect, footer_rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_multi_grid_tile_vertical_layout() {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1280.0, 620.0),
            )),
            ..Default::default()
        };
        let col_w = 560.0;
        let tile_h = 580.0;
        let mut left_rects = (
            egui::Rect::NOTHING,
            egui::Rect::NOTHING,
            egui::Rect::NOTHING,
        );
        let mut right_rects = (
            egui::Rect::NOTHING,
            egui::Rect::NOTHING,
            egui::Rect::NOTHING,
        );

        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    left_rects = multi_tile_shell(
                        ui,
                        col_w,
                        tile_h,
                        egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
                        |ui| {
                            ui.label("Api_36 x64 中等屏幕");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let _ = ui.button("停止");
                                    let _ = ui.button("单屏");
                                },
                            );
                        },
                        |_ui, _canvas| {},
                        |ui| {
                            let _ = ui.button("返回");
                            let _ = ui.button("主页");
                        },
                    );
                    right_rects = multi_tile_shell(
                        ui,
                        col_w,
                        tile_h,
                        egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
                        |ui| {
                            ui.label("medium_phone_copy");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let _ = ui.button("停止");
                                    let _ = ui.button("单屏");
                                },
                            );
                        },
                        |_ui, _canvas| {},
                        |ui| {
                            let _ = ui.button("返回");
                            let _ = ui.button("主页");
                        },
                    );
                });
            });
        });

        let (lh, lc, lf) = left_rects;
        let (rh, rc, rf) = right_rects;

        assert!(lc.width() >= col_w - 40.0, "left canvas too narrow: {lc:?}");
        assert!(
            lc.top() >= lh.bottom() - 1.0,
            "left canvas not below header"
        );
        assert!(
            lf.top() >= lc.bottom() - 1.0,
            "left footer not below canvas"
        );
        assert!(lc.height() >= 250.0, "left canvas too short: {lc:?}");

        // Both tiles (CJK vs ASCII titles) must have identical sizes and vertical alignment.
        assert!(
            (lh.top() - rh.top()).abs() < 0.5,
            "header top mismatch: {lh:?} vs {rh:?}"
        );
        assert!(
            (lh.height() - rh.height()).abs() < 0.5,
            "header height mismatch"
        );
        assert!(
            (lc.top() - rc.top()).abs() < 0.5,
            "canvas top mismatch: {lc:?} vs {rc:?}"
        );
        assert!(
            (lc.width() - rc.width()).abs() < 0.5,
            "canvas width mismatch"
        );
        assert!(
            (lc.height() - rc.height()).abs() < 0.5,
            "canvas height mismatch"
        );
        assert!((lf.top() - rf.top()).abs() < 0.5, "footer top mismatch");
        assert!(
            (lf.bottom() - rf.bottom()).abs() < 0.5,
            "footer bottom mismatch"
        );
    }

    #[test]
    fn test_multi_grid_single_row_no_overflow() {
        let tile_pad = 12.0;
        let grid_h = 640.0;

        let (h1, scroll1) = compute_multi_grid_metrics(grid_h, 1, tile_pad);
        assert!(!scroll1, "single row should never scroll when fitting");
        assert!((h1 - grid_h).abs() < 0.5);

        let (h2, scroll2) = compute_multi_grid_metrics(grid_h, 2, tile_pad);
        let total2 = h2 * 2.0 + tile_pad;
        assert!(
            !scroll2,
            "2 rows in 640px should fit without scroll (h2={h2}, total2={total2})"
        );
        assert!(total2 <= grid_h + 0.5);

        let (h3, scroll3) = compute_multi_grid_metrics(grid_h, 3, tile_pad);
        assert!(scroll3, "3 rows in 640px should enable scroll (h3={h3})");
        assert!(h3 >= 260.0);
    }

    #[test]
    fn test_resolve_multi_grid_columns() {
        assert_eq!(resolve_multi_grid_columns(0, 0), 1);
        assert_eq!(resolve_multi_grid_columns(0, 1), 1);
        assert_eq!(resolve_multi_grid_columns(0, 2), 2);
        assert_eq!(resolve_multi_grid_columns(0, 4), 2);
        assert_eq!(resolve_multi_grid_columns(0, 5), 3);

        assert_eq!(resolve_multi_grid_columns(1, 4), 1);
        assert_eq!(resolve_multi_grid_columns(2, 1), 2);
        assert_eq!(resolve_multi_grid_columns(3, 2), 3);
        assert_eq!(resolve_multi_grid_columns(4, 5), 4);
        assert_eq!(resolve_multi_grid_columns(9, 5), 4);
    }
}
