//! Асинхронный клиент Google Gemini API (REST, `generativelanguage.googleapis.com`).
//!
//! Используется structured output: `responseMimeType = application/json` + `responseSchema`,
//! поэтому ответ модели сразу разбирается в [`GenerationResult`].

use std::fmt;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::models::{
    GenerationRequest, GenerationResult, MAX_HASHTAGS, Platform, PlatformContent, TagsBlock,
    youtube_tags_length,
};

const API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

// ---------------------------------------------------------------------------
// Ошибки
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum GeminiError {
    NoApiKey,
    BadModelName(String),
    /// Нет интернета / DNS / сервер недоступен.
    Network(String),
    Timeout,
    InvalidKey(String),
    /// Gemini API недоступен в регионе пользователя.
    Region(String),
    /// 429 — лимит запросов или квоты.
    RateLimit { message: String, retry_after: Option<String> },
    /// 404 — модель не найдена / недоступна.
    ModelUnavailable { model: String, message: String },
    /// 403 — доступ запрещён (ключ ограничен, API не включён и т.п.).
    Forbidden(String),
    /// Ответ заблокирован фильтрами безопасности.
    Blocked(String),
    /// Модель оборвала ответ (лимит токенов).
    Truncated,
    /// 5xx — проблемы на стороне Google.
    Server { code: u16, message: String },
    /// Ответ пришёл, но его не удалось разобрать.
    BadResponse(String),
    /// Любая другая ошибка API.
    Api { code: u16, message: String },
}

impl GeminiError {
    pub fn title(&self) -> &'static str {
        match self {
            GeminiError::NoApiKey => "Не указан API-ключ",
            GeminiError::BadModelName(_) => "Некорректное имя модели",
            GeminiError::Network(_) => "Нет подключения к интернету",
            GeminiError::Timeout => "Сервер слишком долго не отвечает",
            GeminiError::InvalidKey(_) => "Неверный API-ключ",
            GeminiError::Region(_) => "Gemini недоступен в вашем регионе",
            GeminiError::RateLimit { .. } => "Превышен лимит запросов (429)",
            GeminiError::ModelUnavailable { .. } => "Модель недоступна",
            GeminiError::Forbidden(_) => "Доступ запрещён (403)",
            GeminiError::Blocked(_) => "Ответ заблокирован фильтрами",
            GeminiError::Truncated => "Ответ обрезан",
            GeminiError::Server { .. } => "Сервер Gemini временно недоступен",
            GeminiError::BadResponse(_) => "Не удалось разобрать ответ модели",
            GeminiError::Api { .. } => "Ошибка Gemini API",
        }
    }

    pub fn message(&self) -> String {
        match self {
            GeminiError::NoApiKey => "Добавьте ключ Gemini API в настройках.".into(),
            GeminiError::BadModelName(m) => format!("«{m}» не похоже на имя модели."),
            GeminiError::Network(m) => m.clone(),
            GeminiError::Timeout => format!(
                "Ответа нет дольше {} секунд.",
                REQUEST_TIMEOUT.as_secs()
            ),
            GeminiError::InvalidKey(m)
            | GeminiError::Region(m)
            | GeminiError::Forbidden(m)
            | GeminiError::Blocked(m)
            | GeminiError::BadResponse(m) => m.clone(),
            GeminiError::RateLimit { message, retry_after } => match retry_after {
                Some(delay) => format!("{message}\nПовторить можно через {delay}."),
                None => message.clone(),
            },
            GeminiError::ModelUnavailable { model, message } => {
                format!("Модель «{model}»: {message}")
            }
            GeminiError::Truncated => {
                "Модель достигла лимита длины ответа и не закончила JSON.".into()
            }
            GeminiError::Server { code, message } | GeminiError::Api { code, message } => {
                format!("HTTP {code}: {message}")
            }
        }
    }

    pub fn hint(&self) -> &'static str {
        match self {
            GeminiError::NoApiKey => {
                "Ключ бесплатно создаётся в Google AI Studio: aistudio.google.com/apikey"
            }
            GeminiError::BadModelName(_) | GeminiError::ModelUnavailable { .. } => {
                "Откройте настройки → «Загрузить список моделей» и выберите доступную модель."
            }
            GeminiError::Network(_) => {
                "Проверьте интернет, VPN или прокси. Приложение использует системный прокси Windows."
            }
            GeminiError::Timeout => "Попробуйте ещё раз или выберите более быструю модель (Flash / Flash-Lite).",
            GeminiError::InvalidKey(_) => {
                "Скопируйте ключ из Google AI Studio заново — без пробелов и кавычек."
            }
            GeminiError::Region(_) => {
                "Google ограничивает Gemini API в некоторых странах. Помогает VPN/прокси в поддерживаемом регионе."
            }
            GeminiError::RateLimit { .. } => {
                "На бесплатном тарифе есть лимит запросов в минуту и в день. Подождите или смените модель."
            }
            GeminiError::Forbidden(_) => {
                "Проверьте, что ключ активен и для проекта включён Generative Language API."
            }
            GeminiError::Blocked(_) => "Переформулируйте детали стрима и попробуйте снова.",
            GeminiError::Truncated => "Сократите детали стрима или выберите меньше платформ за раз.",
            GeminiError::Server { .. } => "Модель перегружена. Повторите через минуту.",
            GeminiError::BadResponse(_) => "Повторите генерацию. Если не помогает — смените модель.",
            GeminiError::Api { .. } => "Проверьте настройки и повторите запрос.",
        }
    }

    /// Нужно ли предложить пользователю открыть настройки.
    pub fn concerns_settings(&self) -> bool {
        matches!(
            self,
            GeminiError::NoApiKey
                | GeminiError::BadModelName(_)
                | GeminiError::InvalidKey(_)
                | GeminiError::ModelUnavailable { .. }
                | GeminiError::Forbidden(_)
        )
    }
}

impl fmt::Display for GeminiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.title(), self.message())
    }
}

impl std::error::Error for GeminiError {}

// ---------------------------------------------------------------------------
// Клиент
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct GeminiClient {
    http: reqwest::Client,
}

impl GeminiClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .user_agent(concat!("stream-title-generator/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http }
    }

    /// Генерирует названия, описание, теги и промт превью для каждой выбранной платформы.
    pub async fn generate(
        &self,
        api_key: &str,
        model: &str,
        request: &GenerationRequest,
    ) -> Result<GenerationResult, GeminiError> {
        let api_key = api_key.trim();
        if api_key.is_empty() {
            return Err(GeminiError::NoApiKey);
        }
        let model = normalize_model(model)?;
        let url = format!("{API_BASE}/models/{model}:generateContent");

        let body = json!({
            "systemInstruction": { "parts": [{ "text": system_instruction() }] },
            "contents": [{ "role": "user", "parts": [{ "text": build_prompt(request) }] }],
            "generationConfig": {
                "responseMimeType": "application/json",
                "responseSchema": response_schema(&request.input.platforms),
            }
        });

        let response = self
            .http
            .post(&url)
            .header("x-goog-api-key", api_key)
            .json(&body)
            .send()
            .await
            .map_err(map_transport_error)?;

        let status = response.status();
        let text = response.text().await.map_err(map_transport_error)?;
        if !status.is_success() {
            return Err(map_api_error(status.as_u16(), &text, &model));
        }

        let parsed: GenerateResponse = serde_json::from_str(&text)
            .map_err(|e| GeminiError::BadResponse(format!("Неожиданный формат ответа: {e}")))?;
        let json_text = extract_text(&parsed)?;
        let mut result: GenerationResult = serde_json::from_str(strip_code_fence(&json_text))
            .map_err(|e| GeminiError::BadResponse(format!("Модель вернула некорректный JSON: {e}")))?;

        normalize_result(&mut result, &request.input.platforms, request.schedule.is_some());
        if result.platforms.is_empty() {
            return Err(GeminiError::BadResponse("Модель вернула пустой результат.".into()));
        }
        Ok(result)
    }

    /// Список моделей, которые поддерживают `generateContent` для этого ключа.
    pub async fn list_models(&self, api_key: &str) -> Result<Vec<String>, GeminiError> {
        let api_key = api_key.trim();
        if api_key.is_empty() {
            return Err(GeminiError::NoApiKey);
        }
        let mut names = Vec::new();
        let mut page_token: Option<String> = None;

        for _ in 0..5 {
            let mut request = self
                .http
                .get(format!("{API_BASE}/models"))
                .header("x-goog-api-key", api_key)
                .query(&[("pageSize", "1000")]);
            if let Some(token) = &page_token {
                request = request.query(&[("pageToken", token.as_str())]);
            }
            let response = request.send().await.map_err(map_transport_error)?;
            let status = response.status();
            let text = response.text().await.map_err(map_transport_error)?;
            if !status.is_success() {
                return Err(map_api_error(status.as_u16(), &text, "models"));
            }
            let page: ListModelsResponse = serde_json::from_str(&text)
                .map_err(|e| GeminiError::BadResponse(e.to_string()))?;

            for m in page.models {
                let supports_generate = m
                    .supported_generation_methods
                    .iter()
                    .any(|x| x == "generateContent");
                let name = m.name.trim_start_matches("models/").to_string();
                if supports_generate && is_text_model(&name) {
                    names.push(name);
                }
            }
            match page.next_page_token.filter(|t| !t.is_empty()) {
                Some(token) => page_token = Some(token),
                None => break,
            }
        }

        names.sort_by(|a, b| b.cmp(a));
        names.dedup();
        Ok(names)
    }
}

impl Default for GeminiClient {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Промт и схема ответа
// ---------------------------------------------------------------------------

fn system_instruction() -> &'static str {
    "You are a senior content strategist for gaming live streams and short-form gaming videos. \
     You write titles that make viewers click: specific, energetic and confident. \
     Never use self-deprecating humor, never mock the streamer or their skill, no fake drama, \
     no clickbait lies, no ALL-CAPS for whole titles (one or two emphasized words are fine). \
     Follow the rules of each platform exactly. Return only JSON that matches the provided schema."
}

fn build_prompt(req: &GenerationRequest) -> String {
    let input = &req.input;
    let lang = req.language.prompt_name();
    let russian = matches!(req.language, crate::models::OutputLanguage::Russian);

    let mut p = String::new();
    p.push_str("Create stream packaging for the following stream.\n\n");
    p.push_str(&format!("Game: {}\n", input.game.trim()));
    if !input.content_type.trim().is_empty() {
        p.push_str(&format!("Content type / mood: {}\n", input.content_type.trim()));
    }
    if !input.details.trim().is_empty() {
        p.push_str(&format!("Key details and highlights: {}\n", input.details.trim()));
    }
    if !req.channel_name.trim().is_empty() {
        p.push_str(&format!("Channel / streamer name: {}\n", req.channel_name.trim()));
    }

    p.push_str(&format!(
        "\nLanguage: write titles, descriptions and tags in {lang}. \
         The thumbnail_prompt must always be in English.\n"
    ));

    if req.links.is_empty() {
        p.push_str(
            "\nLinks: none. Do not add a links or socials block to descriptions at all.\n",
        );
    } else {
        p.push_str("\nLinks to put into descriptions (use exactly these URLs and only these):\n");
        for (name, url) in &req.links {
            p.push_str(&format!("- {name}: {url}\n"));
        }
    }
    p.push_str(
        "Never invent links and never mention socials that are not listed above \
         (no placeholders like [LINK] for missing socials).\n",
    );
    let schedule_ph = if russian {
        "[РАСПИСАНИЕ СТРИМОВ]"
    } else {
        "[STREAM SCHEDULE]"
    };
    match req.schedule.as_deref().map(str::trim) {
        None => p.push_str("Stream schedule: do not mention any schedule in descriptions.\n"),
        Some("") => p.push_str(&format!(
            "Stream schedule: not provided — insert the placeholder {schedule_ph}.\n"
        )),
        Some(text) => p.push_str(&format!("Stream schedule: {text}\n")),
    }

    p.push_str("\nPlatforms (return exactly one object per platform, in this order):\n");
    for platform in &input.platforms {
        p.push_str(&format!(
            "- {}: {} Thumbnail aspect ratio {}.\n",
            platform.label(),
            platform.prompt_rules(),
            platform.aspect_ratio()
        ));
    }

    p.push_str(
        "\nFor every platform return:\n\
         - titles: exactly 5 different title options (different angles: result/goal, emotion, curiosity, challenge, community).\n\
         - description: ready to paste, with line breaks.\n\
         - tags.items: tags without '#', most important first; tags.comma_line: the same tags joined with \", \"; \
           tags.hashtag_line: the 10-15 most important tags as hashtags without spaces inside a tag, separated by single spaces.\n\
         - thumbnail_prompt: one detailed English prompt for Midjourney / Flux / Imagen: subject, action, \
           composition, lighting, color palette, mood, camera angle, style. Bold readable composition with empty space \
           for a title, but do NOT render any text, letters or logos in the image. End with the aspect ratio.\n",
    );
    p
}

fn response_schema(platforms: &[Platform]) -> Value {
    let names: Vec<&str> = platforms.iter().map(|p| p.label()).collect();
    let count = names.len().max(1);
    json!({
        "type": "OBJECT",
        "properties": {
            "platforms": {
                "type": "ARRAY",
                "minItems": count,
                "maxItems": count,
                "items": {
                    "type": "OBJECT",
                    "properties": {
                        "platform": { "type": "STRING", "enum": names },
                        "titles": {
                            "type": "ARRAY",
                            "minItems": 3,
                            "maxItems": 5,
                            "items": { "type": "STRING" }
                        },
                        "description": { "type": "STRING" },
                        "tags": {
                            "type": "OBJECT",
                            "properties": {
                                "items": { "type": "ARRAY", "items": { "type": "STRING" } },
                                "comma_line": { "type": "STRING" },
                                "hashtag_line": { "type": "STRING" }
                            },
                            "required": ["items", "comma_line", "hashtag_line"],
                            "propertyOrdering": ["items", "comma_line", "hashtag_line"]
                        },
                        "thumbnail_prompt": { "type": "STRING" }
                    },
                    "required": ["platform", "titles", "description", "tags", "thumbnail_prompt"],
                    "propertyOrdering": ["platform", "titles", "description", "tags", "thumbnail_prompt"]
                }
            }
        },
        "required": ["platforms"]
    })
}

// ---------------------------------------------------------------------------
// Разбор ответа
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GenerateResponse {
    #[serde(default)]
    candidates: Vec<Candidate>,
    prompt_feedback: Option<PromptFeedback>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    content: Option<Content>,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct Content {
    #[serde(default)]
    parts: Vec<Part>,
}

#[derive(Deserialize)]
struct Part {
    text: Option<String>,
    #[serde(default)]
    thought: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PromptFeedback {
    block_reason: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListModelsResponse {
    #[serde(default)]
    models: Vec<ModelInfo>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelInfo {
    name: String,
    #[serde(default)]
    supported_generation_methods: Vec<String>,
}

fn extract_text(resp: &GenerateResponse) -> Result<String, GeminiError> {
    if let Some(reason) = resp
        .prompt_feedback
        .as_ref()
        .and_then(|f| f.block_reason.clone())
    {
        return Err(GeminiError::Blocked(format!("Запрос отклонён: {reason}")));
    }
    let candidate = resp
        .candidates
        .first()
        .ok_or_else(|| GeminiError::BadResponse("В ответе нет вариантов (candidates).".into()))?;

    let text: String = candidate
        .content
        .as_ref()
        .map(|c| {
            c.parts
                .iter()
                .filter(|p| !p.thought)
                .filter_map(|p| p.text.as_deref())
                .collect()
        })
        .unwrap_or_default();

    match candidate.finish_reason.as_deref() {
        Some("SAFETY") | Some("PROHIBITED_CONTENT") | Some("BLOCKLIST") | Some("SPII") => {
            return Err(GeminiError::Blocked(format!(
                "Причина: {}",
                candidate.finish_reason.as_deref().unwrap_or_default()
            )));
        }
        Some("MAX_TOKENS") if serde_json::from_str::<Value>(strip_code_fence(&text)).is_err() => {
            return Err(GeminiError::Truncated);
        }
        _ => {}
    }

    if text.trim().is_empty() {
        return Err(GeminiError::BadResponse("Модель вернула пустой ответ.".into()));
    }
    Ok(text)
}

/// На случай, если модель всё же обернёт JSON в ```json ... ```.
fn strip_code_fence(text: &str) -> &str {
    let t = text.trim();
    let Some(rest) = t.strip_prefix("```") else {
        return t;
    };
    let rest = rest.strip_prefix("json").unwrap_or(rest);
    rest.strip_suffix("```").unwrap_or(rest).trim()
}

/// Чистит результат: убирает пустые строки, достраивает строки тегов, упорядочивает платформы.
fn normalize_result(result: &mut GenerationResult, requested: &[Platform], keep_schedule: bool) {
    for item in &mut result.platforms {
        item.platform = item.platform.trim().to_string();
        item.titles = item
            .titles
            .iter()
            .map(|t| t.trim().trim_matches('"').trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        item.description = clean_description(&item.description, keep_schedule);
        item.thumbnail_prompt = item.thumbnail_prompt.trim().to_string();
        normalize_tags(&mut item.tags, Platform::from_label(&item.platform));
    }
    result
        .platforms
        .retain(|p| !p.titles.is_empty() || !p.description.is_empty());

    let order = |p: &PlatformContent| {
        Platform::from_label(&p.platform)
            .and_then(|pl| requested.iter().position(|r| *r == pl))
            .unwrap_or(usize::MAX)
    };
    result.platforms.sort_by_key(order);
}

/// Убирает из описания строки с плейсхолдерами ссылок (`[ССЫЛКА: …]`, `[LINK: …]`)
/// — соцсети без заполненной ссылки в описание не попадают — и лишние пустые строки.
/// Если расписание выключено галочкой, убирает и плейсхолдер расписания.
fn clean_description(text: &str, keep_schedule: bool) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines() {
        let upper = line.to_uppercase();
        if upper.contains("[ССЫЛКА") || upper.contains("[LINK") {
            continue;
        }
        if !keep_schedule && (upper.contains("[РАСПИСАНИЕ") || upper.contains("[STREAM SCHEDULE")) {
            continue;
        }
        let blank = line.trim().is_empty();
        if blank && out.last().is_none_or(|l| l.trim().is_empty()) {
            continue;
        }
        out.push(line.trim_end());
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    out.join("\n")
}

fn normalize_tags(tags: &mut TagsBlock, platform: Option<Platform>) {
    let mut seen = Vec::<String>::new();
    let mut items = Vec::new();
    for raw in &tags.items {
        let mut tag = raw.trim().trim_start_matches('#').trim().to_string();
        if platform == Some(Platform::Twitch) {
            // Twitch: только буквы и цифры, без пробелов, до 25 символов.
            tag = to_hashtag(&tag);
            if tag.chars().count() > 25 {
                continue;
            }
        }
        let key = tag.to_lowercase();
        if !tag.is_empty() && !seen.contains(&key) {
            seen.push(key);
            items.push(tag);
        }
    }
    if let Some(max) = platform.and_then(Platform::max_tags) {
        items.truncate(max);
    }
    // YouTube: срезаем наименее важные теги с конца, пока не влезем в бюджет символов.
    if let Some(budget) = platform.and_then(Platform::tags_char_budget) {
        while items.len() > 1 && youtube_tags_length(&items) > budget {
            items.pop();
        }
    }
    tags.items = items;
    // Строку через запятую всегда собираем сами — она гарантированно совпадает со списком.
    tags.comma_line = tags.items.join(", ");

    let mut hashtags: Vec<String> = tags
        .hashtag_line
        .split_whitespace()
        .map(|h| format!("#{}", h.trim_start_matches('#')))
        .filter(|h| h.len() > 1)
        .collect();
    if hashtags.is_empty() {
        hashtags = tags.items.iter().map(|t| format!("#{}", to_hashtag(t))).collect();
    }
    hashtags.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
    hashtags.truncate(MAX_HASHTAGS);
    tags.hashtag_line = hashtags.join(" ");
}

/// «apex legends ranked» → «ApexLegendsRanked».
fn to_hashtag(tag: &str) -> String {
    tag.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

fn normalize_model(model: &str) -> Result<String, GeminiError> {
    let m = model.trim().trim_start_matches("models/").to_string();
    let valid = !m.is_empty()
        && m
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'));
    if valid {
        Ok(m)
    } else {
        Err(GeminiError::BadModelName(model.trim().to_string()))
    }
}

fn is_text_model(name: &str) -> bool {
    const EXCLUDE: &[&str] = &[
        "embedding", "tts", "image", "audio", "live", "robotics", "computer-use", "aqa", "veo",
        "imagen", "transcribe",
    ];
    name.contains("gemini") && !EXCLUDE.iter().any(|x| name.contains(x))
}

// ---------------------------------------------------------------------------
// Ошибки сети и API
// ---------------------------------------------------------------------------

fn map_transport_error(e: reqwest::Error) -> GeminiError {
    if e.is_timeout() {
        GeminiError::Timeout
    } else if e.is_connect() {
        GeminiError::Network(
            "Не удалось подключиться к generativelanguage.googleapis.com.".to_string(),
        )
    } else {
        GeminiError::Network(format!("Сетевая ошибка: {e}"))
    }
}

#[derive(Deserialize, Default)]
struct ApiErrorEnvelope {
    #[serde(default)]
    error: ApiErrorBody,
}

#[derive(Deserialize, Default)]
struct ApiErrorBody {
    #[serde(default)]
    message: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    details: Vec<Value>,
}

fn map_api_error(code: u16, body: &str, model: &str) -> GeminiError {
    let envelope: ApiErrorEnvelope = serde_json::from_str(body).unwrap_or_default();
    let err = envelope.error;
    let message = if err.message.trim().is_empty() {
        body.chars().take(300).collect::<String>()
    } else {
        err.message.trim().to_string()
    };
    let lower = message.to_lowercase();
    let reason = err
        .details
        .iter()
        .find_map(|d| d.get("reason").and_then(Value::as_str))
        .unwrap_or_default()
        .to_string();

    if lower.contains("location is not supported") || lower.contains("not available in your country")
    {
        return GeminiError::Region(message);
    }
    if reason == "API_KEY_INVALID"
        || lower.contains("api key not valid")
        || lower.contains("api key expired")
        || (code == 400 && lower.contains("api key"))
    {
        return GeminiError::InvalidKey(message);
    }
    match code {
        429 => {
            let retry_after = err.details.iter().find_map(|d| {
                d.get("retryDelay")
                    .and_then(Value::as_str)
                    .map(|s| s.replace('s', " сек."))
            });
            GeminiError::RateLimit { message, retry_after }
        }
        404 => GeminiError::ModelUnavailable { model: model.to_string(), message },
        403 => GeminiError::Forbidden(message),
        500..=599 => GeminiError::Server { code, message },
        _ if err.status == "NOT_FOUND" => {
            GeminiError::ModelUnavailable { model: model.to_string(), message }
        }
        _ => GeminiError::Api { code, message },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{OutputLanguage, StreamInput};

    #[test]
    fn hashtags_are_built_from_items() {
        let mut tags = TagsBlock {
            items: vec!["apex legends".into(), "#ranked".into(), "Ranked".into(), "".into()],
            ..Default::default()
        };
        normalize_tags(&mut tags, None);
        assert_eq!(tags.items, vec!["apex legends", "ranked"]);
        assert_eq!(tags.comma_line, "apex legends, ranked");
        assert_eq!(tags.hashtag_line, "#ApexLegends #Ranked");
    }

    #[test]
    fn youtube_tags_are_trimmed_close_to_limit() {
        use crate::models::YOUTUBE_TAGS_TARGET;
        let items: Vec<String> = (0..60).map(|i| format!("fortnite тег номер {i}")).collect();
        let mut tags = TagsBlock { items, ..Default::default() };
        normalize_tags(&mut tags, Some(Platform::YouTube));
        let len = youtube_tags_length(&tags.items);
        assert!(len <= YOUTUBE_TAGS_TARGET, "len = {len}");
        assert!(len > YOUTUBE_TAGS_TARGET - 30, "too short: {len}");
        assert_eq!(tags.items[0], "fortnite тег номер 0", "most important tags stay");
        assert!(tags.hashtag_line.split(' ').count() <= MAX_HASHTAGS);
    }

    #[test]
    fn twitch_tags_follow_platform_rules() {
        let items: Vec<String> = (0..14).map(|i| format!("apex ranked {i}")).collect();
        let mut tags = TagsBlock { items, ..Default::default() };
        normalize_tags(&mut tags, Some(Platform::Twitch));
        assert_eq!(tags.items.len(), 10);
        assert_eq!(tags.items[0], "ApexRanked0");
    }

    #[test]
    fn missing_link_placeholders_are_removed() {
        let text = "Хук\n\nInstagram: https://instagram.com/x\nTelegram: [ССЫЛКА: Telegram]\nDiscord: [ссылка: Discord]\n\n\n[РАСПИСАНИЕ СТРИМОВ]\n\n#Fortnite\n";
        assert_eq!(
            clean_description(text, true),
            "Хук\n\nInstagram: https://instagram.com/x\n\n[РАСПИСАНИЕ СТРИМОВ]\n\n#Fortnite"
        );
        assert_eq!(
            clean_description(text, false),
            "Хук\n\nInstagram: https://instagram.com/x\n\n#Fortnite"
        );
    }

    #[test]
    fn parses_structured_response() {
        let body = r#"{"candidates":[{"content":{"parts":[{"text":"{\"platforms\":[{\"platform\":\"Twitch\",\"titles\":[\"A\",\" B \"],\"description\":\"d\",\"tags\":{\"items\":[\"x\"],\"comma_line\":\"\",\"hashtag_line\":\"\"},\"thumbnail_prompt\":\"p\"},{\"platform\":\"YouTube\",\"titles\":[\"C\"],\"description\":\"d\",\"tags\":{\"items\":[],\"comma_line\":\"\",\"hashtag_line\":\"\"},\"thumbnail_prompt\":\"p\"}]}"}]},"finishReason":"STOP"}]}"#;
        let parsed: GenerateResponse = serde_json::from_str(body).unwrap();
        let text = extract_text(&parsed).unwrap();
        let mut result: GenerationResult = serde_json::from_str(&text).unwrap();
        normalize_result(&mut result, &[Platform::YouTube, Platform::Twitch], true);
        assert_eq!(result.platforms[0].platform, "YouTube");
        assert_eq!(result.platforms[1].titles, vec!["A", "B"]);
        assert_eq!(result.platforms[1].tags.hashtag_line, "#X");
    }

    #[test]
    fn maps_common_api_errors() {
        let invalid = r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID"}]}}"#;
        assert!(matches!(map_api_error(400, invalid, "m"), GeminiError::InvalidKey(_)));

        let region = r#"{"error":{"code":400,"message":"User location is not supported for the API use.","status":"FAILED_PRECONDITION"}}"#;
        assert!(matches!(map_api_error(400, region, "m"), GeminiError::Region(_)));

        let quota = r#"{"error":{"code":429,"message":"Quota exceeded","status":"RESOURCE_EXHAUSTED","details":[{"@type":"type.googleapis.com/google.rpc.RetryInfo","retryDelay":"37s"}]}}"#;
        match map_api_error(429, quota, "m") {
            GeminiError::RateLimit { retry_after, .. } => {
                assert_eq!(retry_after.as_deref(), Some("37 сек."))
            }
            other => panic!("unexpected: {other:?}"),
        }

        assert!(matches!(
            map_api_error(404, "{}", "gemini-x"),
            GeminiError::ModelUnavailable { .. }
        ));
        assert!(matches!(map_api_error(503, "oops", "m"), GeminiError::Server { .. }));
    }

    #[test]
    fn model_names_are_validated() {
        assert_eq!(normalize_model(" models/gemini-2.5-flash ").unwrap(), "gemini-2.5-flash");
        assert!(normalize_model("gemini/../x").is_err());
        assert!(normalize_model("").is_err());
    }

    #[test]
    fn prompt_and_schema_cover_selected_platforms() {
        let req = GenerationRequest {
            input: StreamInput {
                platforms: vec![Platform::YouTube, Platform::TikTok],
                game: "Apex Legends".into(),
                content_type: "Рейтинговый гринд".into(),
                details: String::new(),
            },
            language: OutputLanguage::Russian,
            channel_name: String::new(),
            links: vec![],
            schedule: Some(String::new()),
        };
        let prompt = build_prompt(&req);
        assert!(prompt.contains("Apex Legends") && prompt.contains("TikTok"));
        assert!(prompt.contains("[РАСПИСАНИЕ СТРИМОВ]"));
        let no_schedule = GenerationRequest { schedule: None, ..req.clone() };
        assert!(!build_prompt(&no_schedule).contains("[РАСПИСАНИЕ СТРИМОВ]"));
        let schema = response_schema(&req.input.platforms);
        assert_eq!(schema["properties"]["platforms"]["maxItems"], 2);
    }
}
