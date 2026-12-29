use crate::ui::{theme, AvdManagerApp};
use eframe::egui;

pub fn show(app: &mut AvdManagerApp, ui: &mut egui::Ui) {
    let running_count = app.running_avd_count();

    // Unified 48px header bar
    theme::panel_header(ui, |ui| {
        ui.label(
            egui::RichText::new("AVD Manager")
                .size(15.5)
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
        if running_count > 0 {
            theme::status_pill(
                ui,
                &format!("{running_count} 运行中"),
                theme::ACCENT_GREEN_LIGHT,
                theme::ACCENT_GREEN_SOFT,
                None,
            );
        } else {
            theme::status_pill(
                ui,
                &format!("{} 台", app.avds.len()),
                theme::TEXT_SECONDARY,
                theme::BG_CARD,
                None,
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(theme::ghost_button("«"))
                .on_hover_text("收起左侧栏 (Ctrl+B)")
                .clicked()
            {
                app.show_left_sidebar = false;
            }
            if ui.add(theme::ghost_button("刷新")).clicked() {
                app.refresh_avds();
                app.push_log("已刷新 AVD 列表");
            }
        });
    });

    // Reserve footer space (including body frame's 24px vertical padding) so footer never clips
    let footer_height = 204.0;
    let body_outer_h = (ui.available_height() - footer_height).max(80.0);
    let body_inner_h = (body_outer_h - 24.0).max(56.0);

    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 12))
        .show(ui, |ui| {
            ui.set_min_height(body_inner_h);
            ui.set_max_height(body_inner_h);

            if let Some(busy) = &app.busy_task {
                egui::Frame::new()
                    .fill(theme::ACCENT_BLUE_SOFT)
                    .stroke(egui::Stroke::new(1.0_f32, theme::ACCENT_BLUE))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                egui::RichText::new(busy)
                                    .size(12.0)
                                    .color(theme::ACCENT_BLUE_LIGHT),
                            );
                        });
                    });
                ui.add_space(10.0);
            }

            ui.label(
                egui::RichText::new("虚拟设备")
                    .size(11.5)
                    .strong()
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .id_salt("avd_list_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if app.avds.is_empty() {
                        ui.add_space(20.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("未检测到 AVD")
                                    .size(13.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.label(
                                egui::RichText::new("点击下方“新建 AVD”创建设备")
                                    .size(11.5)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                    }

                    let mut clicked_name = None;
                    for avd in &app.avds {
                        let is_selected = app.selected_avd.as_deref() == Some(avd.name.as_str());
                        let is_running = avd.running.is_some();
                        let is_stopping = app.stopping_avds.contains(&avd.name);

                        let card_id = ui.make_persistent_id(("avd_card", &avd.name));
                        let is_hovered = ui
                            .ctx()
                            .read_response(card_id)
                            .map(|r| r.hovered())
                            .unwrap_or(false);
                        let fill = if is_selected {
                            theme::BG_CARD_SELECTED
                        } else if is_hovered {
                            theme::BG_CARD_HOVER
                        } else {
                            theme::BG_CARD
                        };
                        let stroke = if is_selected {
                            egui::Stroke::new(1.0_f32, theme::BORDER_ACCENT)
                        } else {
                            egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
                        };

                        let card_resp = egui::Frame::new()
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(egui::CornerRadius::same(10))
                            .inner_margin(egui::Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    // Status dot with subtle halo when online
                                    let (dot_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(12.0, 12.0),
                                        egui::Sense::hover(),
                                    );
                                    if is_stopping {
                                        ui.painter().circle_filled(
                                            dot_rect.center(),
                                            3.5,
                                            theme::ACCENT_AMBER_LIGHT,
                                        );
                                    } else if is_running {
                                        ui.painter().circle_filled(
                                            dot_rect.center(),
                                            6.0,
                                            egui::Color32::from_rgba_unmultiplied(34, 197, 94, 55),
                                        );
                                        ui.painter().circle_filled(
                                            dot_rect.center(),
                                            3.5,
                                            theme::ACCENT_GREEN,
                                        );
                                    } else {
                                        ui.painter().circle_filled(
                                            dot_rect.center(),
                                            3.5,
                                            theme::TEXT_MUTED,
                                        );
                                    }

                                    let title_w = (ui.available_width() - 62.0).max(60.0);
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(title_w, 20.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_clip_rect(ui.max_rect());
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(avd.title())
                                                        .strong()
                                                        .size(13.5)
                                                        .color(theme::TEXT_PRIMARY),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if is_stopping {
                                                theme::status_pill(
                                                    ui,
                                                    "停止中",
                                                    theme::ACCENT_AMBER_LIGHT,
                                                    theme::ACCENT_AMBER_SOFT,
                                                    None,
                                                );
                                            } else if is_running {
                                                theme::status_pill(
                                                    ui,
                                                    "在线",
                                                    theme::ACCENT_GREEN_LIGHT,
                                                    theme::ACCENT_GREEN_SOFT,
                                                    None,
                                                );
                                            } else {
                                                theme::status_pill(
                                                    ui,
                                                    "离线",
                                                    theme::TEXT_MUTED,
                                                    theme::BG_INPUT,
                                                    None,
                                                );
                                            }
                                        },
                                    );
                                });

                                ui.add_space(4.0);
                                let meta_line = if avd.title() != avd.name {
                                    format!("{} · {} · {}", avd.name, avd.target, avd.abi)
                                } else {
                                    format!("{} · {} · {}", avd.target, avd.abi, avd.device_name)
                                };
                                ui.label(
                                    egui::RichText::new(meta_line)
                                        .size(11.5)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{}×{} · {} dpi · {} MB",
                                        avd.width, avd.height, avd.density, avd.ram_mb
                                    ))
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                                );

                                if let Some(r) = &avd.running {
                                    ui.add_space(6.0);
                                    let port_text = r
                                        .grpc_port
                                        .map(|p| format!("gRPC :{p} · PID {}", r.pid))
                                        .unwrap_or_else(|| format!("PID {}", r.pid));
                                    theme::status_pill(
                                        ui,
                                        &port_text,
                                        theme::ACCENT_GREEN_LIGHT,
                                        theme::ACCENT_GREEN_SOFT,
                                        None,
                                    );
                                }
                            });

                        // Left accent stripe for selected card
                        if is_selected {
                            let r = card_resp.response.rect;
                            let bar = egui::Rect::from_min_size(
                                egui::pos2(r.left() + 1.0, r.top() + 8.0),
                                egui::vec2(3.0, (r.height() - 16.0).max(8.0)),
                            );
                            ui.painter().rect_filled(bar, 2.0, theme::ACCENT_BLUE);
                        }

                        let resp = ui
                            .interact(card_resp.response.rect, card_id, egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(format!(
                                "显示名: {}\nID: {}\nINI: {}",
                                avd.display_name,
                                avd.id,
                                avd.ini_path.display()
                            ));
                        if resp.clicked() {
                            clicked_name = Some(avd.name.clone());
                        }
                        ui.add_space(8.0);
                    }

                    if let Some(name) = clicked_name {
                        if app.selected_avd.as_deref() != Some(name.as_str()) {
                            app.selected_avd = Some(name);
                            app.sync_selected_metadata();
                        }
                    }
                });
        });

    // Pinned bottom action bar & SDK info
    theme::hairline(ui);
    egui::Frame::new()
        .fill(theme::BG_PANEL)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            let selected_name = app.selected_avd.clone();
            let is_selected_stopped = app
                .selected_avd_info()
                .map(|a| a.running.is_none() && !app.stopping_avds.contains(&a.name))
                .unwrap_or(false);
            let has_selected = selected_name.is_some();

            if ui
                .add_sized(
                    [ui.available_width(), 32.0],
                    theme::primary_button("+ 新建 AVD"),
                )
                .clicked()
            {
                app.show_create_modal = true;
            }
            ui.add_space(6.0);

            ui.columns(2, |cols| {
                let edit_btn = cols[0]
                    .add_enabled_ui(has_selected, |ui| {
                        ui.add_sized(
                            [ui.available_width(), 30.0],
                            theme::secondary_button("编辑配置"),
                        )
                    })
                    .inner
                    .on_hover_text("编辑虚拟机名称与分组配置");
                if edit_btn.clicked() {
                    if let Some(name) = &selected_name {
                        app.open_edit_modal(name);
                    }
                }

                let clone_btn = cols[1]
                    .add_enabled_ui(is_selected_stopped, |ui| {
                        ui.add_sized(
                            [ui.available_width(), 30.0],
                            theme::secondary_button("复制 AVD"),
                        )
                    })
                    .inner
                    .on_disabled_hover_text("请先停止该虚拟机后再复制");
                if clone_btn.clicked() {
                    if let Some(name) = &selected_name {
                        app.open_clone_modal(name);
                    }
                }
            });

            ui.add_space(6.0);
            if ui
                .add_enabled_ui(is_selected_stopped, |ui| {
                    ui.add_sized(
                        [ui.available_width(), 30.0],
                        theme::danger_soft_button("删除选中 AVD"),
                    )
                })
                .inner
                .clicked()
            {
                app.confirm_delete_avd = selected_name;
            }

            ui.add_space(8.0);
            let sdk_str = app.sdk.sdk_root.display().to_string();
            let avd_str = app.sdk.avd_home.display().to_string();
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("SDK  {sdk_str}"))
                        .size(10.5)
                        .color(theme::TEXT_MUTED),
                )
                .truncate(),
            )
            .on_hover_text(&sdk_str);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("AVD  {avd_str}"))
                        .size(10.5)
                        .color(theme::TEXT_MUTED),
                )
                .truncate(),
            )
            .on_hover_text(&avd_str);
        });
}
