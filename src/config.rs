//! Сохранение и загрузка настроек: API-ключ, модель, история игр, ссылки на соцсети.
//!
//! Файл лежит в папке пользователя (на Windows: `%APPDATA%\StreamTitleGenerator\config.json`),
//! а не рядом с `.exe`, поэтому ключ никогда не попадёт в git.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::models::{OutputLanguage, Platform};

const APP_DIR: &str = "StreamTitleGenerator";
const FILE_NAME: &str = "config.json";
const MAX_RECENT_GAMES: usize = 12;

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
}

impl SocialLinks {
    /// Пары (название, ссылка) — и заполненные, и пустые.
    pub fn labeled(&self) -> Vec<(&'static str, &str)> {
        vec![
            ("YouTube", self.youtube.as_str()),
            ("Twitch", self.twitch.as_str()),
            ("TikTok", self.tiktok.as_str()),
            ("Instagram", self.instagram.as_str()),
            ("Telegram", self.telegram.as_str()),
            ("Discord", self.discord.as_str()),
            ("Донаты / поддержка", self.donate.as_str()),
        ]
    }

    /// Только заполненные ссылки — уходят в промт.
    pub fn filled(&self) -> Vec<(String, String)> {
        self.labeled()
            .into_iter()
            .filter(|(_, url)| !url.trim().is_empty())
            .map(|(name, url)| (name.to_string(), url.trim().to_string()))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub api_key: String,
    pub model: String,
    pub language: OutputLanguage,
    pub channel_name: String,
    pub links: SocialLinks,
    pub schedule: String,
    pub recent_games: Vec<String>,
    pub selected_platforms: Vec<Platform>,
    pub last_content_type: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            model: DEFAULT_MODEL.to_string(),
            language: OutputLanguage::Russian,
            channel_name: String::new(),
            links: SocialLinks::default(),
            schedule: String::new(),
            recent_games: Vec::new(),
            selected_platforms: vec![Platform::YouTube],
            last_content_type: String::new(),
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
        cfg
    }

    /// Сохраняет настройки атомарно (через временный файл), чтобы не повредить их при сбое.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("Не удалось определить папку настроек")?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("Не удалось создать папку настроек: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|e| format!("Не удалось записать настройки: {e}"))?;
        fs::rename(&tmp, &path).map_err(|e| format!("Не удалось сохранить настройки: {e}"))?;
        Ok(())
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
            cfg.recent_games.iter().filter(|g| g.to_lowercase() == "game 19").count(),
            1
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
