use crate::avd::{self, AVD_PROFILES};
use crate::ui::{theme, AppEvent, AvdManagerApp};
use eframe::egui;

pub fn show(app: &mut AvdManagerApp, ui: &mut egui::Ui) {
    // Unified 48px header bar
    theme::panel_header(ui, |ui| {
        ui.label(
            egui::RichText::new("AVD Manager")
                .size(15.5)
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
        theme::status_pill(
            ui,
            &format!("{} 台", app.avds.len()),
            theme::TEXT_SECONDARY,
            theme::BG_CARD,
            None,
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(theme::ghost_button("刷新")).clicked() {
                app.refresh_avds();
                app.push_log("已刷新 AVD 列表");
            }
        });
    });

    // Reserve footer space (including body frame's 24px vertical padding) so footer never clips
    let footer_height = 168.0;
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
                                    if is_running {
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

                                    ui.label(
                                        egui::RichText::new(&avd.name)
                                            .strong()
                                            .size(13.5)
                                            .color(theme::TEXT_PRIMARY),
                                    );

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if is_running {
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
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {} · {}",
                                        avd.target, avd.abi, avd.device_name
                                    ))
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
                                "ID: {}\nINI: {}",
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
                            app.sync_grpc_stream();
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
            let can_delete = app
                .selected_avd_info()
                .map(|a| a.running.is_none())
                .unwrap_or(false);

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
            if ui
                .add_enabled_ui(can_delete, |ui| {
                    ui.add_sized(
                        [ui.available_width(), 30.0],
                        theme::danger_soft_button("删除选中 AVD"),
                    )
                })
                .inner
                .clicked()
            {
                app.confirm_delete_avd = app.selected_avd.clone();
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

pub fn show_modals(app: &mut AvdManagerApp, ctx: &egui::Context) {
    if app.show_create_modal {
        let mut open = true;
        egui::Window::new("新建 AVD 虚拟机")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_min_width(360.0);
                ui.label(
                    egui::RichText::new("选择设备模板（通过 android CLI 自动创建）：")
                        .size(12.5)
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(8.0);
                for (idx, (id, label)) in AVD_PROFILES.iter().enumerate() {
                    let selected = app.create_profile_idx == idx;
                    let frame_resp = egui::Frame::new()
                        .fill(if selected {
                            theme::BG_CARD_SELECTED
                        } else {
                            theme::BG_INPUT
                        })
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            if selected {
                                theme::BORDER_ACCENT
                            } else {
                                theme::BORDER_SUBTLE
                            },
                        ))
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.radio_value(
                                &mut app.create_profile_idx,
                                idx,
                                format!("{label}  ·  {id}"),
                            );
                        });
                    if frame_resp.response.interact(egui::Sense::click()).clicked() {
                        app.create_profile_idx = idx;
                    }
                    ui.add_space(4.0);
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "提示：若对应系统镜像尚未下载，首次创建会下载约 1.8 GB 镜像。",
                    )
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
                );
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::primary_button("立即创建")).clicked() {
                        let profile = AVD_PROFILES[app.create_profile_idx].0.to_string();
                        let sdk = app.sdk.clone();
                        let tx = app.event_tx.clone();
                        let ctx = app.egui_ctx.clone();
                        app.busy_task = Some(format!("正在创建 AVD ({profile})"));
                        app.push_log(format!("开始创建 AVD: {profile}"));
                        app.show_create_modal = false;
                        app.runtime.spawn(async move {
                            let res = tokio::task::spawn_blocking(move || {
                                avd::create_avd(&sdk, &profile)
                            })
                            .await
                            .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
                            match res {
                                Ok(msg) => {
                                    let _ = tx.send(AppEvent::Log(format!("创建成功: {msg}")));
                                    let _ = tx.send(AppEvent::TaskFinished {
                                        label: "创建 AVD 完成".into(),
                                        ok: true,
                                    });
                                }
                                Err(e) => {
                                    let _ = tx.send(AppEvent::Log(format!("{e}")));
                                    let _ = tx.send(AppEvent::TaskFinished {
                                        label: "创建 AVD 失败".into(),
                                        ok: false,
                                    });
                                }
                            }
                            let _ = tx.send(AppEvent::RefreshAvds);
                            ctx.request_repaint();
                        });
                    }
                    if ui.add(theme::ghost_button("取消")).clicked() {
                        app.show_create_modal = false;
                    }
                });
            });
        if !open {
            app.show_create_modal = false;
        }
    }

    if let Some(target_name) = app.confirm_delete_avd.clone() {
        let mut keep_open = true;
        egui::Window::new("确认删除 AVD")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .open(&mut keep_open)
            .show(ctx, |ui| {
                ui.set_min_width(340.0);
                ui.label(
                    egui::RichText::new(format!(
                        "确定要永久删除虚拟机 “{target_name}” 及其所有快照数据吗？此操作无法撤销。"
                    ))
                    .size(13.0)
                    .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::danger_solid_button("确认删除")).clicked() {
                        let sdk = app.sdk.clone();
                        let tx = app.event_tx.clone();
                        let ctx = app.egui_ctx.clone();
                        let name = target_name.clone();
                        app.busy_task = Some(format!("正在删除 {name}"));
                        app.push_log(format!("开始删除 AVD: {name}"));
                        app.confirm_delete_avd = None;
                        app.runtime.spawn(async move {
                            let res =
                                tokio::task::spawn_blocking(move || avd::delete_avd(&sdk, &name))
                                    .await
                                    .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
                            match res {
                                Ok(msg) => {
                                    let _ = tx.send(AppEvent::Log(msg));
                                    let _ = tx.send(AppEvent::TaskFinished {
                                        label: "删除完成".into(),
                                        ok: true,
                                    });
                                }
                                Err(e) => {
                                    let _ = tx.send(AppEvent::Log(format!("{e}")));
                                    let _ = tx.send(AppEvent::TaskFinished {
                                        label: "删除失败".into(),
                                        ok: false,
                                    });
                                }
                            }
                            let _ = tx.send(AppEvent::RefreshAvds);
                            ctx.request_repaint();
                        });
                    }
                    if ui.add(theme::ghost_button("取消")).clicked() {
                        app.confirm_delete_avd = None;
                    }
                });
            });
        if !keep_open {
            app.confirm_delete_avd = None;
        }
    }
}
