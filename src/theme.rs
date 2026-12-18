//! Все визуальные настройки приложения: цвета, шрифты, скругления, отступы, размеры.
//!
//! Чтобы поменять дизайн — правьте константы и функции в этом файле.
//! Логика и работа с API здесь не затрагиваются.

use std::sync::Arc;

use egui::{
    Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    RichText, Shadow, Stroke, TextStyle, Theme, Vec2,
};

use crate::models::Platform;

// ---------------------------------------------------------------------------
// Цвета
// ---------------------------------------------------------------------------

pub mod colors {
    use egui::Color32;

    pub const BG: Color32 = Color32::from_rgb(14, 17, 23);
    pub const SIDEBAR: Color32 = Color32::from_rgb(19, 23, 33);
    pub const TOP_BAR: Color32 = Color32::from_rgb(17, 20, 29);
    pub const CARD: Color32 = Color32::from_rgb(24, 29, 41);
    pub const CARD_BORDER: Color32 = Color32::from_rgb(38, 45, 61);
    pub const INPUT_BG: Color32 = Color32::from_rgb(13, 16, 23);
    pub const WIDGET: Color32 = Color32::from_rgb(33, 39, 54);
    pub const WIDGET_HOVER: Color32 = Color32::from_rgb(43, 50, 69);

    pub const ACCENT: Color32 = Color32::from_rgb(124, 92, 255);
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(143, 116, 255);
    pub const ACCENT_PRESSED: Color32 = Color32::from_rgb(104, 75, 235);

    pub const TEXT: Color32 = Color32::from_rgb(230, 233, 242);
    pub const TEXT_DIM: Color32 = Color32::from_rgb(154, 163, 181);
    pub const TEXT_FAINT: Color32 = Color32::from_rgb(107, 115, 133);

    pub const SUCCESS: Color32 = Color32::from_rgb(61, 214, 140);
    pub const ERROR: Color32 = Color32::from_rgb(255, 92, 108);
    pub const ERROR_BG: Color32 = Color32::from_rgb(52, 24, 32);
    pub const WARNING: Color32 = Color32::from_rgb(255, 181, 71);

    pub const YOUTUBE: Color32 = Color32::from_rgb(255, 59, 59);
    pub const TWITCH: Color32 = Color32::from_rgb(145, 70, 255);
    pub const TIKTOK: Color32 = Color32::from_rgb(37, 244, 238);
    pub const INSTAGRAM: Color32 = Color32::from_rgb(225, 48, 108);
}

/// Фирменный цвет платформы (для чипов и вкладок).
pub fn platform_color(p: Platform) -> Color32 {
    match p {
        Platform::YouTube => colors::YOUTUBE,
        Platform::Twitch => colors::TWITCH,
        Platform::TikTok => colors::TIKTOK,
        Platform::InstagramReels => colors::INSTAGRAM,
    }
}

// ---------------------------------------------------------------------------
// Размеры и отступы
// ---------------------------------------------------------------------------

pub mod sizes {
    pub const WINDOW: [f32; 2] = [1220.0, 800.0];
    pub const WINDOW_MIN: [f32; 2] = [940.0, 620.0];

    pub const SIDE_PANEL_WIDTH: f32 = 370.0;
    pub const SETTINGS_WIDTH: f32 = 580.0;
    pub const SETTINGS_MAX_HEIGHT: f32 = 600.0;

    pub const RADIUS: u8 = 8;
    pub const CARD_RADIUS: u8 = 12;
    pub const CHIP_RADIUS: u8 = 16;

    pub const PANEL_PADDING: i8 = 18;
    pub const CARD_PADDING: i8 = 16;
    pub const SECTION_GAP: f32 = 14.0;
    pub const ITEM_SPACING: [f32; 2] = [8.0, 8.0];

    pub const BUTTON_HEIGHT: f32 = 32.0;
    pub const PRIMARY_BUTTON_HEIGHT: f32 = 46.0;
    pub const COPY_BUTTON_WIDTH: f32 = 128.0;

    pub const DETAILS_ROWS: usize = 4;
    pub const VIDEO_IDEA_ROWS: usize = 2;
    pub const MODE_TAB_HEIGHT: f32 = 40.0;
    pub const PREVIEW_MAX_HEIGHT: f32 = 460.0;
    pub const IMAGE_MODEL_COMBO_WIDTH: f32 = 300.0;
    pub const COPIED_FEEDBACK_SECS: f32 = 1.6;
    pub const NOTICE_SECS: f32 = 3.0;
}

// ---------------------------------------------------------------------------
// Шрифты
// ---------------------------------------------------------------------------

pub mod fonts {
    pub const HEADING: f32 = 21.0;
    pub const BODY: f32 = 15.0;
    pub const BUTTON: f32 = 14.5;
    pub const SMALL: f32 = 12.5;
    pub const MONO: f32 = 13.5;
    pub const SECTION: f32 = 15.5;
    pub const APP_TITLE: f32 = 18.0;
}

/// Семейство «полужирный» — для заголовков карточек и кнопок.
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Подключает системный Segoe UI на Windows (с кириллицей) и оставляет
/// встроенные шрифты egui как запасные (эмодзи, символы).
fn install_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let mut regular: Option<&'static str> = None;
    let mut bold: Option<&'static str> = None;

    if let Some(windir) = std::env::var_os("WINDIR") {
        let dir = std::path::Path::new(&windir).join("Fonts");
        for (name, file, slot) in [
            ("segoe_ui", "segoeui.ttf", &mut regular),
            ("segoe_ui_semibold", "seguisb.ttf", &mut bold),
        ] {
            if let Ok(bytes) = std::fs::read(dir.join(file)) {
                defs.font_data
                    .insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
                *slot = Some(name);
            }
        }
    }

    // Hack (моноширинный из комплекта egui) даёт символы вроде ● и → как запасной вариант.
    if let Some(prop) = defs.families.get_mut(&FontFamily::Proportional)
        && defs.font_data.contains_key("Hack")
        && !prop.iter().any(|f| f == "Hack")
    {
        prop.push("Hack".to_string());
    }

    let fallback = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    if let Some(r) = regular {
        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, r.to_string());
    }

    let mut semibold_family: Vec<String> = Vec::new();
    if let Some(b) = bold.or(regular) {
        semibold_family.push(b.to_string());
    }
    semibold_family.extend(fallback);
    defs.families.insert(semibold(), semibold_family);

    ctx.set_fonts(defs);
}

// ---------------------------------------------------------------------------
// Стиль egui
// ---------------------------------------------------------------------------

/// Применяет тему ко всему приложению. Вызывается один раз при старте.
pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, |style| {
        use egui::FontFamily::{Monospace, Proportional};

        style.text_styles = [
            (TextStyle::Heading, FontId::new(fonts::HEADING, semibold())),
            (TextStyle::Body, FontId::new(fonts::BODY, Proportional)),
            (TextStyle::Button, FontId::new(fonts::BUTTON, Proportional)),
            (TextStyle::Small, FontId::new(fonts::SMALL, Proportional)),
            (TextStyle::Monospace, FontId::new(fonts::MONO, Monospace)),
        ]
        .into();

        let s = &mut style.spacing;
        s.item_spacing = Vec2::from(sizes::ITEM_SPACING);
        s.button_padding = Vec2::new(12.0, 6.0);
        s.interact_size.y = sizes::BUTTON_HEIGHT;
        s.window_margin = Margin::same(sizes::PANEL_PADDING);
        s.menu_margin = Margin::same(6);
        s.combo_height = 320.0;

        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = Some(colors::TEXT);
        v.panel_fill = colors::BG;
        v.window_fill = colors::CARD;
        v.window_stroke = Stroke::new(1.0, colors::CARD_BORDER);
        v.window_corner_radius = CornerRadius::same(sizes::CARD_RADIUS);
        v.window_shadow = Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(140),
        };
        v.popup_shadow = Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(120),
        };
        v.menu_corner_radius = CornerRadius::same(sizes::RADIUS);
        v.extreme_bg_color = colors::INPUT_BG;
        v.text_edit_bg_color = Some(colors::INPUT_BG);
        v.faint_bg_color = colors::CARD;
        v.hyperlink_color = colors::ACCENT_HOVER;
        v.selection.bg_fill = colors::ACCENT.gamma_multiply(0.55);
        v.selection.stroke = Stroke::new(1.0, colors::ACCENT_HOVER);
        v.warn_fg_color = colors::WARNING;
        v.error_fg_color = colors::ERROR;

        let radius = CornerRadius::same(sizes::RADIUS);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = colors::CARD;
        w.noninteractive.weak_bg_fill = colors::CARD;
        w.noninteractive.bg_stroke = Stroke::new(1.0, colors::CARD_BORDER);
        w.noninteractive.fg_stroke = Stroke::new(1.0, colors::TEXT);
        w.noninteractive.corner_radius = radius;

        w.inactive.bg_fill = colors::WIDGET;
        w.inactive.weak_bg_fill = colors::WIDGET;
        w.inactive.bg_stroke = Stroke::new(1.0, colors::CARD_BORDER);
        w.inactive.fg_stroke = Stroke::new(1.0, colors::TEXT);
        w.inactive.corner_radius = radius;

        w.hovered.bg_fill = colors::WIDGET_HOVER;
        w.hovered.weak_bg_fill = colors::WIDGET_HOVER;
        w.hovered.bg_stroke = Stroke::new(1.0, colors::ACCENT.gamma_multiply(0.7));
        w.hovered.fg_stroke = Stroke::new(1.5, colors::TEXT);
        w.hovered.corner_radius = radius;
        w.hovered.expansion = 0.0;

        w.active.bg_fill = colors::ACCENT_PRESSED;
        w.active.weak_bg_fill = colors::ACCENT_PRESSED;
        w.active.bg_stroke = Stroke::new(1.0, colors::ACCENT);
        w.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
        w.active.corner_radius = radius;
        w.active.expansion = 0.0;

        w.open.bg_fill = colors::WIDGET_HOVER;
        w.open.weak_bg_fill = colors::WIDGET_HOVER;
        w.open.bg_stroke = Stroke::new(1.0, colors::ACCENT);
        w.open.corner_radius = radius;
    });
}

// ---------------------------------------------------------------------------
// Рамки панелей и карточек
// ---------------------------------------------------------------------------

pub fn top_bar_frame() -> Frame {
    Frame::new()
        .fill(colors::TOP_BAR)
        .inner_margin(Margin::symmetric(sizes::PANEL_PADDING, 10))
        .stroke(Stroke::new(1.0, colors::CARD_BORDER))
}

pub fn side_panel_frame() -> Frame {
    Frame::new()
        .fill(colors::SIDEBAR)
        .inner_margin(Margin::same(sizes::PANEL_PADDING))
        .stroke(Stroke::new(1.0, colors::CARD_BORDER))
}

pub fn central_frame() -> Frame {
    Frame::new()
        .fill(colors::BG)
        .inner_margin(Margin::same(sizes::PANEL_PADDING))
}

pub fn status_bar_frame() -> Frame {
    Frame::new()
        .fill(colors::TOP_BAR)
        .inner_margin(Margin::symmetric(sizes::PANEL_PADDING, 5))
        .stroke(Stroke::new(1.0, colors::CARD_BORDER))
}

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(colors::CARD)
        .stroke(Stroke::new(1.0, colors::CARD_BORDER))
        .corner_radius(CornerRadius::same(sizes::CARD_RADIUS))
        .inner_margin(Margin::same(sizes::CARD_PADDING))
}

pub fn error_frame() -> Frame {
    Frame::new()
        .fill(colors::ERROR_BG)
        .stroke(Stroke::new(1.0, colors::ERROR.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(sizes::CARD_RADIUS))
        .inner_margin(Margin::same(sizes::CARD_PADDING))
}

/// Подложка под картинку превью.
pub fn preview_frame() -> Frame {
    Frame::new()
        .fill(colors::INPUT_BG)
        .stroke(Stroke::new(1.0, colors::CARD_BORDER))
        .corner_radius(CornerRadius::same(sizes::RADIUS + 2))
        .inner_margin(Margin::same(8))
}

/// Рамка редактора списка «Мои игры».
pub fn editor_frame() -> Frame {
    Frame::new()
        .fill(colors::CARD)
        .stroke(Stroke::new(1.0, colors::CARD_BORDER))
        .corner_radius(CornerRadius::same(sizes::RADIUS + 2))
        .inner_margin(Margin::same(10))
}

pub fn modal_frame() -> Frame {
    Frame::new()
        .fill(colors::SIDEBAR)
        .stroke(Stroke::new(1.0, colors::CARD_BORDER))
        .corner_radius(CornerRadius::same(sizes::CARD_RADIUS))
        .inner_margin(Margin::same(22))
        .shadow(Shadow {
            offset: [0, 10],
            blur: 36,
            spread: 0,
            color: Color32::from_black_alpha(160),
        })
}

// ---------------------------------------------------------------------------
// Текст
// ---------------------------------------------------------------------------

pub fn app_title(text: &str) -> RichText {
    RichText::new(text)
        .family(semibold())
        .size(fonts::APP_TITLE)
        .color(colors::TEXT)
}

pub fn section_title(text: &str) -> RichText {
    RichText::new(text)
        .family(semibold())
        .size(fonts::SECTION)
        .color(colors::TEXT)
}

pub fn field_label(text: &str) -> RichText {
    RichText::new(text)
        .size(fonts::SMALL)
        .color(colors::TEXT_DIM)
}

pub fn dim(text: impl Into<String>) -> RichText {
    RichText::new(text).color(colors::TEXT_DIM)
}

pub fn faint(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .size(fonts::SMALL)
        .color(colors::TEXT_FAINT)
}

// ---------------------------------------------------------------------------
// Кнопки
// ---------------------------------------------------------------------------

/// Главная акцентная кнопка («Сгенерировать», «Сохранить»).
pub fn primary_button(text: &str) -> Button<'static> {
    Button::new(
        RichText::new(text.to_string())
            .family(semibold())
            .size(fonts::BUTTON + 1.0)
            .color(Color32::WHITE),
    )
    .fill(colors::ACCENT)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(sizes::RADIUS + 2))
}

/// Обычная кнопка (вторичные действия).
pub fn secondary_button(text: &str) -> Button<'static> {
    Button::new(RichText::new(text.to_string()).color(colors::TEXT))
        .corner_radius(CornerRadius::same(sizes::RADIUS))
}

/// Небольшая кнопка «Копировать». `copied` — показать подтверждение.
pub fn copy_button(copied: bool) -> Button<'static> {
    if copied {
        Button::new(
            RichText::new("✔ Скопировано!")
                .size(fonts::SMALL + 0.5)
                .color(colors::SUCCESS),
        )
        .fill(colors::SUCCESS.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0, colors::SUCCESS.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(sizes::RADIUS))
    } else {
        Button::new(
            RichText::new("Копировать")
                .size(fonts::SMALL + 0.5)
                .color(colors::TEXT),
        )
        .corner_radius(CornerRadius::same(sizes::RADIUS))
    }
}

/// Переключатель-«чип» (платформы, пресеты, вкладки).
pub fn chip(text: &str, selected: bool, accent: Color32) -> Button<'static> {
    let (fill, stroke, color) = if selected {
        (
            accent.gamma_multiply(0.22),
            Stroke::new(1.2, accent),
            colors::TEXT,
        )
    } else {
        (
            colors::WIDGET,
            Stroke::new(1.0, colors::CARD_BORDER),
            colors::TEXT_DIM,
        )
    };
    Button::new(RichText::new(text.to_string()).color(color))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(sizes::CHIP_RADIUS))
}

/// Большая вкладка режима («📡 Стрим» / «🎬 Видео») вверху левой панели.
pub fn mode_tab(text: &str, selected: bool) -> Button<'static> {
    let (fill, stroke, color) = if selected {
        (colors::ACCENT, Stroke::NONE, Color32::WHITE)
    } else {
        (
            colors::WIDGET,
            Stroke::new(1.0, colors::CARD_BORDER),
            colors::TEXT_DIM,
        )
    };
    Button::new(
        RichText::new(text.to_string())
            .family(semibold())
            .size(fonts::BUTTON + 1.0)
            .color(color),
    )
    .fill(fill)
    .stroke(stroke)
    .corner_radius(CornerRadius::same(sizes::RADIUS + 2))
}

/// Компактный переключатель (тип контента и другие длинные списки).
pub fn small_toggle(text: &str, selected: bool) -> Button<'static> {
    let (fill, stroke, color) = if selected {
        (
            colors::ACCENT.gamma_multiply(0.25),
            Stroke::new(1.2, colors::ACCENT),
            colors::TEXT,
        )
    } else {
        (
            colors::WIDGET,
            Stroke::new(1.0, colors::CARD_BORDER),
            colors::TEXT_DIM,
        )
    };
    Button::new(
        RichText::new(text.to_string())
            .size(fonts::SMALL + 0.5)
            .color(color),
    )
    .fill(fill)
    .stroke(stroke)
    .corner_radius(CornerRadius::same(sizes::CHIP_RADIUS))
}

/// Кнопка без рамки, похожая на ссылку («✏ Изменить»).
pub fn text_button(text: &str) -> Button<'static> {
    Button::new(
        RichText::new(text.to_string())
            .size(fonts::SMALL + 0.5)
            .color(colors::ACCENT_HOVER),
    )
    .frame(false)
}

/// Квадратная кнопка с иконкой (▲ ▼ 🗑 в редакторе списка).
pub fn icon_button(icon: &str, size: f32) -> Button<'static> {
    Button::new(
        RichText::new(icon.to_string())
            .size(fonts::SMALL + 1.0)
            .color(colors::TEXT_DIM),
    )
    .min_size(Vec2::new(size, size))
    .corner_radius(CornerRadius::same(sizes::RADIUS))
}

/// Маленький чип недавней игры.
pub fn small_chip(text: &str) -> Button<'static> {
    Button::new(
        RichText::new(text.to_string())
            .size(fonts::SMALL + 0.5)
            .color(colors::TEXT_DIM),
    )
    .fill(colors::WIDGET)
    .stroke(Stroke::new(1.0, colors::CARD_BORDER))
    .corner_radius(CornerRadius::same(sizes::CHIP_RADIUS))
}

// ---------------------------------------------------------------------------
// Иконка окна (рисуется программно — никаких файлов рядом с .exe)
// ---------------------------------------------------------------------------

pub fn window_icon() -> egui::IconData {
    const N: u32 = 64;
    let size = N as f32;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    let (c1, c2) = ([124.0, 92.0, 255.0], [255.0, 77.0, 141.0]);
    let radius = 14.0;

    for y in 0..N {
        for x in 0..N {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);

            // Скруглённый квадрат (SDF) со сглаживанием краёв.
            let qx = (px - size / 2.0).abs() - (size / 2.0 - radius);
            let qy = (py - size / 2.0).abs() - (size / 2.0 - radius);
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0);
            let alpha = (radius - outside).clamp(0.0, 1.0);

            // Диагональный градиент.
            let t = ((px + py) / (2.0 * size)).clamp(0.0, 1.0);
            let mut col = [
                c1[0] + (c2[0] - c1[0]) * t,
                c1[1] + (c2[1] - c1[1]) * t,
                c1[2] + (c2[2] - c1[2]) * t,
            ];

            // Белый треугольник «play».
            let (ax, ay, bx, by, cx, cy) = (24.0, 18.0, 24.0, 46.0, 47.0, 32.0);
            let edge =
                |x1: f32, y1: f32, x2: f32, y2: f32| (x2 - x1) * (py - y1) - (y2 - y1) * (px - x1);
            let (e1, e2, e3) = (
                edge(ax, ay, bx, by),
                edge(bx, by, cx, cy),
                edge(cx, cy, ax, ay),
            );
            let inside =
                (e1 <= 0.0 && e2 <= 0.0 && e3 <= 0.0) || (e1 >= 0.0 && e2 >= 0.0 && e3 >= 0.0);
            if inside {
                col = [255.0, 255.0, 255.0];
            }

            rgba.extend_from_slice(&[
                col[0] as u8,
                col[1] as u8,
                col[2] as u8,
                (alpha * 255.0) as u8,
            ]);
        }
    }
    egui::IconData {
        rgba,
        width: N,
        height: N,
    }
}
