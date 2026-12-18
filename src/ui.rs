//! Вся вёрстка интерфейса. Здесь только отрисовка и сбор действий пользователя:
//! никаких HTTP-запросов, файлов и буфера обмена — это делает `app.rs`.
//!
//! Структура экрана:
//! ┌──────────────── верхняя панель ────────────────┐
//! │ панель ввода │        область результатов      │
//! └──────────────── строка статуса ────────────────┘
//! + модальное окно настроек.

use std::time::{Duration, Instant};

use egui::{
    Align, ComboBox, Key, Layout, Modifiers, RichText, ScrollArea, Sides, TextEdit, Ui, Vec2,
};

use crate::config::{
    AppConfig, IMAGE_MODEL_PRESETS, LINK_FIELDS, MODEL_PRESETS, SocialLinks, image_model_note,
};
use crate::models::{
    AppState, ContentMode, ErrorView, OutputLanguage, Platform, PlatformContent, PreviewState,
    PreviewStatus, Status, UiAction, YOUTUBE_TAGS_LIMIT, youtube_tags_length,
};
use crate::theme::{self, colors, sizes};

const AI_STUDIO_URL: &str = "https://aistudio.google.com/apikey";

/// Точка входа отрисовки: вызывается каждый кадр, возвращает действия пользователя.
pub fn draw(ui: &mut Ui, state: &mut AppState) -> Vec<UiAction> {
    let mut actions = Vec::new();
    let ctx = ui.ctx().clone();

    // Ctrl+Enter — быстрый запуск генерации (перехватываем до текстовых полей).
    if state.settings_draft.is_none()
        && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter))
    {
        actions.push(UiAction::Generate);
    }

    egui::Panel::top("top_bar")
        .frame(theme::top_bar_frame())
        .show(ui, |ui| top_bar(ui, state, &mut actions));

    egui::Panel::bottom("status_bar")
        .frame(theme::status_bar_frame())
        .show(ui, |ui| status_bar(ui, state));

    egui::Panel::left("input_panel")
        .frame(theme::side_panel_frame())
        .resizable(false)
        .exact_size(sizes::SIDE_PANEL_WIDTH)
        .show(ui, |ui| input_panel(ui, state, &mut actions));

    egui::CentralPanel::default()
        .frame(theme::central_frame())
        .show(ui, |ui| results_area(ui, state, &mut actions));

    if state.settings_draft.is_some() {
        settings_modal(&ctx, state, &mut actions);
    }

    expire_feedback(&ctx, state);
    actions
}

// ---------------------------------------------------------------------------
// Верхняя панель
// ---------------------------------------------------------------------------

fn top_bar(ui: &mut Ui, state: &AppState, actions: &mut Vec<UiAction>) {
    Sides::new().height(36.0).show(
        ui,
        |ui| {
            ui.label(RichText::new("▶").size(20.0).color(colors::ACCENT));
            ui.label(theme::app_title("Stream Title Generator"));
            ui.add_space(6.0);
            ui.label(theme::faint("названия · описания · теги · превью"));
        },
        |ui| {
            if ui.add(theme::secondary_button("⚙ Настройки")).clicked() {
                actions.push(UiAction::OpenSettings);
            }
            ui.add_space(4.0);
            if state.config.api_key.trim().is_empty() {
                ui.label(RichText::new("API-ключ не задан").color(colors::WARNING));
                ui.label(RichText::new("●").color(colors::WARNING));
            } else {
                ui.label(theme::dim(state.config.model.clone()));
                ui.label(RichText::new("●").color(colors::SUCCESS));
            }
        },
    );
}

// ---------------------------------------------------------------------------
// Строка статуса
// ---------------------------------------------------------------------------

fn status_bar(ui: &mut Ui, state: &AppState) {
    Sides::new().height(22.0).show(
        ui,
        |ui| {
            if let Some(notice) = &state.notice {
                let color = if notice.is_error {
                    colors::ERROR
                } else {
                    colors::SUCCESS
                };
                ui.label(
                    RichText::new(&notice.text)
                        .size(theme::fonts::SMALL)
                        .color(color),
                );
                return;
            }
            let text = match &state.status {
                Status::Idle => "Готово к работе".to_string(),
                Status::Loading { started } => format!(
                    "Запрос к {} … {:.0} с",
                    state.config.model,
                    started.elapsed().as_secs_f32()
                ),
                Status::Done { seconds } => format!("✔ Сгенерировано за {seconds:.1} с"),
                Status::Error(e) => format!("Ошибка: {}", e.title),
            };
            ui.label(theme::faint(text));
        },
        |ui| {
            ui.label(theme::faint(concat!("v", env!("CARGO_PKG_VERSION"))));
        },
    );
}

// ---------------------------------------------------------------------------
// Панель ввода
// ---------------------------------------------------------------------------

fn input_panel(ui: &mut Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    mode_tabs(ui, state, actions);
    ui.add_space(sizes::SECTION_GAP);
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            match state.input.mode {
                ContentMode::Stream => platforms_section(ui, state),
                ContentMode::Video => video_idea_section(ui, state),
            }
            ui.add_space(sizes::SECTION_GAP);
            game_section(ui, state, actions);
            ui.add_space(sizes::SECTION_GAP);
            content_type_section(ui, state);
            ui.add_space(sizes::SECTION_GAP);
            details_section(ui, state);
            ui.add_space(sizes::SECTION_GAP);
            description_extras_section(ui, state, actions);
            ui.add_space(sizes::SECTION_GAP);
            language_section(ui, state, actions);
            ui.add_space(sizes::SECTION_GAP + 4.0);
            generate_button(ui, state, actions);
        });
}

/// Вкладки режима: «Стрим» (прямой эфир) / «Видео» (готовый ролик).
fn mode_tabs(ui: &mut Ui, state: &AppState, actions: &mut Vec<UiAction>) {
    ui.columns(2, |cols| {
        for (col, mode) in cols.iter_mut().zip(ContentMode::ALL) {
            let selected = state.input.mode == mode;
            let icon = match mode {
                ContentMode::Stream => "📡",
                ContentMode::Video => "🎬",
            };
            let label = format!("{icon} {}", mode.label());
            let button = theme::mode_tab(&label, selected)
                .min_size(Vec2::new(col.available_width(), sizes::MODE_TAB_HEIGHT));
            if col.add(button).clicked() && !selected {
                actions.push(UiAction::SetMode(mode));
            }
        }
    });
    ui.add_space(4.0);
    ui.label(theme::faint(match state.input.mode {
        ContentMode::Stream => "Прямой эфир: названия, описание и теги для трансляции",
        ContentMode::Video => {
            "Готовый ролик: Gemini докрутит название, описание с таймкодами, теги и превью"
        }
    }));
}

/// Режим «Видео»: главное поле — черновик названия / идея ролика.
fn video_idea_section(ui: &mut Ui, state: &mut AppState) {
    ui.label(theme::section_title("Примерное название / идея видео"));
    ui.add(
        TextEdit::multiline(&mut state.input.video_idea)
            .hint_text("Например: Взял Predator за 3 дня соло — что реально помогло")
            .desired_rows(sizes::VIDEO_IDEA_ROWS)
            .desired_width(f32::INFINITY),
    );
    if state.input.video_idea.trim().is_empty() {
        ui.label(
            RichText::new("Главное поле: из черновика Gemini сделает 5 сильных названий")
                .size(theme::fonts::SMALL)
                .color(colors::WARNING),
        );
    }
    ui.label(theme::faint("Ролик для YouTube · превью 16:9"));
}

fn platforms_section(ui: &mut Ui, state: &mut AppState) {
    ui.label(theme::section_title("Платформы"));
    ui.horizontal_wrapped(|ui| {
        for p in Platform::ALL {
            let selected = state.input.platforms.contains(&p);
            if ui
                .add(theme::chip(p.label(), selected, theme::platform_color(p)))
                .clicked()
            {
                state.input.toggle_platform(p);
            }
        }
    });
    if state.input.platforms.is_empty() {
        ui.label(
            RichText::new("Выберите хотя бы одну платформу")
                .size(theme::fonts::SMALL)
                .color(colors::WARNING),
        );
    }
}

fn game_section(ui: &mut Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    ui.horizontal(|ui| {
        ui.label(theme::section_title("Игра"));
        if state.input.mode == ContentMode::Video {
            ui.label(theme::faint("необязательно"));
        }
    });

    // Поле ввода + «Сохранить в Мои игры».
    let game_empty = state.input.game.trim().is_empty();
    let can_save = !game_empty && !state.config.is_saved_game(&state.input.game);
    ui.horizontal(|ui| {
        let save_w = 112.0;
        ui.add(
            TextEdit::singleline(&mut state.input.game)
                .hint_text("Например: Apex Legends")
                .desired_width(ui.available_width() - save_w - ui.spacing().item_spacing.x),
        );
        let resp = ui
            .add_enabled(
                can_save,
                theme::secondary_button("⭐ Сохранить").min_size(Vec2::new(save_w, 0.0)),
            )
            .on_hover_text("Добавить игру в «Мои игры»")
            .on_disabled_hover_text(if game_empty {
                "Введите название игры"
            } else {
                "Эта игра уже есть в «Мои игры»"
            });
        if resp.clicked() {
            actions.push(UiAction::SaveCurrentGame);
        }
    });

    if state.games_editor.is_some() {
        games_editor(ui, state, actions);
        return;
    }

    // Недавние — только те, которых ещё нет в «Мои игры».
    let recent: Vec<String> = state
        .config
        .recent_games
        .iter()
        .filter(|g| !state.config.is_saved_game(g))
        .cloned()
        .collect();
    if !recent.is_empty() {
        ui.label(theme::field_label("Недавние  (ПКМ — убрать из истории)"));
        ui.horizontal_wrapped(|ui| {
            for game in &recent {
                let selected = same_game(game, &state.input.game);
                let resp = ui
                    .add(theme::small_toggle(game, selected))
                    .on_hover_text("Клик — выбрать, правый клик — удалить из истории");
                if resp.clicked() {
                    state.input.game = game.clone();
                }
                if resp.secondary_clicked() {
                    actions.push(UiAction::RemoveRecentGame(game.clone()));
                }
            }
        });
    }

    // Мои игры.
    ui.horizontal(|ui| {
        ui.label(theme::field_label("Мои игры"));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add(theme::text_button("✏ Изменить"))
                .on_hover_text("Переименовать, удалить, поменять порядок или добавить игры")
                .clicked()
            {
                state.games_editor = Some(state.config.saved_games.clone());
            }
        });
    });
    if state.config.saved_games.is_empty() {
        ui.label(theme::faint(
            "Список пуст — введите игру и нажмите «⭐ Сохранить».",
        ));
    } else {
        let saved = state.config.saved_games.clone();
        ui.horizontal_wrapped(|ui| {
            for game in &saved {
                let selected = same_game(game, &state.input.game);
                if ui.add(theme::small_toggle(game, selected)).clicked() {
                    state.input.game = game.clone();
                }
            }
        });
    }
}

/// Режим редактирования «Мои игры»: переименование, порядок, удаление, добавление.
fn games_editor(ui: &mut Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    let Some(list) = state.games_editor.as_mut() else {
        return;
    };
    let mut cancel = false;

    ui.label(theme::field_label("Мои игры — редактирование"));
    theme::editor_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        if list.is_empty() {
            ui.label(theme::faint("Пока пусто — добавьте первую игру."));
        }

        let count = list.len();
        let mut swap: Option<(usize, usize)> = None;
        let mut remove: Option<usize> = None;
        for (i, game) in list.iter_mut().enumerate() {
            // Справа налево: сначала кнопки, затем поле занимает всё оставшееся место.
            let row = Vec2::new(ui.available_width(), ui.spacing().interact_size.y);
            ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                let btn_w = 28.0;
                if ui
                    .add(theme::icon_button("🗑", btn_w))
                    .on_hover_text("Удалить")
                    .clicked()
                {
                    remove = Some(i);
                }
                if ui
                    .add_enabled(i + 1 < count, theme::icon_button("▼", btn_w))
                    .on_hover_text("Ниже")
                    .clicked()
                {
                    swap = Some((i, i + 1));
                }
                if ui
                    .add_enabled(i > 0, theme::icon_button("▲", btn_w))
                    .on_hover_text("Выше")
                    .clicked()
                {
                    swap = Some((i, i - 1));
                }
                ui.add(
                    TextEdit::singleline(game)
                        .hint_text("Название игры")
                        .desired_width(ui.available_width()),
                );
            });
        }
        if let Some((a, b)) = swap {
            list.swap(a, b);
        }
        if let Some(i) = remove {
            list.remove(i);
        }

        ui.horizontal(|ui| {
            if ui.add(theme::secondary_button("+ Добавить игру")).clicked() {
                list.push(String::new());
            }
            if ui
                .add(theme::text_button("↺ Стандартный набор"))
                .on_hover_text("Вернуть стандартный список игр")
                .clicked()
            {
                *list = AppConfig::default_saved_games();
            }
        });
    });

    ui.horizontal(|ui| {
        if ui.add(theme::primary_button("Сохранить список")).clicked() {
            actions.push(UiAction::SaveGamesList);
        }
        if ui.add(theme::secondary_button("Отмена")).clicked() {
            cancel = true;
        }
    });
    if cancel {
        state.games_editor = None;
    }
}

fn same_game(a: &str, b: &str) -> bool {
    let b = b.trim();
    !b.is_empty() && a.to_lowercase() == b.to_lowercase()
}

fn content_type_section(ui: &mut Ui, state: &mut AppState) {
    ui.label(theme::section_title("Тип контента"));
    ui.horizontal_wrapped(|ui| {
        for t in state.input.mode.content_types() {
            let selected = state.input.content_type == *t;
            if ui.add(theme::small_toggle(t, selected)).clicked() {
                state.input.content_type = t.to_string();
            }
        }
    });
    ui.add(
        TextEdit::singleline(&mut state.input.content_type)
            .hint_text("…или впишите свой вариант")
            .desired_width(f32::INFINITY),
    );
}

fn details_section(ui: &mut Ui, state: &mut AppState) {
    let (title, hint) = match state.input.mode {
        ContentMode::Stream => (
            "Детали стрима",
            "Цель стрима, режим, ранг, ивенты, розыгрыши, гости, новый сезон…",
        ),
        ContentMode::Video => (
            "Детали видео",
            "Длительность, ключевые моменты, что происходило на монтаже, фишки…",
        ),
    };
    ui.horizontal(|ui| {
        ui.label(theme::section_title(title));
        ui.label(theme::faint("необязательно"));
    });
    ui.add(
        TextEdit::multiline(&mut state.input.details)
            .hint_text(hint)
            .desired_rows(sizes::DETAILS_ROWS)
            .desired_width(f32::INFINITY),
    );
}

/// Быстрые галочки: какие ссылки и расписание поставить в описание этого стрима.
fn description_extras_section(ui: &mut Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    ui.horizontal(|ui| {
        ui.label(theme::section_title("В описание"));
        ui.label(theme::faint("нажмите, чтобы добавить или убрать"));
    });
    let filled: Vec<(&str, &str)> = LINK_FIELDS
        .iter()
        .filter(|(key, _, _)| state.config.links.is_filled(key))
        .map(|(key, label, _)| (*key, *label))
        .collect();

    ui.horizontal_wrapped(|ui| {
        for (key, label) in &filled {
            let on = state.config.links.is_enabled(key);
            let text = if on {
                format!("✔ {label}")
            } else {
                label.to_string()
            };
            if ui
                .add(theme::small_toggle(&text, on))
                .on_hover_text(state.config.links.url(key))
                .clicked()
            {
                state.config.links.set_enabled(key, !on);
                actions.push(UiAction::PersistConfig);
            }
        }
        let on = state.config.include_schedule;
        let text = if on {
            "✔ Расписание"
        } else {
            "Расписание"
        };
        if ui
            .add(theme::small_toggle(text, on))
            .on_hover_text(if state.config.schedule.trim().is_empty() {
                "Расписание не заполнено — будет плейсхолдер"
            } else {
                state.config.schedule.as_str()
            })
            .clicked()
        {
            state.config.include_schedule = !on;
            actions.push(UiAction::PersistConfig);
        }
    });
    if filled.is_empty() {
        ui.horizontal(|ui| {
            ui.label(theme::faint("Ссылки на соцсети добавляются в настройках."));
            if ui.add(theme::text_button("⚙ Открыть")).clicked() {
                actions.push(UiAction::OpenSettings);
            }
        });
    }
}

fn language_section(ui: &mut Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    ui.horizontal(|ui| {
        ui.label(theme::field_label("Язык текста:"));
        for lang in OutputLanguage::ALL {
            let selected = state.config.language == lang;
            if ui
                .add(theme::chip(lang.label(), selected, colors::ACCENT))
                .clicked()
                && !selected
            {
                state.config.language = lang;
                actions.push(UiAction::PersistConfig);
            }
        }
    });
}

fn generate_button(ui: &mut Ui, state: &AppState, actions: &mut Vec<UiAction>) {
    let loading = state.is_loading();
    let enabled = state.input.is_ready() && !loading;
    let label = if loading {
        "Генерирую…"
    } else {
        "✨ Сгенерировать"
    };
    let button = theme::primary_button(label).min_size(Vec2::new(
        ui.available_width(),
        sizes::PRIMARY_BUTTON_HEIGHT,
    ));

    let resp = ui
        .add_enabled(enabled, button)
        .on_disabled_hover_text(if loading {
            "Генерация уже идёт"
        } else {
            state.input.not_ready_hint()
        });
    if resp.clicked() {
        actions.push(UiAction::Generate);
    }
    ui.vertical_centered(|ui| ui.label(theme::faint("Ctrl + Enter — быстрый запуск")));
}

// ---------------------------------------------------------------------------
// Область результатов
// ---------------------------------------------------------------------------

fn results_area(ui: &mut Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    let status = state.status.clone();
    match status {
        Status::Loading { started } => {
            loading_card(ui, state, started);
            return;
        }
        Status::Error(err) => {
            error_card(ui, state, &err, actions);
            ui.add_space(sizes::SECTION_GAP);
        }
        _ => {}
    }

    if state.result.is_some() {
        results_view(ui, state, actions);
    } else if !matches!(state.status, Status::Error(_)) {
        empty_card(ui, state, actions);
    }
}

fn empty_card(ui: &mut Ui, state: &AppState, actions: &mut Vec<UiAction>) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        ui.set_max_width(520.0);
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("🎮").size(40.0));
                ui.add_space(4.0);
                if state.config.api_key.trim().is_empty() {
                    ui.label(theme::section_title("Сначала добавьте Gemini API Key"));
                    ui.label(theme::dim(
                        "Ключ бесплатный и создаётся за минуту в Google AI Studio.",
                    ));
                    ui.add_space(8.0);
                    if ui.add(theme::primary_button("⚙ Открыть настройки")).clicked() {
                        actions.push(UiAction::OpenSettings);
                    }
                    ui.hyperlink_to("Получить ключ в Google AI Studio", AI_STUDIO_URL);
                } else {
                    ui.label(theme::section_title("Готово к генерации"));
                    ui.label(theme::dim(
                        "Выберите платформы, укажите игру и нажмите «Сгенерировать».",
                    ));
                    ui.label(theme::faint(
                        "Получите 5 названий, описание, теги и промт для превью под каждую платформу.",
                    ));
                }
            });
        });
    });
}

fn loading_card(ui: &mut Ui, state: &AppState, started: Instant) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        ui.set_max_width(520.0);
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add(egui::Spinner::new().size(36.0).color(colors::ACCENT));
                ui.add_space(6.0);
                ui.label(theme::section_title("Gemini пишет тексты…"));
                let platforms: Vec<&str> =
                    state.input.platforms.iter().map(|p| p.label()).collect();
                ui.label(theme::dim(format!("Платформы: {}", platforms.join(", "))));
                ui.label(theme::faint(format!(
                    "{:.0} с · обычно 5–20 секунд",
                    started.elapsed().as_secs_f32()
                )));
            });
        });
    });
    ui.ctx().request_repaint_after(Duration::from_millis(250));
}

fn error_card(ui: &mut Ui, state: &mut AppState, err: &ErrorView, actions: &mut Vec<UiAction>) {
    theme::error_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        Sides::new().show(
            ui,
            |ui| {
                ui.label(
                    RichText::new(format!("⚠ {}", err.title))
                        .family(theme::semibold())
                        .size(theme::fonts::SECTION)
                        .color(colors::ERROR),
                );
            },
            |ui| {
                if ui.small_button("✖").on_hover_text("Скрыть").clicked() {
                    state.status = Status::Idle;
                }
            },
        );
        ui.add(egui::Label::new(RichText::new(&err.message).color(colors::TEXT)).wrap());
        if !err.hint.is_empty() {
            ui.label(theme::dim(&err.hint));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if err.offer_settings
                && ui
                    .add(theme::secondary_button("⚙ Открыть настройки"))
                    .clicked()
            {
                actions.push(UiAction::OpenSettings);
            }
            if state.input.is_ready() && ui.add(theme::secondary_button("🔄 Повторить")).clicked()
            {
                actions.push(UiAction::Generate);
            }
            if err.message.contains("aistudio") || err.hint.contains("aistudio") {
                ui.hyperlink_to("Google AI Studio", AI_STUDIO_URL);
            }
        });
    });
}

fn results_view(ui: &mut Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    let AppState {
        result,
        active_tab,
        copied,
        previews,
        config,
        available_image_models,
        ..
    } = state;
    let Some(result) = result.as_mut() else {
        return;
    };
    if result.platforms.is_empty() {
        return;
    }
    if *active_tab >= result.platforms.len() {
        *active_tab = 0;
    }
    let current = *active_tab;
    let all_text = result.platforms[current].as_plain_text();
    let all_id = format!("{}:all", result.platforms[current].platform);

    // Вкладки платформ + «Копировать всё».
    let mut clicked_tab = None;
    Sides::new().height(34.0).show(
        ui,
        |ui| {
            for (i, pc) in result.platforms.iter().enumerate() {
                let color = Platform::from_label(&pc.platform)
                    .map(theme::platform_color)
                    .unwrap_or(colors::ACCENT);
                if ui
                    .add(theme::chip(&pc.platform, i == current, color))
                    .clicked()
                {
                    clicked_tab = Some(i);
                }
            }
        },
        |ui| {
            copy_button(ui, copied, &all_id, &all_text, actions);
            ui.label(theme::faint("всё сразу:"));
        },
    );
    if let Some(i) = clicked_tab {
        *active_tab = i;
    }
    ui.add_space(6.0);

    let tab = *active_tab;
    let pc = &mut result.platforms[tab];
    let preview = previews.get(tab);
    ScrollArea::vertical()
        .id_salt(("results_scroll", *active_tab))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            titles_card(ui, pc, copied, actions);
            ui.add_space(sizes::SECTION_GAP);
            description_card(ui, pc, copied, actions);
            ui.add_space(sizes::SECTION_GAP);
            tags_card(ui, pc, copied, actions);
            ui.add_space(sizes::SECTION_GAP);
            let models = ImageModelChoice {
                selected: &mut config.image_model,
                fetched: available_image_models,
            };
            preview_card(ui, tab, pc, preview, models, copied, actions);
            ui.add_space(sizes::SECTION_GAP);
        });
}

type Copied = Option<(String, Instant)>;

fn titles_card(ui: &mut Ui, pc: &PlatformContent, copied: &Copied, actions: &mut Vec<UiAction>) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let all = pc.titles.join("\n");
        card_header(
            ui,
            "Названия",
            &format!("{} вариантов", pc.titles.len()),
            |ui| {
                copy_button(
                    ui,
                    copied,
                    &format!("{}:titles", pc.platform),
                    &all,
                    actions,
                );
            },
        );
        ui.add_space(4.0);
        for (i, title) in pc.titles.iter().enumerate() {
            egui::Frame::new()
                .fill(colors::INPUT_BG)
                .corner_radius(sizes::RADIUS)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    Sides::new().shrink_left().wrap().show(
                        ui,
                        |ui| {
                            ui.label(
                                RichText::new(format!("{}.", i + 1)).color(colors::ACCENT_HOVER),
                            );
                            ui.add(egui::Label::new(RichText::new(title).size(16.0)).wrap());
                        },
                        |ui| {
                            copy_button(
                                ui,
                                copied,
                                &format!("{}:title:{i}", pc.platform),
                                title,
                                actions,
                            );
                            ui.label(theme::faint(format!("{} симв.", title.chars().count())));
                        },
                    );
                });
        }
    });
}

fn description_card(
    ui: &mut Ui,
    pc: &mut PlatformContent,
    copied: &Copied,
    actions: &mut Vec<UiAction>,
) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let id = format!("{}:description", pc.platform);
        let text = pc.description.clone();
        card_header(
            ui,
            "Описание",
            "можно отредактировать перед копированием",
            |ui| {
                copy_button(ui, copied, &id, &text, actions);
            },
        );
        ui.add(
            TextEdit::multiline(&mut pc.description)
                .desired_rows(6)
                .desired_width(f32::INFINITY),
        );
    });
}

fn tags_card(ui: &mut Ui, pc: &PlatformContent, copied: &Copied, actions: &mut Vec<UiAction>) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut subtitle = format!("{} шт.", pc.tags.items.len());
        if Platform::from_label(&pc.platform) == Some(Platform::YouTube) {
            subtitle.push_str(&format!(
                " · {} / {} символов в поле «Теги» YouTube",
                youtube_tags_length(&pc.tags.items),
                YOUTUBE_TAGS_LIMIT
            ));
        }
        card_header(ui, "Теги и хэштеги", &subtitle, |_| {});
        ui.horizontal_wrapped(|ui| {
            for tag in &pc.tags.items {
                ui.add(theme::small_chip(tag).sense(egui::Sense::hover()));
            }
        });
        ui.add_space(6.0);
        tag_line(
            ui,
            "Через запятую",
            &pc.tags.comma_line,
            &format!("{}:tags_comma", pc.platform),
            copied,
            actions,
        );
        tag_line(
            ui,
            "Хэштеги",
            &pc.tags.hashtag_line,
            &format!("{}:tags_hash", pc.platform),
            copied,
            actions,
        );
    });
}

fn tag_line(
    ui: &mut Ui,
    label: &str,
    text: &str,
    id: &str,
    copied: &Copied,
    actions: &mut Vec<UiAction>,
) {
    ui.label(theme::field_label(label));
    egui::Frame::new()
        .fill(colors::INPUT_BG)
        .corner_radius(sizes::RADIUS)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            Sides::new().shrink_left().wrap().show(
                ui,
                |ui| {
                    ui.add(egui::Label::new(theme::dim(text)).wrap());
                },
                |ui| copy_button(ui, copied, id, text, actions),
            );
        });
}

/// Выбор модели Nano Banana в блоке превью (сохраняется в config.json).
struct ImageModelChoice<'a> {
    selected: &'a mut String,
    fetched: &'a [String],
}

/// Блок «Превью (Nano Banana)»: промт, модель, генерация картинки строго по кнопке.
fn preview_card(
    ui: &mut Ui,
    tab: usize,
    pc: &mut PlatformContent,
    preview: Option<&PreviewState>,
    models: ImageModelChoice<'_>,
    copied: &Copied,
    actions: &mut Vec<UiAction>,
) {
    let aspect = Platform::from_label(&pc.platform)
        .map(Platform::aspect_ratio)
        .unwrap_or("16:9");
    let loading = preview.is_some_and(PreviewState::is_loading);
    let image = preview.and_then(|p| p.image.as_ref());

    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let id = format!("{}:thumb", pc.platform);
        let text = pc.thumbnail_prompt.clone();
        card_header(
            ui,
            "🍌 Превью (Nano Banana)",
            "картинка рисуется только по кнопке",
            |ui| {
                copy_button(ui, copied, &id, &text, actions);
            },
        );

        ui.label(theme::field_label(
            "Промт (EN) — можно поправить перед генерацией",
        ));
        ui.add(
            TextEdit::multiline(&mut pc.thumbnail_prompt)
                .font(egui::TextStyle::Monospace)
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);

        // Модель Nano Banana.
        ui.horizontal(|ui| {
            ui.label(theme::field_label("Модель:"));
            image_model_combo(ui, models, actions);
        });
        ui.add_space(6.0);

        // Кнопка генерации / индикатор загрузки.
        if loading {
            let secs = match preview.map(|p| &p.status) {
                Some(PreviewStatus::Loading { started }) => started.elapsed().as_secs_f32(),
                _ => 0.0,
            };
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(20.0).color(colors::ACCENT));
                ui.label(theme::dim(format!(
                    "Nano Banana рисует превью {aspect}… {secs:.0} с"
                )));
            });
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        } else if image.is_none() {
            let enabled = !pc.thumbnail_prompt.trim().is_empty();
            let button = theme::primary_button("🎨 Сгенерировать превью (Nano Banana)")
                .min_size(Vec2::new(0.0, sizes::BUTTON_HEIGHT + 4.0));
            if ui
                .add_enabled(enabled, button)
                .on_disabled_hover_text("Промт пустой")
                .clicked()
            {
                actions.push(UiAction::GeneratePreview { tab });
            }
        }
        ui.label(theme::faint(format!(
            "Формат {aspect}. Каждая генерация расходует лимит или бюджет Gemini API."
        )));

        // Ошибка генерации картинки.
        if let Some(PreviewStatus::Error(err)) = preview.map(|p| &p.status) {
            ui.add_space(6.0);
            theme::error_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!("⚠ {}", err.title))
                        .family(theme::semibold())
                        .color(colors::ERROR),
                );
                ui.add(egui::Label::new(RichText::new(&err.message).color(colors::TEXT)).wrap());
                if !err.hint.is_empty() {
                    ui.add(egui::Label::new(theme::dim(&err.hint)).wrap());
                }
                if err.offer_settings
                    && ui
                        .add(theme::secondary_button("⚙ Открыть настройки"))
                        .clicked()
                {
                    actions.push(UiAction::OpenSettings);
                }
            });
        }

        // Готовая картинка + действия.
        if let Some(img) = image {
            ui.add_space(8.0);
            theme::preview_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.add(
                        egui::Image::from_texture(&img.texture)
                            .max_width(ui.available_width())
                            .max_height(sizes::PREVIEW_MAX_HEIGHT)
                            .corner_radius(sizes::RADIUS),
                    );
                });
            });
            ui.label(theme::faint(format!(
                "{}×{} · {} · {}",
                img.width, img.height, img.mime, img.model
            )));
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(theme::secondary_button("💾 Сохранить превью"))
                    .clicked()
                {
                    actions.push(UiAction::SavePreview { tab });
                }
                let copied_now = is_copied(copied, &format!("{tab}:preview"));
                if ui.add(theme::copy_button(copied_now)).clicked() {
                    actions.push(UiAction::CopyPreview { tab });
                }
                let regen = ui
                    .add_enabled(!loading, theme::secondary_button("🔄 Перегенерировать"))
                    .on_hover_text("Нарисовать новую картинку по текущему промту");
                if regen.clicked() {
                    actions.push(UiAction::GeneratePreview { tab });
                }
            });
        }
    });
}

fn image_model_combo(ui: &mut Ui, models: ImageModelChoice<'_>, actions: &mut Vec<UiAction>) {
    let ImageModelChoice { selected, fetched } = models;
    let before = selected.clone();
    let mut options: Vec<String> = IMAGE_MODEL_PRESETS
        .iter()
        .map(|(id, _)| id.to_string())
        .collect();
    for m in fetched {
        if !options.contains(m) {
            options.push(m.clone());
        }
    }
    if !selected.is_empty() && !options.contains(selected) {
        options.insert(0, selected.clone());
    }
    ComboBox::from_id_salt("image_model_combo")
        .selected_text(selected.clone())
        .width(sizes::IMAGE_MODEL_COMBO_WIDTH)
        .show_ui(ui, |ui| {
            for m in options {
                let label = match image_model_note(&m) {
                    Some(note) => format!("{m} — {note}"),
                    None => m.clone(),
                };
                ui.selectable_value(selected, m, label);
            }
        });
    if *selected != before {
        actions.push(UiAction::PersistConfig);
    }
    if let Some(note) = image_model_note(selected) {
        ui.label(theme::faint(note));
    }
}

fn card_header(ui: &mut Ui, title: &str, subtitle: &str, add_right: impl FnOnce(&mut Ui)) {
    Sides::new().show(
        ui,
        |ui| {
            ui.label(theme::section_title(title));
            if !subtitle.is_empty() {
                ui.label(theme::faint(subtitle));
            }
        },
        add_right,
    );
}

fn is_copied(copied: &Copied, id: &str) -> bool {
    copied.as_ref().is_some_and(|(cid, at)| {
        cid == id && at.elapsed().as_secs_f32() < sizes::COPIED_FEEDBACK_SECS
    })
}

fn copy_button(ui: &mut Ui, copied: &Copied, id: &str, text: &str, actions: &mut Vec<UiAction>) {
    let button = theme::copy_button(is_copied(copied, id))
        .min_size(Vec2::new(sizes::COPY_BUTTON_WIDTH, 0.0));
    if ui.add_enabled(!text.trim().is_empty(), button).clicked() {
        actions.push(UiAction::Copy {
            id: id.to_string(),
            text: text.to_string(),
        });
    }
}

// ---------------------------------------------------------------------------
// Модальное окно настроек
// ---------------------------------------------------------------------------

fn settings_modal(ctx: &egui::Context, state: &mut AppState, actions: &mut Vec<UiAction>) {
    let AppState {
        settings_draft,
        show_api_key,
        available_models,
        available_image_models,
        models_loading,
        models_error,
        config_path,
        ..
    } = state;
    let Some(draft) = settings_draft.as_mut() else {
        return;
    };

    let modal = egui::Modal::new(egui::Id::unique("settings_modal"))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            ui.set_width(sizes::SETTINGS_WIDTH);
            ui.label(theme::app_title("Настройки"));
            ui.add_space(6.0);

            ScrollArea::vertical()
                .max_height(sizes::SETTINGS_MAX_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    // Отступ справа, чтобы поля не заезжали под полосу прокрутки.
                    ui.set_max_width(ui.available_width() - 14.0);

                    // --- Gemini API ---
                    ui.label(theme::section_title("Gemini API"));
                    ui.label(theme::field_label("API-ключ"));
                    ui.horizontal(|ui| {
                        let toggle_w = 96.0;
                        ui.add(
                            TextEdit::singleline(&mut draft.api_key)
                                .password(!*show_api_key)
                                .hint_text("AIza…")
                                .desired_width(ui.available_width() - toggle_w - 8.0),
                        );
                        let label = if *show_api_key { "Скрыть" } else { "Показать" };
                        if ui
                            .add(theme::secondary_button(label).min_size(Vec2::new(toggle_w, 0.0)))
                            .clicked()
                        {
                            *show_api_key = !*show_api_key;
                        }
                    });
                    ui.hyperlink_to("Получить ключ бесплатно в Google AI Studio", AI_STUDIO_URL);

                    ui.add_space(8.0);
                    ui.label(theme::field_label("Модель"));
                    ui.horizontal(|ui| {
                        let list: Vec<String> = if available_models.is_empty() {
                            MODEL_PRESETS.iter().map(|s| s.to_string()).collect()
                        } else {
                            available_models.clone()
                        };
                        ComboBox::from_id_salt("model_combo")
                            .selected_text(draft.model.clone())
                            .width(280.0)
                            .show_ui(ui, |ui| {
                                for m in list {
                                    ui.selectable_value(&mut draft.model, m.clone(), m);
                                }
                            });
                        if *models_loading {
                            ui.spinner();
                        } else if ui
                            .add(theme::secondary_button("🔄 Загрузить список"))
                            .on_hover_text("Получить с сервера модели, доступные для вашего ключа")
                            .clicked()
                        {
                            actions.push(UiAction::FetchModels);
                        }
                    });
                    ui.add(
                        TextEdit::singleline(&mut draft.model)
                            .hint_text("или впишите имя модели вручную, например gemini-2.5-flash")
                            .desired_width(f32::INFINITY),
                    );
                    if let Some(err) = models_error.as_ref() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(err).size(theme::fonts::SMALL).color(colors::ERROR),
                            )
                            .wrap(),
                        );
                    } else if !available_models.is_empty() {
                        ui.label(theme::faint(format!(
                            "Доступно моделей для вашего ключа: {} текстовых, {} Nano Banana",
                            available_models.len(),
                            available_image_models.len()
                        )));
                    }

                    // --- Модель картинок ---
                    ui.add_space(8.0);
                    ui.label(theme::field_label("Модель картинок превью (Nano Banana)"));
                    let mut image_actions = Vec::new();
                    ui.horizontal(|ui| {
                        image_model_combo(
                            ui,
                            ImageModelChoice {
                                selected: &mut draft.image_model,
                                fetched: available_image_models,
                            },
                            &mut image_actions,
                        );
                    });
                    ui.add(
                        TextEdit::singleline(&mut draft.image_model)
                            .hint_text("или впишите ID модели вручную, например gemini-nano-banana-2.1")
                            .desired_width(f32::INFINITY),
                    );
                    ui.label(theme::faint(
                        "Картинка рисуется только кнопкой в блоке «Превью» — основная генерация её не тратит.",
                    ));

                    ui.add_space(sizes::SECTION_GAP);
                    ui.separator();

                    // --- Канал ---
                    ui.label(theme::section_title("Канал"));
                    ui.label(theme::field_label("Ник / название канала"));
                    ui.add(
                        TextEdit::singleline(&mut draft.channel_name)
                            .hint_text("Как к вам обращаются зрители")
                            .desired_width(f32::INFINITY),
                    );
                    ui.label(theme::field_label("Язык генерации"));
                    ui.horizontal(|ui| {
                        for lang in OutputLanguage::ALL {
                            ui.radio_value(&mut draft.language, lang, lang.label());
                        }
                    });

                    ui.add_space(sizes::SECTION_GAP);
                    ui.separator();

                    // --- Ссылки ---
                    ui.label(theme::section_title("Постоянные ссылки"));
                    ui.label(theme::faint(
                        "Галочка — ссылка попадёт в описание. Пустые поля в описание не попадают.",
                    ));
                    links_grid(ui, &mut draft.links);

                    ui.add_space(8.0);
                    ui.label(theme::field_label("Расписание стримов"));
                    ui.add(
                        TextEdit::multiline(&mut draft.schedule)
                            .hint_text("Например: Пн, Ср, Пт — 20:00")
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    );
                    ui.checkbox(&mut draft.include_schedule, "Добавлять расписание в описание");
                    if draft.include_schedule && draft.schedule.trim().is_empty() {
                        ui.label(theme::faint(
                            "Поле пустое — в описании будет плейсхолдер [РАСПИСАНИЕ СТРИМОВ].",
                        ));
                    }

                    ui.add_space(sizes::SECTION_GAP);
                    ui.label(theme::faint(format!("Файл настроек: {config_path}")));
                });

            ui.add_space(10.0);
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(theme::primary_button("Сохранить").min_size(Vec2::new(130.0, 36.0)))
                    .clicked()
                {
                    actions.push(UiAction::SaveSettings);
                }
                if ui
                    .add(theme::secondary_button("Отмена").min_size(Vec2::new(100.0, 36.0)))
                    .clicked()
                {
                    actions.push(UiAction::CancelSettings);
                }
            });
        });

    if modal.should_close() {
        actions.push(UiAction::CancelSettings);
    }
}

fn links_grid(ui: &mut Ui, links: &mut SocialLinks) {
    egui::Grid::new("links_grid")
        .num_columns(3)
        .spacing([10.0, 8.0])
        .show(ui, |ui| {
            for (key, label, hint) in LINK_FIELDS {
                let filled = links.is_filled(key);
                let mut on = filled && links.is_enabled(key);
                let resp = ui
                    .add_enabled(filled, egui::Checkbox::without_text(&mut on))
                    .on_hover_text("Галочка — добавлять эту ссылку в описание")
                    .on_disabled_hover_text("Сначала вставьте ссылку");
                if resp.changed() {
                    links.set_enabled(key, on);
                }
                ui.label(theme::dim(label));
                if let Some(url) = links.url_mut(key) {
                    ui.add(
                        TextEdit::singleline(url)
                            .hint_text(hint)
                            .desired_width(f32::INFINITY),
                    );
                }
                ui.end_row();
            }
        });
}

// ---------------------------------------------------------------------------
// Таймеры подсказок
// ---------------------------------------------------------------------------

/// Убирает «Скопировано!» и уведомления по таймеру и планирует перерисовку.
fn expire_feedback(ctx: &egui::Context, state: &mut AppState) {
    if let Some((_, at)) = &state.copied {
        let left = sizes::COPIED_FEEDBACK_SECS - at.elapsed().as_secs_f32();
        if left <= 0.0 {
            state.copied = None;
        } else {
            ctx.request_repaint_after(Duration::from_secs_f32(left));
        }
    }
    if let Some(notice) = &state.notice {
        let left = sizes::NOTICE_SECS - notice.at.elapsed().as_secs_f32();
        if left <= 0.0 {
            state.notice = None;
        } else {
            ctx.request_repaint_after(Duration::from_secs_f32(left));
        }
    }
}
