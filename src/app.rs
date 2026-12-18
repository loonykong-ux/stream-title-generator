//! Связка модулей: принимает действия из `ui.rs`, запускает запросы к Gemini
//! в фоновом tokio-рантайме, работает с буфером обмена, файлами превью и сохраняет настройки.
//!
//! UI никогда не ждёт сеть: результат приходит через канал, а окно перерисовывается
//! по `request_repaint()`.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use crate::config::{AppConfig, DEFAULT_IMAGE_MODEL, DEFAULT_MODEL};
use crate::gemini::{GeminiClient, GeminiError, GeneratedImage, ModelLists};
use crate::models::{
    AppState, ContentMode, ErrorView, GenerationRequest, GenerationResult, Notice, Platform,
    PreviewImage, PreviewState, PreviewStatus, Status, UiAction,
};
use crate::ui;

/// Картинка превью, уже раскодированная в фоне (готова к показу).
struct DecodedPreview {
    bytes: Vec<u8>,
    mime: String,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

enum WorkerMessage {
    Generated {
        result: Result<GenerationResult, GeminiError>,
        started: Instant,
    },
    Models(Result<ModelLists, GeminiError>),
    Preview {
        tab: usize,
        generation: u64,
        model: String,
        result: Result<DecodedPreview, GeminiError>,
    },
    PreviewSaved(Result<Option<PathBuf>, String>),
}

pub struct StreamApp {
    state: AppState,
    runtime: Option<tokio::runtime::Runtime>,
    gemini: GeminiClient,
    tx: Sender<WorkerMessage>,
    rx: Receiver<WorkerMessage>,
    clipboard: Option<arboard::Clipboard>,
    /// Номер текущего результата: ответы превью для старых результатов отбрасываются.
    result_generation: u64,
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
            result_generation: 0,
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
            UiAction::SetMode(mode) => self.set_mode(mode),
            UiAction::GeneratePreview { tab } => self.generate_preview(ctx, tab),
            UiAction::SavePreview { tab } => self.save_preview(ctx, tab),
            UiAction::CopyPreview { tab } => self.copy_preview(tab),
        }
    }

    fn set_mode(&mut self, mode: ContentMode) {
        let input = &mut self.state.input;
        if input.mode == mode {
            return;
        }
        // Каждый режим помнит свой тип контента.
        self.state
            .config
            .set_last_content_type(input.mode, &input.content_type);
        input.mode = mode;
        input.content_type = self.state.config.last_content_type_for(mode);
        self.state.config.mode = mode;
        self.persist();
    }

    fn start_generation(&mut self, ctx: &egui::Context) {
        if self.state.is_loading() {
            return;
        }
        if !self.state.input.is_ready() {
            let hint = self.state.input.not_ready_hint();
            self.notify(hint, true);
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
        if input.mode == ContentMode::Stream {
            cfg.selected_platforms = input.platforms.clone();
        }
        cfg.set_last_content_type(input.mode, &input.content_type);
        cfg.mode = input.mode;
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
        draft.image_model = draft
            .image_model
            .trim()
            .trim_start_matches("models/")
            .to_string();
        if draft.image_model.is_empty() {
            draft.image_model = DEFAULT_IMAGE_MODEL.to_string();
        }
        // История и последние выборы живут в основном конфиге — не затираем их черновиком.
        let cfg = &self.state.config;
        draft.recent_games = cfg.recent_games.clone();
        draft.saved_games = cfg.saved_games.clone();
        draft.selected_platforms = cfg.selected_platforms.clone();
        draft.last_content_type = cfg.last_content_type.clone();
        draft.last_video_content_type = cfg.last_video_content_type.clone();
        draft.mode = cfg.mode;

        let key_changed = draft.api_key != cfg.api_key;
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
        let copied_by_arboard = self
            .clipboard()
            .is_some_and(|cb| cb.set_text(text.clone()).is_ok());
        if !copied_by_arboard {
            // Запасной путь — встроенный буфер обмена egui.
            ctx.copy_text(text);
        }
        self.state.copied = Some((id, Instant::now()));
    }

    fn clipboard(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        self.clipboard.as_mut()
    }

    // -----------------------------------------------------------------------
    // Превью (Nano Banana) — только по кнопке
    // -----------------------------------------------------------------------

    fn generate_preview(&mut self, ctx: &egui::Context, tab: usize) {
        let Some(content) = self
            .state
            .result
            .as_ref()
            .and_then(|r| r.platforms.get(tab))
        else {
            return;
        };
        let prompt = content.thumbnail_prompt.clone();
        let aspect_ratio = Platform::from_label(&content.platform)
            .map(Platform::aspect_ratio)
            .unwrap_or("16:9");
        let api_key = self.state.config.api_key.clone();
        let model = self.state.config.image_model.clone();
        let generation = self.result_generation;

        if self.state.previews.len() <= tab {
            self.state.previews.resize_with(tab + 1, PreviewState::new);
        }
        let preview = &mut self.state.previews[tab];
        if preview.is_loading() {
            return;
        }
        if api_key.trim().is_empty() {
            preview.status = PreviewStatus::Error(image_error_view(&GeminiError::NoApiKey));
            return;
        }
        let Some(runtime) = self.runtime.as_ref() else {
            self.notify("Фоновый поток недоступен — перезапустите приложение", true);
            return;
        };
        preview.status = PreviewStatus::Loading {
            started: Instant::now(),
        };

        let client = self.gemini.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        runtime.spawn(async move {
            let result = client
                .generate_image(&api_key, &model, &prompt, aspect_ratio)
                .await
                .and_then(decode_preview);
            let _ = tx.send(WorkerMessage::Preview {
                tab,
                generation,
                model,
                result,
            });
            ctx.request_repaint();
        });
    }

    fn save_preview(&mut self, ctx: &egui::Context, tab: usize) {
        let Some(image) = self.state.previews.get(tab).and_then(|p| p.image.as_ref()) else {
            return;
        };
        let job = SaveJob {
            bytes: image.bytes.clone(),
            mime: image.mime.clone(),
            rgba: image.rgba.clone(),
            width: image.width,
            height: image.height,
        };
        let platform = self
            .state
            .result
            .as_ref()
            .and_then(|r| r.platforms.get(tab))
            .map(|p| p.platform.to_lowercase().replace(' ', "-"))
            .unwrap_or_else(|| "youtube".into());
        let default_ext = if job.mime == "image/jpeg" {
            "jpg"
        } else {
            "png"
        };
        let file_name = format!("preview-{platform}.{default_ext}");

        let tx = self.tx.clone();
        let ctx = ctx.clone();
        // Диалог выбора файла открываем в отдельном потоке, чтобы окно не замирало.
        std::thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Сохранить превью")
                .set_file_name(file_name)
                .add_filter("PNG", &["png"])
                .add_filter("JPEG", &["jpg", "jpeg"])
                .save_file();
            let result = match picked {
                Some(path) => write_preview(&path, &job).map(Some),
                None => Ok(None),
            };
            let _ = tx.send(WorkerMessage::PreviewSaved(result));
            ctx.request_repaint();
        });
    }

    fn copy_preview(&mut self, tab: usize) {
        let Some(image) = self.state.previews.get(tab).and_then(|p| p.image.as_ref()) else {
            return;
        };
        let data = arboard::ImageData {
            width: image.width as usize,
            height: image.height as usize,
            bytes: Cow::Owned(image.rgba.clone()),
        };
        let copied = self.clipboard().map(|cb| cb.set_image(data));
        match copied {
            Some(Ok(())) => {
                self.state.copied = Some((format!("{tab}:preview"), Instant::now()));
                self.notify("Картинка превью скопирована в буфер обмена", false);
            }
            Some(Err(e)) => self.notify(&format!("Не удалось скопировать картинку: {e}"), true),
            None => self.notify("Буфер обмена недоступен", true),
        }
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

    fn poll_worker(&mut self, ctx: &egui::Context) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                WorkerMessage::Generated { result, started } => match result {
                    Ok(result) => {
                        self.result_generation += 1;
                        self.state.previews = result
                            .platforms
                            .iter()
                            .map(|_| PreviewState::new())
                            .collect();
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
                        Ok(lists) if lists.text.is_empty() && lists.image.is_empty() => {
                            self.state.models_error =
                                Some("Сервер вернул пустой список моделей.".into());
                        }
                        Ok(lists) => {
                            if !lists.text.is_empty() {
                                self.state.available_models = lists.text;
                            }
                            self.state.available_image_models = lists.image;
                            self.state.models_error = None;
                        }
                        Err(err) => {
                            self.state.models_error =
                                Some(format!("{}: {}", err.title(), err.message()));
                        }
                    }
                }
                WorkerMessage::Preview {
                    tab,
                    generation,
                    model,
                    result,
                } => {
                    if generation != self.result_generation {
                        continue; // Ответ для старого результата — уже не нужен.
                    }
                    let Some(preview) = self.state.previews.get_mut(tab) else {
                        continue;
                    };
                    match result {
                        Ok(img) => {
                            let color = egui::ColorImage::from_rgba_unmultiplied(
                                [img.width as usize, img.height as usize],
                                &img.rgba,
                            );
                            let texture = ctx.load_texture(
                                format!("preview-{generation}-{tab}"),
                                color,
                                egui::TextureOptions::LINEAR,
                            );
                            preview.image = Some(PreviewImage {
                                bytes: img.bytes,
                                mime: img.mime,
                                width: img.width,
                                height: img.height,
                                rgba: img.rgba,
                                texture,
                                model,
                            });
                            preview.status = PreviewStatus::Idle;
                        }
                        Err(err) => preview.status = PreviewStatus::Error(image_error_view(&err)),
                    }
                }
                WorkerMessage::PreviewSaved(result) => match result {
                    Ok(Some(path)) => {
                        self.notify(&format!("Превью сохранено: {}", path.display()), false)
                    }
                    Ok(None) => {}
                    Err(e) => self.notify(&e, true),
                },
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

fn image_error_view(err: &GeminiError) -> ErrorView {
    ErrorView {
        hint: err.image_hint().to_string(),
        ..error_view(err)
    }
}

// ---------------------------------------------------------------------------
// Картинки: раскодирование и сохранение
// ---------------------------------------------------------------------------

fn decode_preview(img: GeneratedImage) -> Result<DecodedPreview, GeminiError> {
    let decoded = image::load_from_memory(&img.bytes)
        .map_err(|e| GeminiError::BadResponse(format!("Не удалось открыть картинку: {e}")))?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(DecodedPreview {
        bytes: img.bytes,
        mime: img.mime,
        width,
        height,
        rgba: rgba.into_raw(),
    })
}

struct SaveJob {
    bytes: Vec<u8>,
    mime: String,
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

/// Пишет превью в файл: если формат совпадает — исходные байты без пережатия, иначе перекодирует.
fn write_preview(path: &Path, job: &SaveJob) -> Result<PathBuf, String> {
    let mut path = path.to_path_buf();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase());
    let as_jpeg = match ext.as_deref() {
        Some("jpg") | Some("jpeg") => true,
        Some("png") => false,
        _ => {
            path.set_extension("png");
            false
        }
    };
    let bytes = match (as_jpeg, job.mime.as_str()) {
        (true, "image/jpeg") | (false, "image/png") => job.bytes.clone(),
        _ => encode_image(&job.rgba, job.width, job.height, as_jpeg)?,
    };
    std::fs::write(&path, bytes).map_err(|e| format!("Не удалось сохранить файл: {e}"))?;
    Ok(path)
}

fn encode_image(rgba: &[u8], width: u32, height: u32, jpeg: bool) -> Result<Vec<u8>, String> {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| "Повреждённые данные картинки".to_string())?;
    let mut out = std::io::Cursor::new(Vec::new());
    let dynamic = image::DynamicImage::ImageRgba8(img);
    if jpeg {
        let rgb = dynamic.to_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92)
            .encode_image(&rgb)
            .map_err(|e| format!("Не удалось сохранить JPEG: {e}"))?;
    } else {
        dynamic
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|e| format!("Не удалось сохранить PNG: {e}"))?;
    }
    Ok(out.into_inner())
}

impl eframe::App for StreamApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker(ctx);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Vec<u8>, SaveJob) {
        let rgba: Vec<u8> = (0..4 * 3 * 2).map(|i| (i * 10) as u8).collect();
        let png = encode_image(&rgba, 3, 2, false).unwrap();
        let job = SaveJob {
            bytes: png.clone(),
            mime: "image/png".into(),
            rgba,
            width: 3,
            height: 2,
        };
        (png, job)
    }

    #[test]
    fn preview_is_decoded_and_saved_in_both_formats() {
        let (png, job) = sample();
        let decoded = decode_preview(GeneratedImage {
            bytes: png.clone(),
            mime: "image/png".into(),
        })
        .unwrap();
        assert_eq!((decoded.width, decoded.height), (3, 2));
        assert_eq!(decoded.rgba, job.rgba);

        let dir = std::env::temp_dir().join(format!("stg-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // PNG сохраняется без пережатия.
        let p = write_preview(&dir.join("a.png"), &job).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), png);
        // JPEG перекодируется.
        let j = write_preview(&dir.join("b.JPG"), &job).unwrap();
        assert_eq!(
            image::guess_format(&std::fs::read(&j).unwrap()).unwrap(),
            image::ImageFormat::Jpeg
        );
        // Без расширения — добавляется .png.
        let n = write_preview(&dir.join("c"), &job).unwrap();
        assert_eq!(n.extension().unwrap(), "png");
        std::fs::remove_dir_all(&dir).ok();

        assert!(
            decode_preview(GeneratedImage {
                bytes: vec![1, 2, 3],
                mime: "image/png".into()
            })
            .is_err()
        );
    }
}
