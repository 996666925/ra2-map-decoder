//! 统一的配色与全局样式

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};

// ---------- 配色 ----------
pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0F, 0x14);
pub const CARD: Color32 = Color32::from_rgb(0x15, 0x1C, 0x24);
pub const CARD_ACTIVE: Color32 = Color32::from_rgb(0x1C, 0x25, 0x30);
pub const INPUT_BG: Color32 = Color32::from_rgb(0x0F, 0x15, 0x1C);
pub const BORDER: Color32 = Color32::from_rgb(0x24, 0x30, 0x3B);
pub const ACCENT: Color32 = Color32::from_rgb(0xE8, 0xA0, 0x3C);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0x3A, 0x2C, 0x16);
pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xED, 0xF3);
pub const MUTED: Color32 = Color32::from_rgb(0x7C, 0x8C, 0x9C);
pub const SUCCESS: Color32 = Color32::from_rgb(0x4C, 0xC3, 0x8A);
pub const SUCCESS_SOFT: Color32 = Color32::from_rgb(0x14, 0x2E, 0x24);
pub const DANGER: Color32 = Color32::from_rgb(0xF2, 0x62, 0x5B);
pub const DANGER_SOFT: Color32 = Color32::from_rgb(0x33, 0x18, 0x19);
pub const WARN: Color32 = Color32::from_rgb(0xE8, 0xC0, 0x6A);
pub const WARN_SOFT: Color32 = Color32::from_rgb(0x2F, 0x28, 0x16);

/// 颜色线性插值，用于 hover / 拖拽动画
pub fn lerp(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(from.r(), to.r()),
        mix(from.g(), to.g()),
        mix(from.b(), to.b()),
        mix(from.a(), to.a()),
    )
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// 安装中文字体与全局深色主题
pub fn install(ctx: &egui::Context) {
    install_cjk_font(ctx);
    ctx.set_theme(egui::ThemePreference::Dark);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(13.0, 7.0);
        style.spacing.interact_size.y = 24.0;
        style.text_styles = [
            (TextStyle::Small, semibold(11.5)),
            (TextStyle::Body, semibold(13.5)),
            (TextStyle::Button, semibold(13.5)),
            (TextStyle::Heading, semibold(20.0)),
            (
                TextStyle::Monospace,
                FontId::new(12.5, FontFamily::Monospace),
            ),
        ]
        .into();

        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = Some(TEXT);
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.extreme_bg_color = INPUT_BG;
        v.faint_bg_color = CARD;
        v.code_bg_color = INPUT_BG;
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = Color32::from_rgb(0x33, 0x47, 0x5A);
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        v.window_shadow = egui::epaint::Shadow {
            offset: [0, 6],
            blur: 20,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
        v.popup_shadow = v.window_shadow;

        let widgets = &mut v.widgets;
        for w in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(8);
        }
        widgets.noninteractive.corner_radius = CornerRadius::same(8);
        widgets.noninteractive.bg_fill = CARD;
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        widgets.inactive.bg_fill = Color32::from_rgb(0x1D, 0x27, 0x31);
        widgets.inactive.weak_bg_fill = Color32::from_rgb(0x1D, 0x27, 0x31);
        widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.inactive.fg_stroke = Stroke::new(1.0, MUTED);
        widgets.hovered.bg_fill = Color32::from_rgb(0x27, 0x34, 0x41);
        widgets.hovered.weak_bg_fill = Color32::from_rgb(0x27, 0x34, 0x41);
        widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.7));
        widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        widgets.active.bg_fill = Color32::from_rgb(0x2F, 0x3E, 0x4C);
        widgets.active.weak_bg_fill = Color32::from_rgb(0x2F, 0x3E, 0x4C);
        widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
        widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    });
}

const CJK_FONT_CANDIDATES: &[&str] = &[
    "C:/Windows/Fonts/msyh.ttc",
    "C:/Windows/Fonts/msyh.ttf",
    "C:/Windows/Fonts/msyhl.ttc",
    "C:/Windows/Fonts/simhei.ttf",
    "C:/Windows/Fonts/simsun.ttc",
    "/System/Library/Fonts/PingFang.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
];

/// egui 自带字体不含中文，这里从系统里挑一个中文字体补上
fn install_cjk_font(ctx: &egui::Context) {
    let Some(bytes) = CJK_FONT_CANDIDATES
        .iter()
        .find_map(|path| std::fs::read(path).ok())
    else {
        return;
    };

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "cjk".to_owned(),
        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
    );

    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "cjk".to_owned());
    }

    ctx.set_fonts(fonts);
}
