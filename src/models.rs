//! Структуры данных приложения: ввод пользователя, ответ Gemini, состояние UI
//! и список действий, которые интерфейс передаёт в логику.
//!
//! Здесь нет ни отрисовки, ни сети, ни работы с файлами — только данные.

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::config::AppConfig;

// ---------------------------------------------------------------------------
// Платформы и пресеты
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Platform {
    YouTube,
    Twitch,
    TikTok,
    InstagramReels,
}

impl Platform {
    pub const ALL: [Platform; 4] = [
        Platform::YouTube,
        Platform::Twitch,
        Platform::TikTok,
        Platform::InstagramReels,
    ];

    /// Название платформы — показывается в UI и передаётся в Gemini как идентификатор.
    pub fn label(self) -> &'static str {
        match self {
            Platform::YouTube => "YouTube",
            Platform::Twitch => "Twitch",
            Platform::TikTok => "TikTok",
            Platform::InstagramReels => "Instagram Reels",
        }
    }

    pub fn from_label(label: &str) -> Option<Platform> {
        let l = label.trim().to_lowercase();
        Platform::ALL.into_iter().find(|p| {
            let own = p.label().to_lowercase();
            l == own || (l.contains("instagram") && *p == Platform::InstagramReels)
        })
    }

    /// Соотношение сторон превью для этой платформы.
    pub fn aspect_ratio(self) -> &'static str {
        match self {
            Platform::YouTube | Platform::Twitch => "16:9",
            Platform::TikTok | Platform::InstagramReels => "9:16",
        }
    }

    /// Сколько тегов принимает площадка (Twitch — не больше 10).
    pub fn max_tags(self) -> Option<usize> {
        match self {
            Platform::Twitch => Some(10),
            _ => None,
        }
    }

    /// До скольких символов добивать поле тегов (YouTube: близко к лимиту 500, но не впритык).
    pub fn tags_char_budget(self) -> Option<usize> {
        match self {
            Platform::YouTube => Some(YOUTUBE_TAGS_TARGET),
            _ => None,
        }
    }

    /// Правила платформы, которые уходят в промт Gemini.
    pub fn prompt_rules(self) -> &'static str {
        match self {
            Platform::YouTube => {
                "YouTube live stream / VOD. Titles: max 100 characters, ideally 45-70, the strongest hook in the first 40 characters. \
                 Description: first 2 lines are a hook (they show before 'Show more'), then what happens on the stream, \
                 then the links block (only if links are given), schedule (only if requested), a short call to subscribe, and 3 hashtags at the very end. \
                 Tags: 35-45 search tags ordered from most to least important (game name and its spellings, mode, rank, season, \
                 language, 'стрим', long-tail search phrases). Aim for about 550 characters in total: the app trims the least \
                 important tags at the end to fit YouTube's 500-character limit."
            }
            Platform::Twitch => {
                "Twitch live stream. Titles: max 140 characters, energetic, can include one short [TAG] like [RU] or [!drops]. \
                 Description: text for the 'About' panel / go-live announcement in Telegram or Discord: short, with links block and schedule (only if given). \
                 Tags: up to 10 Twitch tags, each max 25 characters, letters and digits only, no spaces (CamelCase allowed)."
            }
            Platform::TikTok => {
                "TikTok LIVE / short clip. Titles: very short punchy hooks, ideally under 40 characters. \
                 Description: caption-style, 1-3 short lines, max 150 characters before hashtags, light emoji usage. \
                 Tags: 5-8 hashtags mixing broad and niche (game, genre, trend)."
            }
            Platform::InstagramReels => {
                "Instagram Reels / live. Titles: short hooks for the first line of the caption, under 60 characters. \
                 Description: caption with a hook line, 2-4 short lines about the content, a call to action, links block. \
                 Tags: 5-10 hashtags, relevant to the game and gaming community."
            }
        }
    }
}

/// Лимит поля «Теги» на YouTube.
pub const YOUTUBE_TAGS_LIMIT: usize = 500;
/// Сколько символов набирать: близко к лимиту, с небольшим запасом.
pub const YOUTUBE_TAGS_TARGET: usize = 480;
/// Сколько хэштегов оставлять в готовой строке с `#`.
pub const MAX_HASHTAGS: usize = 15;

/// Длина тегов так, как её считает YouTube Studio: теги через запятую,
/// а тег с пробелом YouTube берёт в кавычки (+2 символа).
pub fn youtube_tags_length(items: &[String]) -> usize {
    let tags: usize = items
        .iter()
        .map(|t| t.chars().count() + if t.contains(' ') { 2 } else { 0 })
        .sum();
    tags + items.len().saturating_sub(1)
}

/// Режим генерации: прямой эфир или уже смонтированный ролик.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ContentMode {
    #[default]
    Stream,
    Video,
}

impl ContentMode {
    pub const ALL: [ContentMode; 2] = [ContentMode::Stream, ContentMode::Video];

    pub fn label(self) -> &'static str {
        match self {
            ContentMode::Stream => "Стрим",
            ContentMode::Video => "Видео",
        }
    }

    /// Пресеты «Тип контента» для режима.
    pub fn content_types(self) -> &'static [&'static str] {
        match self {
            ContentMode::Stream => CONTENT_TYPES,
            ContentMode::Video => VIDEO_CONTENT_TYPES,
        }
    }
}

/// Стартовый набор для списка «Мои игры» (пользователь может его менять).
pub const GAME_PRESETS: &[&str] = &[
    "Apex Legends",
    "Fortnite",
    "Valorant",
    "Counter-Strike 2",
    "Minecraft",
    "Dota 2",
    "Warzone",
    "GTA V RP",
];

/// Типы / настроение контента.
pub const CONTENT_TYPES: &[&str] = &[
    "Рейтинговый гринд",
    "Казуальная игра",
    "Челлендж",
    "Разбор билдов / гайд",
    "Нарезка лучших моментов",
    "Первое прохождение",
    "Турнир / кастомки",
    "Новый сезон / обновление",
    "Общение с чатом",
];

/// Типы контента для режима «Видео».
pub const VIDEO_CONTENT_TYPES: &[&str] = &[
    "Челлендж",
    "Гайд / Разбор",
    "Нарезка моментов",
    "Прохождение",
    "Обзор",
    "Летсплей",
    "Турнир",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OutputLanguage {
    #[default]
    Russian,
    English,
}

impl OutputLanguage {
    pub const ALL: [OutputLanguage; 2] = [OutputLanguage::Russian, OutputLanguage::English];

    pub fn label(self) -> &'static str {
        match self {
            OutputLanguage::Russian => "Русский",
            OutputLanguage::English => "English",
        }
    }

    pub fn prompt_name(self) -> &'static str {
        match self {
            OutputLanguage::Russian => "Russian",
            OutputLanguage::English => "English",
        }
    }
}

// ---------------------------------------------------------------------------
// Ввод пользователя
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct StreamInput {
    pub mode: ContentMode,
    pub platforms: Vec<Platform>,
    pub game: String,
    /// Режим «Видео»: черновик названия / идея ролика.
    pub video_idea: String,
    pub content_type: String,
    pub details: String,
}

impl StreamInput {
    pub fn toggle_platform(&mut self, p: Platform) {
        if let Some(pos) = self.platforms.iter().position(|x| *x == p) {
            self.platforms.remove(pos);
        } else {
            self.platforms.push(p);
            // Держим порядок как в Platform::ALL — так вкладки результатов стабильны.
            self.platforms
                .sort_by_key(|x| Platform::ALL.iter().position(|a| a == x));
        }
    }

    /// Готов ли ввод к генерации: стрим — платформа и игра, видео — идея ролика.
    pub fn is_ready(&self) -> bool {
        match self.mode {
            ContentMode::Stream => !self.platforms.is_empty() && !self.game.trim().is_empty(),
            ContentMode::Video => !self.video_idea.trim().is_empty(),
        }
    }

    /// Для каких площадок генерировать: видео — всегда ролик для YouTube.
    pub fn target_platforms(&self) -> Vec<Platform> {
        match self.mode {
            ContentMode::Stream => self.platforms.clone(),
            ContentMode::Video => vec![Platform::YouTube],
        }
    }

    pub fn not_ready_hint(&self) -> &'static str {
        match self.mode {
            ContentMode::Stream => "Выберите платформу и укажите игру",
            ContentMode::Video => "Впишите примерное название или идею видео",
        }
    }
}

/// Всё, что нужно клиенту Gemini для одного запроса.
#[derive(Debug, Clone)]
pub struct GenerationRequest {
    pub input: StreamInput,
    pub language: OutputLanguage,
    pub channel_name: String,
    pub links: Vec<(String, String)>,
    /// `None` — расписание в описание не ставить; `Some("")` — плейсхолдер.
    pub schedule: Option<String>,
}

// ---------------------------------------------------------------------------
// Ответ Gemini (совпадает с responseSchema в gemini.rs)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GenerationResult {
    pub platforms: Vec<PlatformContent>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlatformContent {
    pub platform: String,
    pub titles: Vec<String>,
    pub description: String,
    pub tags: TagsBlock,
    pub thumbnail_prompt: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TagsBlock {
    /// Отдельные теги без `#`.
    pub items: Vec<String>,
    /// Готовая строка «тег1, тег2, тег3».
    pub comma_line: String,
    /// Готовая строка «#тег1 #тег2 #тег3».
    pub hashtag_line: String,
}

impl PlatformContent {
    /// Весь блок одним текстом — для кнопки «Копировать всё».
    pub fn as_plain_text(&self) -> String {
        let mut out = String::new();
        out.push_str("НАЗВАНИЯ\n");
        for (i, t) in self.titles.iter().enumerate() {
            out.push_str(&format!("{}. {}\n", i + 1, t));
        }
        out.push_str("\nОПИСАНИЕ\n");
        out.push_str(&self.description);
        out.push_str("\n\nТЕГИ\n");
        out.push_str(&self.tags.comma_line);
        out.push('\n');
        out.push_str(&self.tags.hashtag_line);
        out.push_str("\n\nПРОМТ ДЛЯ ПРЕВЬЮ (NANO BANANA)\n");
        out.push_str(&self.thumbnail_prompt);
        out.push('\n');
        out
    }
}

// ---------------------------------------------------------------------------
// Состояние приложения
// ---------------------------------------------------------------------------

/// Ошибка в виде, готовом к показу.
#[derive(Debug, Clone)]
pub struct ErrorView {
    pub title: String,
    pub message: String,
    pub hint: String,
    /// Показать кнопку «Открыть настройки».
    pub offer_settings: bool,
}

#[derive(Debug, Clone)]
pub enum Status {
    Idle,
    Loading { started: Instant },
    Done { seconds: f32 },
    Error(ErrorView),
}

/// Готовая картинка превью от Nano Banana.
pub struct PreviewImage {
    /// Файл как его вернул Gemini (PNG или JPEG) — сохраняется без пережатия.
    pub bytes: Vec<u8>,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    /// Пиксели RGBA — для копирования картинки в буфер обмена.
    pub rgba: Vec<u8>,
    /// Текстура для показа в окне.
    pub texture: egui::TextureHandle,
    pub model: String,
}

pub enum PreviewStatus {
    Idle,
    Loading { started: Instant },
    Error(ErrorView),
}

/// Состояние блока «Превью (Nano Banana)» для одной вкладки результата.
pub struct PreviewState {
    pub status: PreviewStatus,
    pub image: Option<PreviewImage>,
}

impl PreviewState {
    pub fn new() -> Self {
        Self {
            status: PreviewStatus::Idle,
            image: None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self.status, PreviewStatus::Loading { .. })
    }
}

impl Default for PreviewState {
    fn default() -> Self {
        Self::new()
    }
}

/// Короткое уведомление внизу окна («Настройки сохранены» и т.п.).
#[derive(Debug, Clone)]
pub struct Notice {
    pub text: String,
    pub is_error: bool,
    pub at: Instant,
}

pub struct AppState {
    /// Сохраняемые настройки (ключ, модель, история, ссылки).
    pub config: AppConfig,
    /// Где лежит файл настроек — только для показа в окне настроек.
    pub config_path: String,

    pub input: StreamInput,
    pub status: Status,
    pub result: Option<GenerationResult>,
    pub active_tab: usize,
    /// Блоки «Превью (Nano Banana)» — по одному на вкладку результата.
    pub previews: Vec<PreviewState>,

    /// Черновик списка «Мои игры»: `Some`, пока включён режим редактирования.
    pub games_editor: Option<Vec<String>>,

    /// Черновик настроек: `Some`, пока открыто модальное окно.
    pub settings_draft: Option<AppConfig>,
    pub show_api_key: bool,
    pub available_models: Vec<String>,
    pub available_image_models: Vec<String>,
    pub models_loading: bool,
    pub models_error: Option<String>,

    /// Какой блок только что скопирован (для надписи «Скопировано!»).
    pub copied: Option<(String, Instant)>,
    pub notice: Option<Notice>,
}

impl AppState {
    pub fn new(config: AppConfig, config_path: String) -> Self {
        let input = StreamInput {
            mode: config.mode,
            platforms: if config.selected_platforms.is_empty() {
                vec![Platform::YouTube]
            } else {
                config.selected_platforms.clone()
            },
            game: config.recent_games.first().cloned().unwrap_or_default(),
            video_idea: String::new(),
            content_type: config.last_content_type_for(config.mode),
            details: String::new(),
        };
        Self {
            config,
            config_path,
            input,
            status: Status::Idle,
            result: None,
            active_tab: 0,
            previews: Vec::new(),
            games_editor: None,
            settings_draft: None,
            show_api_key: false,
            available_models: Vec::new(),
            available_image_models: Vec::new(),
            models_loading: false,
            models_error: None,
            copied: None,
            notice: None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self.status, Status::Loading { .. })
    }
}

// ---------------------------------------------------------------------------
// Действия из UI
// ---------------------------------------------------------------------------

/// Всё, что интерфейс «просит» сделать. UI только создаёт эти действия,
/// а выполняет их `app.rs` (сеть, буфер обмена, сохранение на диск).
#[derive(Debug, Clone)]
pub enum UiAction {
    Generate,
    Copy {
        id: String,
        text: String,
    },
    OpenSettings,
    SaveSettings,
    CancelSettings,
    FetchModels,
    RemoveRecentGame(String),
    /// Добавить игру из поля ввода в «Мои игры».
    SaveCurrentGame,
    /// Сохранить отредактированный список «Мои игры» (из `games_editor`).
    SaveGamesList,
    /// Сохранить настройки на диск (например, после смены языка).
    PersistConfig,
    /// Переключить режим «Стрим» / «Видео».
    SetMode(ContentMode),
    /// Нарисовать (или перерисовать) превью Nano Banana для вкладки результата.
    GeneratePreview {
        tab: usize,
    },
    /// Сохранить картинку превью в файл (диалог выбора файла).
    SavePreview {
        tab: usize,
    },
    /// Скопировать картинку превью в буфер обмена.
    CopyPreview {
        tab: usize,
    },
}
