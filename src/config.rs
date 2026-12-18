//! Сохранение и загрузка настроек: API-ключ, модель, история и список «Мои игры», ссылки на соцсети.
//!
//! Файл лежит в папке пользователя (на Windows: `%APPDATA%\StreamTitleGenerator\config.json`),
//! а не рядом с `.exe`, поэтому ключ никогда не попадёт в git.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::models::{ContentMode, GAME_PRESETS, OutputLanguage, Platform};

const APP_DIR: &str = "StreamTitleGenerator";
const FILE_NAME: &str = "config.json";
const MAX_RECENT_GAMES: usize = 12;
const MAX_SAVED_GAMES: usize = 50;

/// Модель по умолчанию. Список моделей можно обновить из окна настроек.
pub const DEFAULT_MODEL: &str = "gemini-2.5-flash";

/// Модели, которые показываются в выпадающем списке до загрузки списка с сервера.
pub const MODEL_PRESETS: &[&str] = &[
    "gemini-2.5-flash",
    "gemini-2.5-flash-lite",
    "gemini-2.5-pro",
    "gemini-flash-latest",
    "gemini-3.8-flash",
    "gemini-3.5-flash-lite",
];

/// Ключ, название и подсказка для каждой соцсети (порядок — как в настройках).
pub const LINK_FIELDS: [(&str, &str, &str); 7] = [
    ("youtube", "YouTube", "https://youtube.com/@канал"),
    ("twitch", "Twitch", "https://twitch.tv/ник"),
    ("tiktok", "TikTok", "https://tiktok.com/@ник"),
    ("instagram", "Instagram", "https://instagram.com/ник"),
    ("telegram", "Telegram", "https://t.me/канал"),
    ("discord", "Discord", "https://discord.gg/код"),
    ("donate", "Донаты", "Boosty / DonationAlerts / …"),
];

/// Модель Nano Banana по умолчанию: основная быстрая модель генерации изображений Gemini.
pub const DEFAULT_IMAGE_MODEL: &str = "gemini-nano-banana-2.1";

/// Модели Nano Banana для выпадающего списка (id, подсказка). Любой другой id можно вписать вручную.
pub const IMAGE_MODEL_PRESETS: &[(&str, &str)] = &[
    (
        "gemini-nano-banana-2.1",
        "Nano Banana 2.1 — основная, быстрая",
    ),
    (
        "gemini-3.1-flash-lite-image",
        "Nano Banana 2 Lite — самая быстрая и дешёвая",
    ),
    (
        "gemini-nano-banana-3",
        "Nano Banana 3 — новейшая, только платный тариф",
    ),
    ("gemini-3.1-flash-image", "Nano Banana 2"),
    ("gemini-3-pro-image", "Nano Banana Pro — максимум качества"),
    ("gemini-2.5-flash-image", "Nano Banana — первая версия"),
];

pub fn image_model_note(id: &str) -> Option<&'static str> {
    IMAGE_MODEL_PRESETS
        .iter()
        .find(|(m, _)| *m == id)
        .map(|(_, note)| *note)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SocialLinks {
    pub youtube: String,
    pub twitch: String,
    pub tiktok: String,
    pub instagram: String,
    pub telegram: String,
    pub discord: String,
    pub donate: String,
    /// Ключи соцсетей, у которых снята галочка «добавлять в описание».
    pub hidden: Vec<String>,
}

impl SocialLinks {
    pub fn url(&self, key: &str) -> &str {
        match key {
            "youtube" => &self.youtube,
            "twitch" => &self.twitch,
            "tiktok" => &self.tiktok,
            "instagram" => &self.instagram,
            "telegram" => &self.telegram,
            "discord" => &self.discord,
            "donate" => &self.donate,
            _ => "",
        }
    }

    pub fn url_mut(&mut self, key: &str) -> Option<&mut String> {
        match key {
            "youtube" => Some(&mut self.youtube),
            "twitch" => Some(&mut self.twitch),
            "tiktok" => Some(&mut self.tiktok),
            "instagram" => Some(&mut self.instagram),
            "telegram" => Some(&mut self.telegram),
            "discord" => Some(&mut self.discord),
            "donate" => Some(&mut self.donate),
            _ => None,
        }
    }

    pub fn is_filled(&self, key: &str) -> bool {
        !self.url(key).trim().is_empty()
    }

    /// Стоит ли галочка «добавлять в описание».
    pub fn is_enabled(&self, key: &str) -> bool {
        !self.hidden.iter().any(|k| k == key)
    }

    pub fn set_enabled(&mut self, key: &str, enabled: bool) {
        self.hidden.retain(|k| k != key);
        if !enabled {
            self.hidden.push(key.to_string());
        }
    }

    /// Ссылки, которые пойдут в описание: заполненные и с галочкой.
    pub fn filled(&self) -> Vec<(String, String)> {
        LINK_FIELDS
            .iter()
            .filter(|(key, _, _)| self.is_filled(key) && self.is_enabled(key))
            .map(|(key, name, _)| (name.to_string(), self.url(key).trim().to_string()))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub api_key: String,
    pub model: String,
    /// Модель Nano Banana для картинки превью.
    pub image_model: String,
    /// Последний выбранный режим: «Стрим» или «Видео».
    pub mode: ContentMode,
    pub language: OutputLanguage,
    pub channel_name: String,
    pub links: SocialLinks,
    pub schedule: String,
    /// Галочка «добавлять расписание в описание».
    pub include_schedule: bool,
    pub recent_games: Vec<String>,
    /// «Мои игры» — список, который пользователь сам пополняет и редактирует.
    pub saved_games: Vec<String>,
    pub selected_platforms: Vec<Platform>,
    pub last_content_type: String,
    pub last_video_content_type: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            model: DEFAULT_MODEL.to_string(),
            image_model: DEFAULT_IMAGE_MODEL.to_string(),
            mode: ContentMode::Stream,
            language: OutputLanguage::Russian,
            channel_name: String::new(),
            links: SocialLinks::default(),
            schedule: String::new(),
            include_schedule: true,
            recent_games: Vec::new(),
            saved_games: GAME_PRESETS.iter().map(|g| g.to_string()).collect(),
            selected_platforms: vec![Platform::YouTube],
            last_content_type: String::new(),
            last_video_content_type: String::new(),
        }
    }
}

impl AppConfig {
    /// Полный путь к файлу настроек.
    pub fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join(APP_DIR).join(FILE_NAME))
    }

    pub fn path_display() -> String {
        Self::path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(папка настроек недоступна)".to_string())
    }

    /// Загружает настройки. Если файла нет или он повреждён — возвращает значения по умолчанию.
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        let mut cfg = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<AppConfig>(&text).ok())
            .unwrap_or_default();
        if cfg.model.trim().is_empty() {
            cfg.model = DEFAULT_MODEL.to_string();
        }
        if cfg.image_model.trim().is_empty() {
            cfg.image_model = DEFAULT_IMAGE_MODEL.to_string();
        }
        cfg
    }

    /// Сохраняет настройки атомарно (через временный файл), чтобы не повредить их при сбое.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("Не удалось определить папку настроек")?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)
                .map_err(|e| format!("Не удалось создать папку настроек: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|e| format!("Не удалось записать настройки: {e}"))?;
        fs::rename(&tmp, &path).map_err(|e| format!("Не удалось сохранить настройки: {e}"))?;
        Ok(())
    }

    /// Последний тип контента для режима (или первый пресет).
    pub fn last_content_type_for(&self, mode: ContentMode) -> String {
        let last = match mode {
            ContentMode::Stream => &self.last_content_type,
            ContentMode::Video => &self.last_video_content_type,
        };
        if last.trim().is_empty() {
            mode.content_types()[0].to_string()
        } else {
            last.clone()
        }
    }

    pub fn set_last_content_type(&mut self, mode: ContentMode, value: &str) {
        let value = value.trim().to_string();
        match mode {
            ContentMode::Stream => self.last_content_type = value,
            ContentMode::Video => self.last_video_content_type = value,
        }
    }

    /// Поднимает игру в начало истории (без дублей, без учёта регистра).
    pub fn remember_game(&mut self, game: &str) {
        let game = game.trim();
        if game.is_empty() {
            return;
        }
        let lower = game.to_lowercase();
        self.recent_games.retain(|g| g.to_lowercase() != lower);
        self.recent_games.insert(0, game.to_string());
        self.recent_games.truncate(MAX_RECENT_GAMES);
    }

    pub fn forget_game(&mut self, game: &str) {
        self.recent_games.retain(|g| g != game);
    }

    pub fn is_saved_game(&self, game: &str) -> bool {
        let lower = game.trim().to_lowercase();
        !lower.is_empty() && self.saved_games.iter().any(|g| g.to_lowercase() == lower)
    }

    /// Добавляет игру в «Мои игры». Возвращает `false`, если она там уже есть или пустая.
    pub fn save_game(&mut self, game: &str) -> bool {
        let game = game.trim();
        if game.is_empty() || self.is_saved_game(game) {
            return false;
        }
        self.saved_games.push(game.to_string());
        self.saved_games.truncate(MAX_SAVED_GAMES);
        true
    }

    /// Заменяет «Мои игры» отредактированным списком: без пустых строк и дублей.
    pub fn set_saved_games(&mut self, games: Vec<String>) {
        let mut out: Vec<String> = Vec::new();
        for g in games {
            let g = g.split_whitespace().collect::<Vec<_>>().join(" ");
            if !g.is_empty() && !out.iter().any(|x| x.to_lowercase() == g.to_lowercase()) {
                out.push(g);
            }
        }
        out.truncate(MAX_SAVED_GAMES);
        self.saved_games = out;
    }

    pub fn default_saved_games() -> Vec<String> {
        GAME_PRESETS.iter().map(|g| g.to_string()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_games_are_deduplicated_and_capped() {
        let mut cfg = AppConfig::default();
        for i in 0..20 {
            cfg.remember_game(&format!("Game {i}"));
        }
        cfg.remember_game("game 19");
        assert_eq!(cfg.recent_games.len(), MAX_RECENT_GAMES);
        assert_eq!(cfg.recent_games[0], "game 19");
        assert_eq!(
            cfg.recent_games
                .iter()
                .filter(|g| g.to_lowercase() == "game 19")
                .count(),
            1
        );
    }

    #[test]
    fn saved_games_add_edit_and_dedupe() {
        let mut cfg = AppConfig::default();
        assert!(cfg.is_saved_game("apex legends"));
        assert!(!cfg.save_game("  Apex Legends "));
        assert!(cfg.save_game("Marvel Rivals"));
        assert_eq!(cfg.saved_games.last().unwrap(), "Marvel Rivals");
        cfg.set_saved_games(vec![
            " Fortnite  Zero Build ".into(),
            "".into(),
            "fortnite zero build".into(),
            "Deadlock".into(),
        ]);
        assert_eq!(cfg.saved_games, vec!["Fortnite Zero Build", "Deadlock"]);
    }

    #[test]
    fn old_config_gets_default_saved_games() {
        let old: AppConfig = serde_json::from_str(r#"{"recent_games":["Fortnite"]}"#).unwrap();
        assert_eq!(old.saved_games, AppConfig::default_saved_games());
    }

    #[test]
    fn link_checkboxes_control_description_links() {
        let mut links = SocialLinks {
            instagram: "https://instagram.com/x".into(),
            telegram: "https://t.me/x".into(),
            ..Default::default()
        };
        assert_eq!(links.filled().len(), 2);
        links.set_enabled("telegram", false);
        assert_eq!(
            links.filled(),
            vec![(
                "Instagram".to_string(),
                "https://instagram.com/x".to_string()
            )]
        );
        links.set_enabled("telegram", true);
        assert_eq!(links.filled().len(), 2);
        // Пустое поле не попадает в описание даже с галочкой.
        assert!(links.is_enabled("discord") && !links.is_filled("discord"));
    }

    #[test]
    fn modes_keep_their_own_content_type() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.last_content_type_for(ContentMode::Video), "Челлендж");
        cfg.set_last_content_type(ContentMode::Video, " Обзор ");
        cfg.set_last_content_type(ContentMode::Stream, "Казуальная игра");
        assert_eq!(cfg.last_content_type_for(ContentMode::Video), "Обзор");
        assert_eq!(
            cfg.last_content_type_for(ContentMode::Stream),
            "Казуальная игра"
        );
        let old: AppConfig = serde_json::from_str(r#"{"api_key":"k"}"#).unwrap();
        assert_eq!(old.mode, ContentMode::Stream);
        assert_eq!(old.image_model, DEFAULT_IMAGE_MODEL);
        assert_eq!(
            image_model_note("gemini-nano-banana-3").map(|n| n.contains("платный")),
            Some(true)
        );
    }

    #[test]
    fn config_roundtrip_and_partial_json() {
        let cfg = AppConfig::default();
        let json = serde_json::to_string(&cfg).unwrap();
        assert_eq!(serde_json::from_str::<AppConfig>(&json).unwrap(), cfg);
        // Старый/частичный файл не должен ломать загрузку.
        let partial: AppConfig = serde_json::from_str(r#"{"api_key":"abc"}"#).unwrap();
        assert_eq!(partial.api_key, "abc");
        assert_eq!(partial.model, DEFAULT_MODEL);
    }
}
