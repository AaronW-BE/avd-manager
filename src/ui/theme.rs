use eframe::egui;

// ---------------------------------------------------------------------------
// Surface palette (Linear / Zed-inspired dark studio)
// ---------------------------------------------------------------------------
pub const BG_STAGE: egui::Color32 = egui::Color32::from_rgb(11, 13, 17);
pub const BG_PANEL: egui::Color32 = egui::Color32::from_rgb(18, 21, 28);
pub const BG_CARD: egui::Color32 = egui::Color32::from_rgb(25, 29, 38);
pub const BG_CARD_HOVER: egui::Color32 = egui::Color32::from_rgb(31, 36, 48);
pub const BG_CARD_SELECTED: egui::Color32 = egui::Color32::from_rgb(27, 38, 56);
pub const BG_INPUT: egui::Color32 = egui::Color32::from_rgb(14, 17, 23);
pub const BG_DOCK: egui::Color32 = egui::Color32::from_rgb(22, 26, 35);
pub const BG_TAB_ACTIVE: egui::Color32 = egui::Color32::from_rgb(38, 47, 66);
pub const BG_BEZEL: egui::Color32 = egui::Color32::from_rgb(26, 30, 40);

// ---------------------------------------------------------------------------
// Borders & dividers
// ---------------------------------------------------------------------------
pub const BORDER_SUBTLE: egui::Color32 = egui::Color32::from_rgb(35, 40, 52);
pub const BORDER_CARD: egui::Color32 = egui::Color32::from_rgb(42, 49, 64);
pub const BORDER_ACCENT: egui::Color32 = egui::Color32::from_rgb(59, 130, 246);

// ---------------------------------------------------------------------------
// Typography colors
// ---------------------------------------------------------------------------
pub const TEXT_PRIMARY: egui::Color32 = egui::Color32::from_rgb(232, 238, 247);
pub const TEXT_SECONDARY: egui::Color32 = egui::Color32::from_rgb(148, 163, 184);
pub const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(100, 116, 139);

// ---------------------------------------------------------------------------
// Calibrated accents
// ---------------------------------------------------------------------------
pub const ACCENT_BLUE: egui::Color32 = egui::Color32::from_rgb(59, 130, 246);
pub const ACCENT_BLUE_LIGHT: egui::Color32 = egui::Color32::from_rgb(147, 197, 253);
pub const ACCENT_BLUE_SOFT: egui::Color32 = egui::Color32::from_rgba_premultiplied(21, 47, 89, 255);

pub const ACCENT_GREEN: egui::Color32 = egui::Color32::from_rgb(34, 197, 94);
pub const ACCENT_GREEN_LIGHT: egui::Color32 = egui::Color32::from_rgb(74, 222, 128);
pub const ACCENT_GREEN_SOFT: egui::Color32 = egui::Color32::from_rgb(17, 45, 32);

pub const ACCENT_AMBER_LIGHT: egui::Color32 = egui::Color32::from_rgb(251, 191, 36);
pub const ACCENT_AMBER_SOFT: egui::Color32 = egui::Color32::from_rgb(48, 36, 16);

pub const ACCENT_RED: egui::Color32 = egui::Color32::from_rgb(239, 68, 68);
pub const ACCENT_RED_LIGHT: egui::Color32 = egui::Color32::from_rgb(248, 113, 113);
pub const ACCENT_RED_SOFT: egui::Color32 = egui::Color32::from_rgb(49, 24, 28);

pub const HEADER_HEIGHT: f32 = 48.0;

pub fn apply_theme(ctx: &egui::Context) {
    // Load system CJK font for crisp Chinese rendering on HiDPI displays.
    let mut fonts = egui::FontDefinitions::default();
    let font_candidates: &[&str] = &[
        // Windows
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyhl.ttc",
        r"C:\Windows\Fonts\simhei.ttf",
        // macOS
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/STHeiti Medium.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        // Linux
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    ];
    for path in font_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk".to_owned(), egui::FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();

    // Typography hierarchy
    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::new(16.5, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::new(13.0, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::new(12.5, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::new(11.5, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::new(11.5, egui::FontFamily::Monospace),
    );

    // Spacing
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 6.0,
        handle_min_length: 24.0,
        bar_inner_margin: 2.0,
        bar_outer_margin: 2.0,
        floating: true,
        ..Default::default()
    };

    // Visuals
    let mut visuals = egui::Visuals::dark();
    visuals.dark_mode = true;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_CARD;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, BORDER_CARD);
    visuals.window_corner_radius = egui::CornerRadius::same(12);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 140),
    };
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 110),
    };
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = egui::Color32::from_rgb(22, 26, 34);
    visuals.code_bg_color = BG_INPUT;
    visuals.hyperlink_color = ACCENT_BLUE_LIGHT;
    visuals.warn_fg_color = ACCENT_AMBER_LIGHT;
    visuals.error_fg_color = ACCENT_RED_LIGHT;

    // Noninteractive (dividers, frames, labels)
    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(7);

    // Inactive buttons / inputs
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(31, 37, 48);
    visuals.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(31, 37, 48);
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_CARD);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(7);

    // Hovered
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(41, 49, 64);
    visuals.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(41, 49, 64);
    visuals.widgets.hovered.bg_stroke =
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(66, 78, 102));
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(7);

    // Active / pressed
    visuals.widgets.active.bg_fill = ACCENT_BLUE;
    visuals.widgets.active.weak_bg_fill = ACCENT_BLUE;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, ACCENT_BLUE_LIGHT);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(7);

    // Open (combo / collapsing)
    visuals.widgets.open.bg_fill = egui::Color32::from_rgb(36, 43, 56);
    visuals.widgets.open.weak_bg_fill = egui::Color32::from_rgb(36, 43, 56);
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_ACCENT);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = egui::CornerRadius::same(7);

    visuals.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(59, 130, 246, 70);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, ACCENT_BLUE_LIGHT);

    style.visuals = visuals;
    ctx.set_style(style);
}

/// Renders a fixed-height column header bar with a subtle bottom hairline divider
/// so the left, center, and right headers align horizontally.
pub fn panel_header(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let rect = ui.available_rect_before_wrap();
    let header_rect = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), HEADER_HEIGHT));
    ui.painter().rect_filled(header_rect, 0.0, BG_PANEL);
    ui.painter().line_segment(
        [
            egui::pos2(header_rect.left(), header_rect.bottom()),
            egui::pos2(header_rect.right(), header_rect.bottom()),
        ],
        egui::Stroke::new(1.0_f32, BORDER_SUBTLE),
    );

    let inner = header_rect.shrink2(egui::vec2(12.0, 0.0));
    ui.allocate_new_ui(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.set_min_height(HEADER_HEIGHT);
            add_contents(ui);
        },
    );
    ui.advance_cursor_after_rect(header_rect);
}

/// Renders a rounded section card with an optional muted header title.
pub fn section_card<R>(
    ui: &mut egui::Ui,
    title: Option<&str>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(t) = title {
                ui.label(
                    egui::RichText::new(t)
                        .size(12.0)
                        .strong()
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(4.0);
            }
            add_contents(ui)
        })
}

/// Renders a compact rounded pill badge with an optional leading dot.
pub fn status_pill(
    ui: &mut egui::Ui,
    text: &str,
    fg: egui::Color32,
    bg: egui::Color32,
    dot_color: Option<egui::Color32>,
) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(egui::CornerRadius::same(255))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if let Some(dc) = dot_color {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.2, dc);
                }
                ui.label(egui::RichText::new(text).size(11.5).color(fg));
            });
        });
}

/// Subtle horizontal hairline divider inside cards/panels.
pub fn hairline(ui: &mut egui::Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.center().y),
        ],
        egui::Stroke::new(1.0_f32, BORDER_SUBTLE),
    );
}

/// Vertical hairline divider inside toolbars/docks.
pub fn v_hairline(ui: &mut egui::Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(1.0, height), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.center().x, rect.top()),
            egui::pos2(rect.center().x, rect.bottom()),
        ],
        egui::Stroke::new(1.0_f32, BORDER_CARD),
    );
}

pub fn primary_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label.to_owned())
            .color(egui::Color32::WHITE)
            .size(12.5),
    )
    .fill(ACCENT_BLUE)
    .stroke(egui::Stroke::new(
        1.0_f32,
        egui::Color32::from_rgb(76, 145, 250),
    ))
    .corner_radius(egui::CornerRadius::same(7))
    .min_size(egui::vec2(0.0, 30.0))
    .wrap_mode(egui::TextWrapMode::Extend)
}

pub fn success_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label.to_owned())
            .color(egui::Color32::WHITE)
            .size(12.5),
    )
    .fill(egui::Color32::from_rgb(22, 163, 74))
    .stroke(egui::Stroke::new(
        1.0_f32,
        egui::Color32::from_rgb(34, 197, 94),
    ))
    .corner_radius(egui::CornerRadius::same(7))
    .min_size(egui::vec2(0.0, 30.0))
    .wrap_mode(egui::TextWrapMode::Extend)
}

pub fn danger_soft_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label.to_owned())
            .color(ACCENT_RED_LIGHT)
            .size(12.5),
    )
    .fill(ACCENT_RED_SOFT)
    .stroke(egui::Stroke::new(
        1.0_f32,
        egui::Color32::from_rgb(92, 36, 42),
    ))
    .corner_radius(egui::CornerRadius::same(7))
    .min_size(egui::vec2(0.0, 30.0))
    .wrap_mode(egui::TextWrapMode::Extend)
}

pub fn danger_solid_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label.to_owned())
            .color(egui::Color32::WHITE)
            .size(12.5),
    )
    .fill(egui::Color32::from_rgb(185, 28, 28))
    .stroke(egui::Stroke::new(1.0_f32, ACCENT_RED))
    .corner_radius(egui::CornerRadius::same(7))
    .min_size(egui::vec2(0.0, 30.0))
    .wrap_mode(egui::TextWrapMode::Extend)
}

pub fn secondary_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label.to_owned())
            .color(TEXT_PRIMARY)
            .size(12.0),
    )
    .fill(egui::Color32::from_rgb(35, 42, 56))
    .stroke(egui::Stroke::new(
        1.0_f32,
        egui::Color32::from_rgb(56, 66, 86),
    ))
    .corner_radius(egui::CornerRadius::same(7))
    .min_size(egui::vec2(0.0, 28.0))
    .wrap_mode(egui::TextWrapMode::Extend)
}

pub fn ghost_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label.to_owned())
            .color(TEXT_SECONDARY)
            .size(12.0),
    )
    .fill(egui::Color32::TRANSPARENT)
    .stroke(egui::Stroke::new(1.0_f32, BORDER_CARD))
    .corner_radius(egui::CornerRadius::same(7))
    .min_size(egui::vec2(0.0, 28.0))
    .wrap_mode(egui::TextWrapMode::Extend)
}

pub fn dock_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label.to_owned())
            .color(TEXT_PRIMARY)
            .size(12.0),
    )
    .fill(egui::Color32::TRANSPARENT)
    .stroke(egui::Stroke::NONE)
    .corner_radius(egui::CornerRadius::same(6))
    .min_size(egui::vec2(0.0, 28.0))
    .wrap_mode(egui::TextWrapMode::Extend)
}
