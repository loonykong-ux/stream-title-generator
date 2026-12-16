//! Связка модулей: принимает действия из `ui.rs`, запускает запросы к Gemini
//! в фоновом tokio-рантайме, работает с буфером обмена и сохраняет настройки.
//!
//! UI никогда не ждёт сеть: результат приходит через канал, а окно перерисовывается
//! по `request_repaint()`.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use crate::config::{AppConfig, DEFAULT_MODEL};
use crate::gemini::{GeminiClient, GeminiError};
use crate::models::{AppState, ErrorView, GenerationRequest, GenerationResult, Notice, Status, UiAction};
use crate::ui;

enum WorkerMessage {
    Generated {
        result: Result<GenerationResult, GeminiError>,
        started: Instant,
    },
    Models(Result<Vec<String>, GeminiError>),
}

pub struct StreamApp {
    state: AppState,
    runtime: Option<tokio::runtime::Runtime>,
    gemini: GeminiClient,
    tx: Sender<WorkerMessage>,
    rx: Receiver<WorkerMessage>,
    clipboard: Option<arboard::Clipboard>,
}

impl StreamApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let config = AppConfig::load();
        let state = AppState::new(config, AppConfig::path_display());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("gemini-worker")
            .enable_all()
            .build()
            .ok();
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            state,
            runtime,
            gemini: GeminiClient::new(),
            tx,
            rx,
            clipboard: None,
        };
        if app.runtime.is_none() {
            app.notify("Не удалось запустить фоновый поток для запросов", true);
        }
        app
    }

    // -----------------------------------------------------------------------
    // Действия
    // -----------------------------------------------------------------------

    fn handle(&mut self, action: UiAction, ctx: &egui::Context) {
        match action {
            UiAction::Generate => self.start_generation(ctx),
            UiAction::Copy { id, text } => self.copy_to_clipboard(ctx, id, text),
            UiAction::OpenSettings => {
                self.state.settings_draft = Some(self.state.config.clone());
                self.state.show_api_key = false;
                self.state.models_error = None;
            }
            UiAction::CancelSettings => self.state.settings_draft = None,
            UiAction::SaveSettings => self.save_settings(),
            UiAction::FetchModels => self.fetch_models(ctx),
            UiAction::RemoveRecentGame(game) => {
                self.state.config.forget_game(&game);
                self.persist();
            }
            UiAction::SaveCurrentGame => {
                let game = self.state.input.game.trim().to_string();
                if self.state.config.save_game(&game) {
                    self.persist();
                    self.notify(&format!("«{game}» добавлена в «Мои игры»"), false);
                }
            }
            UiAction::SaveGamesList => {
                if let Some(list) = self.state.games_editor.take() {
                    self.state.config.set_saved_games(list);
                    self.persist();
                    self.notify("Список «Мои игры» сохранён", false);
                }
            }
            UiAction::PersistConfig => self.persist(),
        }
    }

    fn start_generation(&mut self, ctx: &egui::Context) {
        if self.state.is_loading() {
            return;
        }
        if !self.state.input.is_ready() {
            self.notify("Выберите платформу и укажите игру", true);
            return;
        }
        if self.state.config.api_key.trim().is_empty() {
            self.state.status = Status::Error(error_view(&GeminiError::NoApiKey));
            self.handle(UiAction::OpenSettings, ctx);
            return;
        }
        if self.runtime.is_none() {
            self.notify("Фоновый поток недоступен — перезапустите приложение", true);
            return;
        }

        // Запоминаем ввод: игру в историю, выбранные платформы и тип контента.
        let input = self.state.input.clone();
        let cfg = &mut self.state.config;
        cfg.remember_game(&input.game);
        cfg.selected_platforms = input.platforms.clone();
        cfg.last_content_type = input.content_type.trim().to_string();
        let request = GenerationRequest {
            input,
            language: cfg.language,
            channel_name: cfg.channel_name.clone(),
            links: cfg.links.filled(),
            schedule: cfg.include_schedule.then(|| cfg.schedule.clone()),
        };
        let api_key = cfg.api_key.clone();
        let model = cfg.model.clone();
        self.persist();

        let started = Instant::now();
        self.state.status = Status::Loading { started };

        let client = self.gemini.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        runtime.spawn(async move {
            let result = client.generate(&api_key, &model, &request).await;
            let _ = tx.send(WorkerMessage::Generated { result, started });
            ctx.request_repaint();
        });
    }

    fn fetch_models(&mut self, ctx: &egui::Context) {
        if self.state.models_loading {
            return;
        }
        let key = self
            .state
            .settings_draft
            .as_ref()
            .map(|d| d.api_key.clone())
            .unwrap_or_else(|| self.state.config.api_key.clone());
        if key.trim().is_empty() {
            self.state.models_error = Some("Сначала введите API-ключ.".into());
            return;
        }
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        self.state.models_loading = true;
        self.state.models_error = None;

        let client = self.gemini.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        runtime.spawn(async move {
            let result = client.list_models(&key).await;
            let _ = tx.send(WorkerMessage::Models(result));
            ctx.request_repaint();
        });
    }

    fn save_settings(&mut self) {
        let Some(mut draft) = self.state.settings_draft.take() else {
            return;
        };
        draft.api_key = draft.api_key.trim().trim_matches('"').trim().to_string();
        draft.model = draft.model.trim().trim_start_matches("models/").to_string();
        if draft.model.is_empty() {
            draft.model = DEFAULT_MODEL.to_string();
        }
        // История и последние выборы живут в основном конфиге — не затираем их черновиком.
        draft.recent_games = self.state.config.recent_games.clone();
        draft.saved_games = self.state.config.saved_games.clone();
        draft.selected_platforms = self.state.config.selected_platforms.clone();
        draft.last_content_type = self.state.config.last_content_type.clone();

        let key_changed = draft.api_key != self.state.config.api_key;
        self.state.config = draft;
        if key_changed && matches!(&self.state.status, Status::Error(e) if e.offer_settings) {
            self.state.status = Status::Idle;
        }
        match self.state.config.save() {
            Ok(()) => self.notify("Настройки сохранены", false),
            Err(e) => self.notify(&e, true),
        }
    }

    fn copy_to_clipboard(&mut self, ctx: &egui::Context, id: String, text: String) {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let copied_by_arboard = self
            .clipboard
            .as_mut()
            .is_some_and(|cb| cb.set_text(text.clone()).is_ok());
        if !copied_by_arboard {
            // Запасной путь — встроенный буфер обмена egui.
            ctx.copy_text(text);
        }
        self.state.copied = Some((id, Instant::now()));
    }

    fn persist(&mut self) {
        if let Err(e) = self.state.config.save() {
            self.notify(&e, true);
        }
    }

    fn notify(&mut self, text: &str, is_error: bool) {
        self.state.notice = Some(Notice {
            text: text.to_string(),
            is_error,
            at: Instant::now(),
        });
    }

    // -----------------------------------------------------------------------
    // Ответы фоновых задач
    // -----------------------------------------------------------------------

    fn poll_worker(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                WorkerMessage::Generated { result, started } => match result {
                    Ok(result) => {
                        self.state.result = Some(result);
                        self.state.active_tab = 0;
                        self.state.status = Status::Done {
                            seconds: started.elapsed().as_secs_f32(),
                        };
                    }
                    Err(err) => self.state.status = Status::Error(error_view(&err)),
                },
                WorkerMessage::Models(result) => {
                    self.state.models_loading = false;
                    match result {
                        Ok(list) if list.is_empty() => {
                            self.state.models_error =
                                Some("Сервер вернул пустой список моделей.".into());
                        }
                        Ok(list) => {
                            self.state.available_models = list;
                            self.state.models_error = None;
                        }
                        Err(err) => {
                            self.state.models_error =
                                Some(format!("{}: {}", err.title(), err.message()));
                        }
                    }
                }
            }
        }
    }
}

fn error_view(err: &GeminiError) -> ErrorView {
    ErrorView {
        title: err.title().to_string(),
        message: err.message(),
        hint: err.hint().to_string(),
        offer_settings: err.concerns_settings(),
    }
}

impl eframe::App for StreamApp {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let actions = ui::draw(ui, &mut self.state);
        let ctx = ui.ctx().clone();
        for action in actions {
            self.handle(action, &ctx);
        }
    }
}

impl Drop for StreamApp {
    fn drop(&mut self) {
        // Не ждём незавершённые запросы при закрытии окна.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}
