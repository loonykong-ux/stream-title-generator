// В релизной сборке на Windows не показываем консольное окно.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Stream Title Generator — точка входа.
//!
//! Модули:
//! - `theme`  — цвета, шрифты, отступы (меняем дизайн здесь);
//! - `ui`     — вёрстка и компоненты (меняем расположение блоков здесь);
//! - `app`    — связка UI ↔ логика (действия, фоновые запросы, буфер обмена);
//! - `models` — структуры данных;
//! - `config` — сохранение настроек;
//! - `gemini` — клиент Gemini API.

mod app;
mod config;
mod gemini;
mod models;
mod theme;
mod ui;

const APP_NAME: &str = "Stream Title Generator";

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id("stream-title-generator")
            .with_inner_size(theme::sizes::WINDOW)
            .with_min_inner_size(theme::sizes::WINDOW_MIN)
            .with_icon(theme::window_icon()),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::StreamApp::new(cc)))
        }),
    )
}
