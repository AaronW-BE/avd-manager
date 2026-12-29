use crate::avd::StartOptions;
use crate::debug_tools;
use crate::grpc_client::{map_pointer_to_device, InputCommand, StreamStatus};
use crate::ui::{theme, AvdManagerApp};
use chrono::Local;
use eframe::egui;

pub fn show(app: &mut AvdManagerApp, ui: &mut egui::Ui) {
    let Some(avd) = app.selected_avd_info().cloned() else {
        theme::panel_header(ui, |ui| {
            ui.label(
                egui::RichText::new("视口")
                    .size(15.0)
                    .strong()
                    .color(theme::TEXT_SECONDARY),
            );
        });
        ui.centered_and_justified(|ui| {
            ui.label(
                egui::RichText::new("请在左侧选择一个 AVD 虚拟机")
                    .size(14.0)
                    .color(theme::TEXT_MUTED),
            );
        });
        return;
    };

    let is_running = avd.running.is_some();
    let is_stopping = app.stopping_avd.as_deref() == Some(avd.name.as_str());

    // Unified 48px header bar
    theme::panel_header(ui, |ui| {
        ui.label(
            egui::RichText::new(&avd.name)
                .strong()
                .size(15.5)
                .color(theme::TEXT_PRIMARY),
        );

        let (pill_text, fg, bg, dot) = if is_stopping {
            (
                "正在停止...".into(),
                theme::ACCENT_AMBER_LIGHT,
                theme::ACCENT_AMBER_SOFT,
                theme::ACCENT_AMBER_LIGHT,
            )
        } else if is_running {
            match app.stream.as_ref().map(|s| s.status()) {
                Some(StreamStatus::Connected) => (
                    format!("内嵌在线 · {:.0} FPS", app.last_fps),
                    theme::ACCENT_GREEN_LIGHT,
                    theme::ACCENT_GREEN_SOFT,
                    theme::ACCENT_GREEN,
                ),
                Some(StreamStatus::Connecting) => (
                    "正在连接画面...".into(),
                    theme::ACCENT_AMBER_LIGHT,
                    theme::ACCENT_AMBER_SOFT,
                    theme::ACCENT_AMBER_LIGHT,
                ),
                Some(StreamStatus::Error(_)) => (
                    "等待画面就绪...".into(),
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
            if is_stopping {
                ui.add_enabled(false, theme::danger_soft_button("正在停止..."));
            } else if is_running {
                if ui.add(theme::danger_soft_button("停止虚拟机")).clicked() {
                    app.stop_selected_avd();
                }
            } else {
                if ui
                    .add(theme::ghost_button("独立窗口"))
                    .on_hover_text("使用 AVD 自带窗口启动（应用缩放设置）")
                    .clicked()
                {
                    app.launch_avd(StartOptions {
                        embedded_headless: false,
                        cold_boot: false,
                        custom_scale: Some(avd.window_scale),
                        ..Default::default()
                    });
                }
                if ui
                    .add(theme::ghost_button("冷启动"))
                    .on_hover_text("忽略快启快照，嵌入隐藏窗口冷启动")
                    .clicked()
                {
                    app.launch_avd(StartOptions {
                        embedded_headless: true,
                        cold_boot: true,
                        ..Default::default()
                    });
                }
                if ui
                    .add(theme::success_button("嵌入启动"))
                    .on_hover_text(
                        "隐藏 AVD 原生窗口 (-qt-hide-window)，保留硬件 GPU 加速并将画面嵌入本窗口",
                    )
                    .clicked()
                {
                    app.launch_avd(StartOptions {
                        embedded_headless: true,
                        cold_boot: false,
                        ..Default::default()
                    });
                }
            }
        });
    });

    // Pull latest RGBA frame from gRPC stream into GPU texture
    if let Some(stream) = &app.stream {
        if let Some(frame) = stream.take_latest_frame() {
            if app.last_frame_seq != Some(frame.seq) {
                app.last_frame_seq = Some(frame.seq);
                app.last_fps = frame.fps;
                let color_image = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width, frame.height],
                    &frame.rgba,
                );
                if let Some(tex) = &mut app.screen_tex {
                    tex.set(color_image, egui::TextureOptions::LINEAR);
                } else {
                    app.screen_tex = Some(ui.ctx().load_texture(
                        "emulator_screen",
                        color_image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
        }
    }

    // Reserve space for floating hardware dock at bottom
    let dock_area_h = 56.0;
    let avail = ui.available_size();
    let canvas_size = egui::vec2(avail.x.max(100.0), (avail.y - dock_area_h).max(120.0));
    let (canvas_rect, canvas_resp) =
        ui.allocate_exact_size(canvas_size, egui::Sense::click_and_drag());

    // Subtle studio dot-grid background on obsidian stage
    paint_dot_grid(ui.painter(), canvas_rect);

    if let Some(tex) = &app.screen_tex {
        let tex_size = tex.size_vec2();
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

        // Soft drop shadow behind phone bezel
        let shadow_rect = bezel_rect.translate(egui::vec2(0.0, 10.0));
        ui.painter().rect_filled(
            shadow_rect,
            22.0,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 110),
        );

        // Outer graphite phone bezel
        ui.painter().rect_filled(bezel_rect, 20.0, theme::BG_BEZEL);
        let bezel_stroke = if app.viewport_focused {
            egui::Stroke::new(1.5_f32, theme::ACCENT_BLUE)
        } else {
            egui::Stroke::new(1.0_f32, theme::BORDER_CARD)
        };
        ui.painter()
            .rect_stroke(bezel_rect, 20.0, bezel_stroke, egui::StrokeKind::Outside);

        // Inner screen border + live image
        ui.painter()
            .rect_filled(img_rect.expand(1.0), 10.0, egui::Color32::BLACK);
        ui.painter().image(
            tex.id(),
            img_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );

        // Subtle focus indicator label below bezel when active
        if app.viewport_focused {
            ui.painter().text(
                egui::pos2(bezel_rect.center().x, bezel_rect.bottom() + 10.0),
                egui::Align2::CENTER_TOP,
                "已聚焦 · 键盘输入将直接发送到虚拟机",
                egui::FontId::proportional(10.5),
                theme::ACCENT_BLUE_LIGHT,
            );
        }

        // Handle pointer touch mapping
        let pointer_pos = ui.input(|i| i.pointer.interact_pos());
        let primary_down = ui.input(|i| i.pointer.primary_pressed());
        let primary_released = ui.input(|i| i.pointer.primary_released());
        let primary_held = ui.input(|i| i.pointer.primary_down());

        if primary_down {
            if let Some(pos) = pointer_pos {
                if img_rect.contains(pos) {
                    app.viewport_focused = true;
                    app.is_dragging_touch = true;
                    let (x, y) = map_pointer_to_device(pos, img_rect, avd.width, avd.height);
                    if let Some(stream) = &app.stream {
                        stream.send(InputCommand::TouchDown { x, y });
                    }
                } else {
                    app.viewport_focused = false;
                }
            }
        } else if app.is_dragging_touch && primary_held {
            if let Some(pos) = pointer_pos {
                let (x, y) = map_pointer_to_device(pos, img_rect, avd.width, avd.height);
                if let Some(stream) = &app.stream {
                    stream.send(InputCommand::TouchMove { x, y });
                }
            }
        } else if app.is_dragging_touch && primary_released {
            app.is_dragging_touch = false;
            if let Some(pos) = pointer_pos {
                let (x, y) = map_pointer_to_device(pos, img_rect, avd.width, avd.height);
                if let Some(stream) = &app.stream {
                    stream.send(InputCommand::TouchUp { x, y });
                }
            }
        }

        // Forward keyboard events when viewport is focused
        if app.viewport_focused && !ui.ctx().wants_keyboard_input() {
            let events = ui.input(|i| i.events.clone());
            if let Some(stream) = &app.stream {
                for ev in events {
                    match ev {
                        egui::Event::Text(text) => {
                            if !text.is_empty() {
                                stream.send(InputCommand::Text { text });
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
                                stream.send(InputCommand::KeyPress { key: k.to_string() });
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    } else {
        if canvas_resp.clicked() {
            app.viewport_focused = false;
        }

        // Minimalist centered empty / connecting state card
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
                            // Painted phone silhouette icon
                            let (icon_rect, _) = ui
                                .allocate_exact_size(egui::vec2(52.0, 88.0), egui::Sense::hover());
                            paint_phone_icon(ui.painter(), icon_rect, is_running);

                            ui.add_space(16.0);

                            if is_stopping {
                                ui.label(
                                    egui::RichText::new(&avd.name)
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
                                let status_line = match app.stream.as_ref().map(|s| s.status()) {
                                    Some(StreamStatus::Error(err)) => {
                                        format!("正在等待画面就绪\n{err}")
                                    }
                                    _ => "正在建立 gRPC 实时画面流...".to_string(),
                                };
                                ui.label(
                                    egui::RichText::new(&avd.name)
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
                                    egui::RichText::new(&avd.name)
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
                                    .add_sized(
                                        [200.0, 36.0],
                                        theme::success_button("启动并嵌入画面"),
                                    )
                                    .clicked()
                                {
                                    app.launch_avd(StartOptions {
                                        embedded_headless: true,
                                        cold_boot: false,
                                        ..Default::default()
                                    });
                                }
                            }
                        });
                    });
            },
        );
    }

    // Floating centered bottom hardware dock
    let dock_rect = egui::Rect::from_min_size(
        egui::pos2(canvas_rect.left(), canvas_rect.bottom()),
        egui::vec2(avail.x, dock_area_h),
    );
    ui.painter().rect_filled(dock_rect, 0.0, theme::BG_STAGE);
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
                .unwrap_or(420.0);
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
                            let can_control = is_running && app.stream.is_some();

                            ui.add_enabled_ui(can_control, |ui| {
                                for (label, key_name) in [
                                    ("返回", "GoBack"),
                                    ("主页", "GoHome"),
                                    ("多任务", "AppSwitch"),
                                ] {
                                    if ui.add(theme::dock_button(label)).clicked() {
                                        if let Some(stream) = &app.stream {
                                            stream.send(InputCommand::KeyPress {
                                                key: key_name.to_string(),
                                            });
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
                                        if let Some(stream) = &app.stream {
                                            stream.send(InputCommand::KeyPress {
                                                key: key_name.to_string(),
                                            });
                                        }
                                    }
                                }
                            });

                            ui.add_space(4.0);
                            theme::v_hairline(ui, 18.0);
                            ui.add_space(4.0);

                            if ui
                                .add_enabled(is_running, theme::dock_button("截屏保存"))
                                .clicked()
                            {
                                let default_name = format!(
                                    "{}_{}.png",
                                    avd.name,
                                    Local::now().format("%Y%m%d_%H%M%S")
                                );
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name(&default_name)
                                    .add_filter("PNG 图片", &["png"])
                                    .save_file()
                                {
                                    let frame =
                                        app.stream.as_ref().and_then(|s| s.take_latest_frame());
                                    let serial = avd.running.as_ref().and_then(|r| r.adb_serial());
                                    match debug_tools::save_screenshot_png(
                                        &app.sdk,
                                        serial.as_deref(),
                                        frame.as_ref(),
                                        &path,
                                    ) {
                                        Ok(msg) => app.push_log(msg),
                                        Err(e) => app.push_log(format!("{e}")),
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
    // Speaker notch
    let notch = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + 4.5),
        egui::vec2(14.0, 2.0),
    );
    painter.rect_filled(notch, 1.0, stroke_color);
    // Home pill
    let bar = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.bottom() - 4.5),
        egui::vec2(16.0, 2.0),
    );
    painter.rect_filled(bar, 1.0, stroke_color);
}
