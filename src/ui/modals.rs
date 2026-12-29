use crate::avd::{self, AvdEditConfig, AVD_PROFILES};
use crate::ui::{theme, AppEvent, AvdManagerApp, EditAvdModalState};
use eframe::egui;

pub fn show_all(app: &mut AvdManagerApp, ctx: &egui::Context) {
    show_create_modal(app, ctx);
    show_delete_modal(app, ctx);
    show_edit_modal(app, ctx);
    show_clone_modal(app, ctx);
}

fn show_create_modal(app: &mut AvdManagerApp, ctx: &egui::Context) {
    if !app.show_create_modal {
        return;
    }
    let mut open = true;
    egui::Window::new("新建 AVD 虚拟机")
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(380.0);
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
                egui::RichText::new("提示：若对应系统镜像尚未下载，首次创建会下载约 1.8 GB 镜像。")
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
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
        });
    if !open {
        app.show_create_modal = false;
    }
}

fn show_delete_modal(app: &mut AvdManagerApp, ctx: &egui::Context) {
    let Some(target_name) = app.confirm_delete_avd.clone() else {
        return;
    };
    let mut keep_open = true;
    egui::Window::new("确认删除 AVD")
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .open(&mut keep_open)
        .show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(
                egui::RichText::new(format!(
                    "确定要永久删除虚拟机 “{target_name}” 及其所有快照数据吗？此操作无法撤销。"
                ))
                .size(13.0)
                .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(14.0);
            ui.horizontal(|ui| {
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
        });
    if !keep_open {
        app.confirm_delete_avd = None;
    }
}

fn show_edit_modal(app: &mut AvdManagerApp, ctx: &egui::Context) {
    let Some(mut state) = app.edit_modal.take() else {
        return;
    };
    let mut open = true;
    let mut close_without_save = false;
    let mut save_result: Option<Result<String, String>> = None;

    egui::Window::new(format!("编辑虚拟机配置  ·  {}", state.original_name))
        .id(egui::Id::new("edit_avd_modal"))
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(540.0);

            if state.is_running {
                egui::Frame::new()
                    .fill(theme::ACCENT_AMBER_SOFT)
                    .stroke(egui::Stroke::new(1.0_f32, theme::ACCENT_AMBER_LIGHT))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(
                                "当前虚拟机正在运行：名称已锁定（停止后可重命名），其余配置修改将于重启后生效。",
                            )
                            .size(11.5)
                            .color(theme::ACCENT_AMBER_LIGHT),
                        );
                    });
                ui.add_space(8.0);
            }

            egui::ScrollArea::vertical()
                .id_salt("edit_avd_scroll")
                .max_height(490.0)
                .show(ui, |ui| {
                    // Group 1: 基本信息
                    theme::section_card(ui, Some("基本信息"), |ui| {
                        egui::Grid::new("edit_basic_grid")
                            .num_columns(2)
                            .spacing([14.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("AVD 名称 (ID)").color(theme::TEXT_SECONDARY),
                                );
                                ui.add_enabled(
                                    !state.is_running,
                                    egui::TextEdit::singleline(&mut state.new_name)
                                        .hint_text("仅限英文字母、数字、_ - .")
                                        .desired_width(300.0)
                                        .margin(egui::Margin::symmetric(8, 5)),
                                );
                                ui.end_row();

                                ui.label(
                                    egui::RichText::new("显示名称").color(theme::TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.display_name)
                                        .hint_text("支持中文与空格")
                                        .desired_width(300.0)
                                        .margin(egui::Margin::symmetric(8, 5)),
                                );
                                ui.end_row();
                            });
                    });

                    ui.add_space(8.0);

                    // Group 2: 显示与窗口
                    theme::section_card(ui, Some("显示与窗口"), |ui| {
                        egui::Grid::new("edit_display_grid")
                            .num_columns(4)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("宽度 (px)").color(theme::TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.width)
                                        .desired_width(110.0)
                                        .margin(egui::Margin::symmetric(8, 5)),
                                );
                                ui.label(
                                    egui::RichText::new("高度 (px)").color(theme::TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.height)
                                        .desired_width(110.0)
                                        .margin(egui::Margin::symmetric(8, 5)),
                                );
                                ui.end_row();

                                ui.label(
                                    egui::RichText::new("密度 (dpi)").color(theme::TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.density)
                                        .desired_width(110.0)
                                        .margin(egui::Margin::symmetric(8, 5)),
                                );
                                ui.label(
                                    egui::RichText::new("初始方向").color(theme::TEXT_SECONDARY),
                                );
                                combo_choice(
                                    ui,
                                    "edit_orientation",
                                    &mut state.initial_orientation,
                                    &[("portrait", "竖屏 (portrait)"), ("landscape", "横屏 (landscape)")],
                                );
                                ui.end_row();
                            });

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("独立窗口缩放").color(theme::TEXT_SECONDARY),
                            );
                            ui.add(
                                egui::Slider::new(&mut state.window_scale, 0.15..=1.0).step_by(0.05),
                            );
                            ui.add_space(12.0);
                            ui.checkbox(&mut state.show_device_frame, "显示设备外框");
                        });
                    });

                    ui.add_space(8.0);

                    // Group 3: 性能与存储
                    theme::section_card(ui, Some("性能与存储"), |ui| {
                        egui::Grid::new("edit_perf_grid")
                            .num_columns(4)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("CPU 核心").color(theme::TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.cpu_cores)
                                        .desired_width(110.0)
                                        .margin(egui::Margin::symmetric(8, 5)),
                                );
                                ui.label(
                                    egui::RichText::new("RAM (MB)").color(theme::TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.ram_mb)
                                        .desired_width(110.0)
                                        .margin(egui::Margin::symmetric(8, 5)),
                                );
                                ui.end_row();

                                ui.label(
                                    egui::RichText::new("VM 堆 (MB)").color(theme::TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.vm_heap_mb)
                                        .desired_width(110.0)
                                        .margin(egui::Margin::symmetric(8, 5)),
                                );
                                ui.label(
                                    egui::RichText::new("GPU 模式").color(theme::TEXT_SECONDARY),
                                );
                                combo_choice(
                                    ui,
                                    "edit_gpu",
                                    &mut state.gpu_mode,
                                    &[
                                        ("auto", "auto"),
                                        ("host", "host"),
                                        ("swiftshader", "swiftshader"),
                                        ("software", "software"),
                                    ],
                                );
                                ui.end_row();

                                ui.label(
                                    egui::RichText::new("数据分区").color(theme::TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.data_partition)
                                        .hint_text("6G")
                                        .desired_width(110.0)
                                        .margin(egui::Margin::symmetric(8, 5)),
                                );
                                ui.label(
                                    egui::RichText::new("SD 卡大小").color(theme::TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.sdcard_size)
                                        .hint_text("512M")
                                        .desired_width(110.0)
                                        .margin(egui::Margin::symmetric(8, 5)),
                                );
                                ui.end_row();
                            });

                        ui.add_space(4.0);
                        ui.checkbox(&mut state.fast_boot, "启用快速启动快照 (Fast Boot)");
                    });

                    ui.add_space(8.0);

                    // Group 4: 外设与网络
                    theme::section_card(ui, Some("外设与网络"), |ui| {
                        egui::Grid::new("edit_io_grid")
                            .num_columns(4)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("前置摄像头").color(theme::TEXT_SECONDARY),
                                );
                                combo_choice(
                                    ui,
                                    "edit_cam_front",
                                    &mut state.camera_front,
                                    &[
                                        ("emulated", "emulated"),
                                        ("webcam0", "webcam0"),
                                        ("none", "none"),
                                    ],
                                );
                                ui.label(
                                    egui::RichText::new("后置摄像头").color(theme::TEXT_SECONDARY),
                                );
                                combo_choice(
                                    ui,
                                    "edit_cam_back",
                                    &mut state.camera_back,
                                    &[
                                        ("virtualscene", "virtualscene"),
                                        ("emulated", "emulated"),
                                        ("webcam0", "webcam0"),
                                        ("none", "none"),
                                    ],
                                );
                                ui.end_row();

                                ui.label(
                                    egui::RichText::new("网络速率").color(theme::TEXT_SECONDARY),
                                );
                                combo_choice(
                                    ui,
                                    "edit_net_speed",
                                    &mut state.network_speed,
                                    &[
                                        ("full", "full"),
                                        ("lte", "lte"),
                                        ("umts", "umts"),
                                        ("edge", "edge"),
                                        ("gprs", "gprs"),
                                    ],
                                );
                                ui.label(
                                    egui::RichText::new("网络延迟").color(theme::TEXT_SECONDARY),
                                );
                                combo_choice(
                                    ui,
                                    "edit_net_latency",
                                    &mut state.network_latency,
                                    &[
                                        ("none", "none"),
                                        ("lte", "lte"),
                                        ("umts", "umts"),
                                        ("edge", "edge"),
                                        ("gprs", "gprs"),
                                    ],
                                );
                                ui.end_row();
                            });

                        ui.add_space(4.0);
                        ui.checkbox(&mut state.keyboard, "启用电脑实体键盘输入");
                    });
                });

            if let Some(err) = &state.error {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(err)
                        .size(12.0)
                        .color(theme::ACCENT_RED_LIGHT),
                );
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::primary_button("保存更改")).clicked() {
                        match parse_edit_config(&state) {
                            Ok(cfg) => {
                                if let Some(avd) = app
                                    .avds
                                    .iter()
                                    .find(|a| a.name == state.original_name)
                                    .cloned()
                                {
                                    save_result = Some(
                                        avd::update_avd_config(&app.sdk, &avd, &cfg)
                                            .map_err(|e| format!("{e}")),
                                    );
                                } else {
                                    save_result = Some(Err("未找到原始虚拟机配置".to_string()));
                                }
                            }
                            Err(msg) => {
                                state.error = Some(msg);
                            }
                        }
                    }
                    if ui.add(theme::ghost_button("取消")).clicked() {
                        close_without_save = true;
                    }
                });
            });
        });

    if let Some(res) = save_result {
        match res {
            Ok(final_name) => {
                let renamed = final_name != state.original_name;
                if renamed {
                    app.push_log(format!(
                        "已重命名并更新配置: {} -> {final_name}",
                        state.original_name
                    ));
                    app.selected_avd = Some(final_name);
                } else {
                    app.push_log(format!("已保存 {final_name} 的配置（重启虚拟机后生效）"));
                }
                app.display_form = None;
                app.refresh_avds();
            }
            Err(err) => {
                state.error = Some(err);
                app.edit_modal = Some(state);
            }
        }
    } else if open && !close_without_save {
        app.edit_modal = Some(state);
    }
}

fn show_clone_modal(app: &mut AvdManagerApp, ctx: &egui::Context) {
    let Some(mut state) = app.clone_modal.take() else {
        return;
    };
    let mut open = true;
    let mut close_without_clone = false;
    let mut start_clone = false;

    egui::Window::new("复制虚拟机 (Clone AVD)")
        .id(egui::Id::new("clone_avd_modal"))
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(400.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("源虚拟机:").color(theme::TEXT_SECONDARY));
                theme::status_pill(
                    ui,
                    &state.source_name,
                    theme::ACCENT_BLUE_LIGHT,
                    theme::ACCENT_BLUE_SOFT,
                    None,
                );
            });
            ui.add_space(10.0);

            ui.label(egui::RichText::new("新虚拟机名称:").color(theme::TEXT_SECONDARY));
            ui.add(
                egui::TextEdit::singleline(&mut state.new_name)
                    .desired_width(ui.available_width())
                    .margin(egui::Margin::symmetric(8, 6)),
            );
            ui.add_space(6.0);
            ui.checkbox(
                &mut state.include_snapshots,
                "同时复制快照目录（snapshots/，可能占用数 GB 空间）",
            );
            ui.label(
                egui::RichText::new(
                    "说明：复制会自动跳过锁文件与旧实例 UUID，确保新虚拟机可与原机同时运行。",
                )
                .size(11.5)
                .color(theme::TEXT_MUTED),
            );

            if let Some(err) = &state.error {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(err)
                        .size(12.0)
                        .color(theme::ACCENT_RED_LIGHT),
                );
            }

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::primary_button("开始复制")).clicked() {
                        match avd::validate_avd_name(&state.new_name) {
                            Ok(valid) => {
                                state.new_name = valid;
                                start_clone = true;
                            }
                            Err(e) => {
                                state.error = Some(format!("{e}"));
                            }
                        }
                    }
                    if ui.add(theme::ghost_button("取消")).clicked() {
                        close_without_clone = true;
                    }
                });
            });
        });

    if start_clone {
        let Some(source) = app
            .avds
            .iter()
            .find(|a| a.name == state.source_name)
            .cloned()
        else {
            state.error = Some("未找到源虚拟机".to_string());
            app.clone_modal = Some(state);
            return;
        };
        let sdk = app.sdk.clone();
        let new_name = state.new_name.clone();
        let include_snaps = state.include_snapshots;
        let tx = app.event_tx.clone();
        let ctx = app.egui_ctx.clone();
        app.busy_task = Some(format!("正在复制 {} -> {new_name}...", source.name));
        app.push_log(format!("开始复制虚拟机: {} -> {new_name}", source.name));
        app.runtime.spawn(async move {
            let res = tokio::task::spawn_blocking(move || {
                avd::clone_avd(&sdk, &source, &new_name, include_snaps)
            })
            .await
            .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
            match res {
                Ok(created) => {
                    let _ = tx.send(AppEvent::Log(format!("复制成功: {created}")));
                    let _ = tx.send(AppEvent::RefreshAvds);
                    let _ = tx.send(AppEvent::SelectAvd(created));
                    let _ = tx.send(AppEvent::TaskFinished {
                        label: "复制完成".into(),
                        ok: true,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::Log(format!("复制失败: {e}")));
                    let _ = tx.send(AppEvent::TaskFinished {
                        label: "复制失败".into(),
                        ok: false,
                    });
                }
            }
            ctx.request_repaint();
        });
    } else if open && !close_without_clone {
        app.clone_modal = Some(state);
    }
}

fn combo_choice(ui: &mut egui::Ui, id_salt: &str, value: &mut String, options: &[(&str, &str)]) {
    let selected_label = options
        .iter()
        .find(|(v, _)| *v == value.as_str())
        .map(|(_, l)| *l)
        .unwrap_or(value.as_str());
    egui::ComboBox::from_id_salt(id_salt)
        .width(126.0)
        .selected_text(selected_label)
        .show_ui(ui, |ui| {
            for (opt_val, opt_label) in options {
                ui.selectable_value(value, (*opt_val).to_string(), *opt_label);
            }
        });
}

fn parse_edit_config(state: &EditAvdModalState) -> Result<AvdEditConfig, String> {
    let width = state
        .width
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|&v| v >= 200)
        .ok_or_else(|| "屏幕宽度必须是 ≥ 200 的整数".to_string())?;
    let height = state
        .height
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|&v| v >= 200)
        .ok_or_else(|| "屏幕高度必须是 ≥ 200 的整数".to_string())?;
    let density = state
        .density
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|&v| (80..=1000).contains(&v))
        .ok_or_else(|| "像素密度 (dpi) 必须在 80 ~ 1000 之间".to_string())?;
    let cpu_cores = state
        .cpu_cores
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|&v| (1..=32).contains(&v))
        .ok_or_else(|| "CPU 核心数必须在 1 ~ 32 之间".to_string())?;
    let ram_mb = state
        .ram_mb
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|&v| v >= 512)
        .ok_or_else(|| "内存 RAM (MB) 必须 ≥ 512".to_string())?;
    let vm_heap_mb = state
        .vm_heap_mb
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|&v| v >= 32)
        .ok_or_else(|| "VM 堆大小 (MB) 必须 ≥ 32".to_string())?;

    if state.data_partition.trim().is_empty() {
        return Err("数据分区大小不能为空（例如 6G）".to_string());
    }
    if state.sdcard_size.trim().is_empty() {
        return Err("SD 卡大小不能为空（例如 512M）".to_string());
    }

    Ok(AvdEditConfig {
        new_name: state.new_name.clone(),
        display_name: state.display_name.clone(),
        width,
        height,
        density,
        initial_orientation: state.initial_orientation.clone(),
        show_device_frame: state.show_device_frame,
        window_scale: state.window_scale,
        cpu_cores,
        ram_mb,
        vm_heap_mb,
        data_partition: state.data_partition.clone(),
        sdcard_size: state.sdcard_size.clone(),
        gpu_mode: state.gpu_mode.clone(),
        fast_boot: state.fast_boot,
        keyboard: state.keyboard,
        camera_front: state.camera_front.clone(),
        camera_back: state.camera_back.clone(),
        network_speed: state.network_speed.clone(),
        network_latency: state.network_latency.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_confirm_modal_stays_compact() {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1280.0, 760.0),
            )),
            ..Default::default()
        };
        let mut window_rect = egui::Rect::NOTHING;

        for _ in 0..2 {
            let _ = ctx.run(input.clone(), |ctx| {
                let mut open = true;
                let resp = egui::Window::new("确认删除 AVD")
                    .collapsible(false)
                    .resizable(false)
                    .auto_sized()
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .open(&mut open)
                    .show(ctx, |ui| {
                        ui.set_width(380.0);
                        ui.label("确定要永久删除虚拟机 “medium_phone_copy_copy” 及其所有快照数据吗？此操作无法撤销。");
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let _ = ui.add(theme::danger_solid_button("确认删除"));
                                    let _ = ui.add(theme::ghost_button("取消"));
                                },
                            );
                        });
                    });
                if let Some(inner) = resp {
                    window_rect = inner.response.rect;
                }
            });
        }

        assert!(
            window_rect.height() < 220.0,
            "confirm modal should stay compact, got height={} ({window_rect:?})",
            window_rect.height()
        );
    }
}
