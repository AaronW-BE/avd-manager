use crate::avd::{self, StartOptions};
use crate::debug_tools;
use crate::snapshot;
use crate::ui::{theme, AppEvent, AvdManagerApp, DisplayForm, InspectorTab};
use eframe::egui;

pub fn show(app: &mut AvdManagerApp, ui: &mut egui::Ui) {
    // Unified 48px header bar with segmented tab control + collapse button
    theme::panel_header(ui, |ui| {
        let track_w = (ui.available_width() - 40.0).max(180.0);
        egui::Frame::new()
            .fill(theme::BG_DOCK)
            .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(3))
            .show(ui, |ui| {
                ui.set_width(track_w - 6.0);
                ui.columns(3, |cols| {
                    let tabs = [
                        (InspectorTab::Snapshots, "快照检查点"),
                        (InspectorTab::DisplayConfig, "显示与配置"),
                        (InspectorTab::DebugTools, "调试工具"),
                    ];
                    for (idx, (tab, label)) in tabs.into_iter().enumerate() {
                        let active = std::mem::discriminant(&app.inspector_tab)
                            == std::mem::discriminant(&tab);
                        let btn = egui::Button::new(egui::RichText::new(label).size(12.0).color(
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
                        .corner_radius(egui::CornerRadius::same(6))
                        .min_size(egui::vec2(cols[idx].available_width(), 26.0))
                        .wrap_mode(egui::TextWrapMode::Truncate);
                        if cols[idx].add(btn).clicked() {
                            app.inspector_tab = tab;
                        }
                    }
                });
            });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(theme::ghost_button("»"))
                .on_hover_text("收起右侧面板 (Ctrl+I)")
                .clicked()
            {
                app.show_right_inspector = false;
            }
        });
    });

    egui::Frame::new()
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| match app.inspector_tab {
            InspectorTab::Snapshots => show_snapshots_tab(app, ui),
            InspectorTab::DisplayConfig => show_display_tab(app, ui),
            InspectorTab::DebugTools => show_debug_tab(app, ui),
        });
}

fn show_snapshots_tab(app: &mut AvdManagerApp, ui: &mut egui::Ui) {
    let Some(avd) = app.selected_avd_info().cloned() else {
        ui.label(egui::RichText::new("请先选择一个 AVD").color(theme::TEXT_MUTED));
        return;
    };
    let serial = avd.running.as_ref().and_then(|r| r.adb_serial());
    let is_running = serial.is_some();

    // New snapshot card
    theme::section_card(ui, Some("新建检查点"), |ui| {
        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 144.0).max(100.0);
            ui.add(
                egui::TextEdit::singleline(&mut app.new_snapshot_name)
                    .hint_text("例如 clean_state")
                    .margin(egui::Margin::symmetric(8, 6))
                    .desired_width(input_w),
            );
            if ui
                .add_enabled(is_running, theme::primary_button("保存"))
                .clicked()
            {
                if let Some(serial_str) = serial.clone() {
                    let name = app.new_snapshot_name.trim().to_string();
                    let sdk = app.sdk.clone();
                    let tx = app.event_tx.clone();
                    let ctx = app.egui_ctx.clone();
                    app.busy_task = Some(format!("正在保存快照 {name}"));
                    app.push_log(format!("开始保存快照: {name}"));
                    app.runtime.spawn(async move {
                        let res = tokio::task::spawn_blocking(move || {
                            snapshot::save_snapshot(&sdk, &serial_str, &name)
                        })
                        .await
                        .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
                        match res {
                            Ok(msg) => {
                                let _ = tx.send(AppEvent::Log(msg));
                                let _ = tx.send(AppEvent::TaskFinished {
                                    label: "保存快照完成".into(),
                                    ok: true,
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(AppEvent::Log(format!("{e}")));
                                let _ = tx.send(AppEvent::TaskFinished {
                                    label: "保存快照失败".into(),
                                    ok: false,
                                });
                            }
                        }
                        let _ = tx.send(AppEvent::RefreshSnapshots);
                        ctx.request_repaint();
                    });
                }
            }
            if ui.add(theme::ghost_button("刷新")).clicked() {
                app.snapshots = snapshot::list_snapshots(&avd.avd_dir);
            }
        });

        if !is_running {
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new("启动后可在线保存与回滚；离线支持“只读启动”和删除。")
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
            );
        }
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("已有检查点")
                .size(11.5)
                .strong()
                .color(theme::TEXT_MUTED),
        );
        theme::status_pill(
            ui,
            &format!("{}", app.snapshots.len()),
            theme::TEXT_SECONDARY,
            theme::BG_CARD,
            None,
        );
    });
    ui.add_space(4.0);

    let snaps = app.snapshots.clone();
    egui::ScrollArea::vertical()
        .id_salt("snapshots_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if snaps.is_empty() {
                theme::section_card(ui, None, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("暂无快照检查点")
                                .size(13.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.label(
                            egui::RichText::new("虚拟机运行后输入名称并点击“保存”创建。")
                                .size(11.5)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(10.0);
                    });
                });
                return;
            }

            for snap in snaps {
                theme::section_card(ui, None, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(&snap.name)
                                .strong()
                                .size(13.5)
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            theme::status_pill(
                                ui,
                                &snap.size_human(),
                                theme::TEXT_SECONDARY,
                                theme::BG_INPUT,
                                None,
                            );
                        });
                    });
                    ui.label(
                        egui::RichText::new(format!("修改时间  {}", snap.modified_at))
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(is_running, theme::secondary_button("回滚加载"))
                            .clicked()
                        {
                            if let Some(serial_str) = serial.clone() {
                                let name = snap.name.clone();
                                let sdk = app.sdk.clone();
                                let tx = app.event_tx.clone();
                                let ctx = app.egui_ctx.clone();
                                app.busy_task = Some(format!("正在回滚 {name}"));
                                app.push_log(format!("开始回滚快照: {name}"));
                                app.runtime.spawn(async move {
                                    let res = tokio::task::spawn_blocking(move || {
                                        snapshot::load_snapshot(&sdk, &serial_str, &name)
                                    })
                                    .await
                                    .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
                                    match res {
                                        Ok(msg) => {
                                            let _ = tx.send(AppEvent::Log(msg));
                                            let _ = tx.send(AppEvent::TaskFinished {
                                                label: "回滚完成".into(),
                                                ok: true,
                                            });
                                        }
                                        Err(e) => {
                                            let _ = tx.send(AppEvent::Log(format!("{e}")));
                                            let _ = tx.send(AppEvent::TaskFinished {
                                                label: "回滚失败".into(),
                                                ok: false,
                                            });
                                        }
                                    }
                                    ctx.request_repaint();
                                });
                            }
                        }

                        if ui
                            .add_enabled(!is_running, theme::ghost_button("只读启动"))
                            .on_hover_text("从该快照启动，且退出时不覆盖快照")
                            .clicked()
                        {
                            app.launch_avd(StartOptions {
                                embedded_headless: true,
                                cold_boot: false,
                                snapshot_name: Some(snap.name.clone()),
                                read_only_snapshot: true,
                                custom_scale: None,
                            });
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(theme::danger_soft_button("删除")).clicked() {
                                let name = snap.name.clone();
                                if let Some(serial_str) = serial.clone() {
                                    let sdk = app.sdk.clone();
                                    let tx = app.event_tx.clone();
                                    let ctx = app.egui_ctx.clone();
                                    app.runtime.spawn(async move {
                                        let res = tokio::task::spawn_blocking(move || {
                                            snapshot::delete_snapshot(&sdk, &serial_str, &name)
                                        })
                                        .await
                                        .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
                                        match res {
                                            Ok(msg) => {
                                                let _ = tx.send(AppEvent::Log(msg));
                                            }
                                            Err(e) => {
                                                let _ = tx.send(AppEvent::Log(format!("{e}")));
                                            }
                                        }
                                        let _ = tx.send(AppEvent::RefreshSnapshots);
                                        ctx.request_repaint();
                                    });
                                } else {
                                    match snapshot::delete_snapshot_offline(&avd.avd_dir, &name) {
                                        Ok(msg) => app.push_log(msg),
                                        Err(e) => app.push_log(format!("{e}")),
                                    }
                                    app.snapshots = snapshot::list_snapshots(&avd.avd_dir);
                                }
                            }
                        });
                    });
                });
                ui.add_space(8.0);
            }
        });
}

fn show_display_tab(app: &mut AvdManagerApp, ui: &mut egui::Ui) {
    let Some(avd) = app.selected_avd_info().cloned() else {
        ui.label(egui::RichText::new("请先选择一个 AVD").color(theme::TEXT_MUTED));
        return;
    };
    let mut form = app
        .display_form
        .take()
        .unwrap_or_else(|| DisplayForm::from_avd(&avd));

    egui::ScrollArea::vertical()
        .id_salt("display_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            theme::section_card(ui, Some("硬件与显示参数 (config.ini)"), |ui| {
                egui::Grid::new("display_grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("屏幕宽度 (px)").color(theme::TEXT_SECONDARY));
                        ui.add(egui::TextEdit::singleline(&mut form.width).desired_width(140.0));
                        ui.end_row();

                        ui.label(egui::RichText::new("屏幕高度 (px)").color(theme::TEXT_SECONDARY));
                        ui.add(egui::TextEdit::singleline(&mut form.height).desired_width(140.0));
                        ui.end_row();

                        ui.label(
                            egui::RichText::new("像素密度 (dpi)").color(theme::TEXT_SECONDARY),
                        );
                        ui.add(egui::TextEdit::singleline(&mut form.density).desired_width(140.0));
                        ui.end_row();

                        ui.label(egui::RichText::new("内存 RAM (MB)").color(theme::TEXT_SECONDARY));
                        ui.add(egui::TextEdit::singleline(&mut form.ram_mb).desired_width(140.0));
                        ui.end_row();

                        ui.label(egui::RichText::new("独立窗口缩放").color(theme::TEXT_SECONDARY));
                        ui.add(egui::Slider::new(&mut form.window_scale, 0.15..=1.0).step_by(0.05));
                        ui.end_row();
                    });

                ui.add_space(6.0);
                ui.checkbox(
                    &mut form.show_device_frame,
                    "显示设备外框 (showDeviceFrame)",
                );

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(theme::primary_button("保存显示配置")).clicked() {
                        let parsed = (
                            form.width.trim().parse::<u32>(),
                            form.height.trim().parse::<u32>(),
                            form.density.trim().parse::<u32>(),
                            form.ram_mb.trim().parse::<u32>(),
                        );
                        if let (Ok(w), Ok(h), Ok(d), Ok(r)) = parsed {
                            match avd::save_display_settings(
                                &avd,
                                w,
                                h,
                                d,
                                r,
                                form.show_device_frame,
                                form.window_scale,
                            ) {
                                Ok(()) => {
                                    form.raw_config_ini =
                                        avd::read_raw_config_ini(&avd.avd_dir).unwrap_or_default();
                                    app.push_log(format!(
                                        "已保存 {} 的显示配置（重启虚拟机后生效）",
                                        avd.name
                                    ));
                                    app.refresh_avds();
                                }
                                Err(e) => app.push_log(format!("{e}")),
                            }
                        } else {
                            app.push_log("配置保存失败：宽/高/DPI/RAM 必须是正整数");
                        }
                    }
                    if ui.add(theme::ghost_button("重新读取")).clicked() {
                        form = DisplayForm::from_avd(&avd);
                    }
                });
            });

            ui.add_space(10.0);

            theme::section_card(ui, Some("Windows 高分屏兼容"), |ui| {
                let mut dpi_fix = app.high_dpi_fix;
                if ui
                    .checkbox(&mut dpi_fix, "启用 HIGHDPIAWARE 兼容覆盖")
                    .changed()
                {
                    match avd::set_high_dpi_fix(&app.sdk, dpi_fix) {
                        Ok(()) => {
                            app.high_dpi_fix = dpi_fix;
                            app.push_log(if dpi_fix {
                                "已启用 qemu-system-x86_64.exe 的 HIGHDPIAWARE 注册表修复"
                            } else {
                                "已移除 HIGHDPIAWARE 注册表修复"
                            });
                        }
                        Err(e) => app.push_log(format!("{e}")),
                    }
                }
                ui.label(
                    egui::RichText::new(
                        "仅影响“独立窗口”启动模式，防止 2K/4K 屏下窗口被系统二次放大裁切。",
                    )
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
                );
            });

            ui.add_space(10.0);

            theme::section_card(ui, Some("高级配置"), |ui| {
                ui.collapsing("直接编辑 config.ini", |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut form.raw_config_ini)
                            .font(egui::TextStyle::Monospace)
                            .desired_rows(14)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(6.0);
                    if ui.add(theme::primary_button("写入 config.ini")).clicked() {
                        match avd::write_raw_config_ini(&avd.avd_dir, &form.raw_config_ini) {
                            Ok(()) => {
                                app.push_log(format!("已写入 {}/config.ini", avd.name));
                                app.refresh_avds();
                            }
                            Err(e) => app.push_log(format!("{e}")),
                        }
                    }
                });
            });
        });

    app.display_form = Some(form);
}

fn show_debug_tab(app: &mut AvdManagerApp, ui: &mut egui::Ui) {
    let Some(avd) = app.selected_avd_info().cloned() else {
        ui.label(egui::RichText::new("请先选择一个 AVD").color(theme::TEXT_MUTED));
        return;
    };
    let serial = avd.running.as_ref().and_then(|r| r.adb_serial());
    let is_running = serial.is_some();

    theme::section_card(ui, Some("快捷调试"), |ui| {
        egui::Grid::new("debug_actions_grid")
            .num_columns(2)
            .spacing([8.0, 8.0])
            .show(ui, |ui| {
                let col_w = (ui.available_width() - 8.0) * 0.5;
                if ui
                    .add_enabled_ui(is_running, |ui| {
                        ui.add_sized([col_w, 32.0], theme::primary_button("安装 APK..."))
                    })
                    .inner
                    .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Android 安装包", &["apk"])
                        .pick_file()
                    {
                        app.install_apk_path(path);
                    }
                }
                if ui
                    .add_sized([col_w, 32.0], theme::ghost_button("打开 AVD 目录"))
                    .clicked()
                {
                    if let Err(e) = debug_tools::open_avd_folder(&avd.avd_dir) {
                        app.push_log(format!("{e}"));
                    }
                }
                ui.end_row();

                if ui
                    .add_sized([col_w, 32.0], theme::ghost_button("读取 emulator.log"))
                    .clicked()
                {
                    let name = avd.name.clone();
                    let tx = app.event_tx.clone();
                    let ctx = app.egui_ctx.clone();
                    app.runtime.spawn(async move {
                        let text = tokio::task::spawn_blocking(move || {
                            debug_tools::read_emulator_log(&name, 120)
                        })
                        .await
                        .unwrap_or_default();
                        let _ = tx.send(AppEvent::EmulatorLogLoaded(text));
                        ctx.request_repaint();
                    });
                }
                if ui
                    .add_enabled_ui(is_running, |ui| {
                        ui.add_sized([col_w, 32.0], theme::ghost_button("读取 Logcat"))
                    })
                    .inner
                    .clicked()
                {
                    if let Some(serial_str) = serial {
                        let sdk = app.sdk.clone();
                        let tx = app.event_tx.clone();
                        let ctx = app.egui_ctx.clone();
                        app.runtime.spawn(async move {
                            let res = tokio::task::spawn_blocking(move || {
                                debug_tools::read_logcat_tail(&sdk, &serial_str, 150)
                            })
                            .await
                            .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
                            match res {
                                Ok(content) => {
                                    let _ = tx.send(AppEvent::EmulatorLogLoaded(content));
                                }
                                Err(e) => {
                                    let _ = tx.send(AppEvent::Log(format!("{e}")));
                                }
                            }
                            ctx.request_repaint();
                        });
                    }
                }
                ui.end_row();
            });

        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("支持将 .apk 文件直接拖拽到窗口任意位置快速安装。")
                .size(11.5)
                .color(theme::TEXT_MUTED),
        );
    });

    ui.add_space(10.0);

    theme::section_card(ui, None, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("操作日志")
                    .size(12.0)
                    .strong()
                    .color(theme::TEXT_SECONDARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("清空")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        )
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(egui::Stroke::NONE)
                        .wrap_mode(egui::TextWrapMode::Truncate),
                    )
                    .clicked()
                {
                    app.action_logs.clear();
                }
            });
        });
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(theme::BG_INPUT)
            .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius::same(7))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("action_log_scroll")
                    .max_height(180.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if app.action_logs.is_empty() {
                            ui.label(
                                egui::RichText::new("暂无操作记录")
                                    .monospace()
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        } else {
                            for line in &app.action_logs {
                                ui.label(
                                    egui::RichText::new(line)
                                        .monospace()
                                        .size(11.0)
                                        .color(egui::Color32::from_rgb(203, 213, 225)),
                                );
                            }
                        }
                    });
            });
    });

    ui.add_space(10.0);

    theme::section_card(ui, Some("模拟器 / Logcat 输出"), |ui| {
        egui::Frame::new()
            .fill(theme::BG_INPUT)
            .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius::same(7))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                egui::ScrollArea::both()
                    .id_salt("emu_log_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let text = if app.emulator_log_view.is_empty() {
                            "点击上方“读取 emulator.log”或“读取 Logcat”查看日志输出。"
                        } else {
                            &app.emulator_log_view
                        };
                        ui.label(
                            egui::RichText::new(text)
                                .monospace()
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    });
            });
    });
}
