// Клиент Google Gemini API (REST, generativelanguage.googleapis.com).
// Structured output: responseMimeType = application/json + responseSchema.
// Логика та же, что в десктопной версии (src/gemini.rs).

import {
  LANGUAGES,
  MAX_HASHTAGS,
  charCount,
  platformById,
  platformByLabel,
  youtubeTagsLength,
} from './models.js';

const API_BASE = 'https://generativelanguage.googleapis.com/v1beta';
export const REQUEST_TIMEOUT_SECS = 120;

// ---------------------------------------------------------------------------
// Ошибки
// ---------------------------------------------------------------------------

export class GeminiError extends Error {
  constructor(kind, message = '', extra = {}) {
    super(message);
    this.kind = kind;
    Object.assign(this, extra);
  }
}

const ERROR_TEXT = {
  no_key: ['Не указан API-ключ', 'Ключ бесплатно создаётся в Google AI Studio: aistudio.google.com/apikey'],
  bad_model: ['Некорректное имя модели', 'Откройте настройки → «Загрузить список» и выберите доступную модель.'],
  network: ['Нет подключения к интернету', 'Проверьте интернет, VPN или прокси.'],
  timeout: ['Сервер слишком долго не отвечает', 'Попробуйте ещё раз или выберите более быструю модель (Flash / Flash-Lite).'],
  invalid_key: ['Неверный API-ключ', 'Скопируйте ключ из Google AI Studio заново — без пробелов и кавычек.'],
  region: ['Gemini недоступен в вашем регионе', 'Google ограничивает Gemini API в некоторых странах. Помогает VPN в поддерживаемом регионе.'],
  rate_limit: ['Превышен лимит запросов (429)', 'На бесплатном тарифе есть лимит запросов в минуту и в день. Подождите или смените модель.'],
  model_unavailable: ['Модель недоступна', 'Откройте настройки → «Загрузить список» и выберите доступную модель.'],
  forbidden: ['Доступ запрещён (403)', 'Проверьте, что ключ активен и для проекта включён Generative Language API.'],
  blocked: ['Ответ заблокирован фильтрами', 'Переформулируйте детали стрима и попробуйте снова.'],
  truncated: ['Ответ обрезан', 'Сократите детали стрима или выберите меньше платформ за раз.'],
  server: ['Сервер Gemini временно недоступен', 'Модель перегружена. Повторите через минуту.'],
  bad_response: ['Не удалось разобрать ответ модели', 'Повторите генерацию. Если не помогает — смените модель.'],
  api: ['Ошибка Gemini API', 'Проверьте настройки и повторите запрос.'],
};

const SETTINGS_KINDS = new Set(['no_key', 'bad_model', 'invalid_key', 'model_unavailable', 'forbidden']);

/** Ошибка в виде, готовом к показу. */
export function errorView(err) {
  const kind = err instanceof GeminiError ? err.kind : 'api';
  const [title, hint] = ERROR_TEXT[kind] || ERROR_TEXT.api;
  let message = err?.message || '';
  if (kind === 'no_key') message = 'Добавьте ключ Gemini API в настройках.';
  if (kind === 'timeout') message = `Ответа нет дольше ${REQUEST_TIMEOUT_SECS} секунд.`;
  if (kind === 'truncated') message = 'Модель достигла лимита длины ответа и не закончила JSON.';
  if (kind === 'rate_limit' && err.retryAfter) message += `\nПовторить можно через ${err.retryAfter}.`;
  if (kind === 'model_unavailable') message = `Модель «${err.model}»: ${message}`;
  if ((kind === 'server' || kind === 'api') && err.code) message = `HTTP ${err.code}: ${message}`;
  return { title, message, hint, offerSettings: SETTINGS_KINDS.has(kind) };
}

// ---------------------------------------------------------------------------
// Промт и схема ответа
// ---------------------------------------------------------------------------

export function systemInstruction() {
  return (
    'You are a senior content strategist for gaming live streams and short-form gaming videos. ' +
    'You write titles that make viewers click: specific, energetic and confident. ' +
    'Never use self-deprecating humor, never mock the streamer or their skill, no fake drama, ' +
    'no clickbait lies, no ALL-CAPS for whole titles (one or two emphasized words are fine). ' +
    'Follow the rules of each platform exactly. Return only JSON that matches the provided schema.'
  );
}

/**
 * req = { platforms: [id], game, contentType, details, language: 'ru'|'en',
 *         channelName, links: [[name, url]], schedule: string | null }
 * schedule === null — расписание не ставить; '' — плейсхолдер.
 */
export function buildPrompt(req) {
  const lang = (LANGUAGES.find((l) => l.id === req.language) || LANGUAGES[0]).prompt;
  const russian = req.language !== 'en';
  let p = 'Create stream packaging for the following stream.\n\n';
  p += `Game: ${req.game.trim()}\n`;
  if (req.contentType?.trim()) p += `Content type / mood: ${req.contentType.trim()}\n`;
  if (req.details?.trim()) p += `Key details and highlights: ${req.details.trim()}\n`;
  if (req.channelName?.trim()) p += `Channel / streamer name: ${req.channelName.trim()}\n`;

  p += `\nLanguage: write titles, descriptions and tags in ${lang}. The thumbnail_prompt must always be in English.\n`;

  if (!req.links.length) {
    p += '\nLinks: none. Do not add a links or socials block to descriptions at all.\n';
  } else {
    p += '\nLinks to put into descriptions (use exactly these URLs and only these):\n';
    for (const [name, url] of req.links) p += `- ${name}: ${url}\n`;
  }
  p +=
    'Never invent links and never mention socials that are not listed above ' +
    '(no placeholders like [LINK] for missing socials).\n';

  const schedulePh = russian ? '[РАСПИСАНИЕ СТРИМОВ]' : '[STREAM SCHEDULE]';
  if (req.schedule === null || req.schedule === undefined) {
    p += 'Stream schedule: do not mention any schedule in descriptions.\n';
  } else if (!req.schedule.trim()) {
    p += `Stream schedule: not provided — insert the placeholder ${schedulePh}.\n`;
  } else {
    p += `Stream schedule: ${req.schedule.trim()}\n`;
  }

  p += '\nPlatforms (return exactly one object per platform, in this order):\n';
  for (const id of req.platforms) {
    const pl = platformById(id);
    p += `- ${pl.label}: ${pl.rules} Thumbnail aspect ratio ${pl.aspect}.\n`;
  }

  p +=
    '\nFor every platform return:\n' +
    '- titles: exactly 5 different title options (different angles: result/goal, emotion, curiosity, challenge, community).\n' +
    '- description: ready to paste, with line breaks.\n' +
    "- tags.items: tags without '#', most important first; tags.comma_line: the same tags joined with \", \"; " +
    'tags.hashtag_line: the 10-15 most important tags as hashtags without spaces inside a tag, separated by single spaces.\n' +
    '- thumbnail_prompt: one detailed English prompt for Midjourney / Flux / Imagen: subject, action, ' +
    'composition, lighting, color palette, mood, camera angle, style. Bold readable composition with empty space ' +
    'for a title, but do NOT render any text, letters or logos in the image. End with the aspect ratio.\n';
  return p;
}

export function responseSchema(platformIds) {
  const names = platformIds.map((id) => platformById(id).label);
  const count = Math.max(names.length, 1);
  return {
    type: 'OBJECT',
    properties: {
      platforms: {
        type: 'ARRAY',
        minItems: count,
        maxItems: count,
        items: {
          type: 'OBJECT',
          properties: {
            platform: { type: 'STRING', enum: names },
            titles: { type: 'ARRAY', minItems: 3, maxItems: 5, items: { type: 'STRING' } },
            description: { type: 'STRING' },
            tags: {
              type: 'OBJECT',
              properties: {
                items: { type: 'ARRAY', items: { type: 'STRING' } },
                comma_line: { type: 'STRING' },
                hashtag_line: { type: 'STRING' },
              },
              required: ['items', 'comma_line', 'hashtag_line'],
              propertyOrdering: ['items', 'comma_line', 'hashtag_line'],
            },
            thumbnail_prompt: { type: 'STRING' },
          },
          required: ['platform', 'titles', 'description', 'tags', 'thumbnail_prompt'],
          propertyOrdering: ['platform', 'titles', 'description', 'tags', 'thumbnail_prompt'],
        },
      },
    },
    required: ['platforms'],
  };
}

// ---------------------------------------------------------------------------
// Разбор и нормализация ответа
// ---------------------------------------------------------------------------

export function stripCodeFence(text) {
  let t = String(text || '').trim();
  if (!t.startsWith('```')) return t;
  t = t.slice(3);
  if (t.startsWith('json')) t = t.slice(4);
  if (t.endsWith('```')) t = t.slice(0, -3);
  return t.trim();
}

export function extractText(resp) {
  const reason = resp?.promptFeedback?.blockReason;
  if (reason) throw new GeminiError('blocked', `Запрос отклонён: ${reason}`);
  const candidate = (resp?.candidates || [])[0];
  if (!candidate) throw new GeminiError('bad_response', 'В ответе нет вариантов (candidates).');
  const text = (candidate.content?.parts || [])
    .filter((p) => !p.thought)
    .map((p) => p.text || '')
    .join('');
  const finish = candidate.finishReason;
  if (['SAFETY', 'PROHIBITED_CONTENT', 'BLOCKLIST', 'SPII'].includes(finish)) {
    throw new GeminiError('blocked', `Причина: ${finish}`);
  }
  if (finish === 'MAX_TOKENS') {
    try {
      JSON.parse(stripCodeFence(text));
    } catch {
      throw new GeminiError('truncated');
    }
  }
  if (!text.trim()) throw new GeminiError('bad_response', 'Модель вернула пустой ответ.');
  return text;
}

/** Убирает строки-плейсхолдеры ссылок, (опционально) расписания и лишние пустые строки. */
export function cleanDescription(text, keepSchedule) {
  const out = [];
  for (const line of String(text || '').split('\n')) {
    const upper = line.toUpperCase();
    if (upper.includes('[ССЫЛКА') || upper.includes('[LINK')) continue;
    if (!keepSchedule && (upper.includes('[РАСПИСАНИЕ') || upper.includes('[STREAM SCHEDULE'))) continue;
    const blank = line.trim() === '';
    if (blank && (out.length === 0 || out[out.length - 1].trim() === '')) continue;
    out.push(line.replace(/\s+$/, ''));
  }
  while (out.length && out[out.length - 1].trim() === '') out.pop();
  return out.join('\n');
}

/** «apex legends ranked» → «ApexLegendsRanked». */
export function toHashtag(tag) {
  return String(tag || '')
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .map((w) => {
      const [first, ...rest] = [...w];
      return first.toUpperCase() + rest.join('');
    })
    .join('');
}

export function normalizeTags(tags, platform) {
  const seen = new Set();
  let items = [];
  for (const raw of tags.items || []) {
    let tag = String(raw || '').trim().replace(/^#+/, '').trim();
    if (platform?.id === 'twitch') {
      tag = toHashtag(tag);
      if (charCount(tag) > 25) continue;
    }
    const key = tag.toLowerCase();
    if (tag && !seen.has(key)) {
      seen.add(key);
      items.push(tag);
    }
  }
  if (platform?.maxTags) items = items.slice(0, platform.maxTags);
  if (platform?.tagsBudget) {
    while (items.length > 1 && youtubeTagsLength(items) > platform.tagsBudget) items.pop();
  }
  tags.items = items;
  tags.comma_line = items.join(', ');

  let hashtags = String(tags.hashtag_line || '')
    .split(/\s+/)
    .map((h) => '#' + h.replace(/^#+/, ''))
    .filter((h) => h.length > 1);
  if (!hashtags.length) hashtags = items.map((t) => '#' + toHashtag(t));
  const uniq = [];
  for (const h of hashtags) if (!uniq.some((u) => u.toLowerCase() === h.toLowerCase())) uniq.push(h);
  tags.hashtag_line = uniq.slice(0, MAX_HASHTAGS).join(' ');
}

export function normalizeResult(result, requested, keepSchedule) {
  const platforms = (result?.platforms || []).map((raw) => {
    const item = {
      platform: String(raw.platform || '').trim(),
      titles: (raw.titles || [])
        .map((t) => String(t || '').trim().replace(/^"+|"+$/g, '').trim())
        .filter(Boolean),
      description: cleanDescription(raw.description, keepSchedule),
      tags: {
        items: raw.tags?.items || [],
        comma_line: raw.tags?.comma_line || '',
        hashtag_line: raw.tags?.hashtag_line || '',
      },
      thumbnail_prompt: String(raw.thumbnail_prompt || '').trim(),
    };
    normalizeTags(item.tags, platformByLabel(item.platform));
    return item;
  });
  const order = (pc) => {
    const pl = platformByLabel(pc.platform);
    const i = pl ? requested.indexOf(pl.id) : -1;
    return i < 0 ? Number.MAX_SAFE_INTEGER : i;
  };
  return {
    platforms: platforms
      .filter((p) => p.titles.length || p.description)
      .sort((a, b) => order(a) - order(b)),
  };
}

export function normalizeModel(model) {
  const m = String(model || '').trim().replace(/^models\//, '');
  if (!m || !/^[A-Za-z0-9._-]+$/.test(m)) throw new GeminiError('bad_model', `«${String(model || '').trim()}» не похоже на имя модели.`);
  return m;
}

export function isTextModel(name) {
  const exclude = ['embedding', 'tts', 'image', 'audio', 'live', 'robotics', 'computer-use', 'aqa', 'veo', 'imagen', 'transcribe'];
  return name.includes('gemini') && !exclude.some((x) => name.includes(x));
}

export function mapApiError(code, body, model) {
  let err = {};
  try {
    err = JSON.parse(body)?.error || {};
  } catch {
    err = {};
  }
  const message = String(err.message || '').trim() || String(body || '').slice(0, 300);
  const lower = message.toLowerCase();
  const details = Array.isArray(err.details) ? err.details : [];
  const reason = details.map((d) => d?.reason).find(Boolean) || '';

  if (lower.includes('location is not supported') || lower.includes('not available in your country')) {
    return new GeminiError('region', message);
  }
  if (
    reason === 'API_KEY_INVALID' ||
    lower.includes('api key not valid') ||
    lower.includes('api key expired') ||
    (code === 400 && lower.includes('api key'))
  ) {
    return new GeminiError('invalid_key', message);
  }
  if (code === 429) {
    const delay = details.map((d) => d?.retryDelay).find((x) => typeof x === 'string');
    return new GeminiError('rate_limit', message, { retryAfter: delay ? delay.replace('s', ' сек') : null });
  }
  if (code === 404 || err.status === 'NOT_FOUND') return new GeminiError('model_unavailable', message, { model });
  if (code === 403) return new GeminiError('forbidden', message);
  if (code >= 500 && code <= 599) return new GeminiError('server', message, { code });
  return new GeminiError('api', message, { code });
}

// ---------------------------------------------------------------------------
// Запросы. http(method, url, headers, body) → Promise<{status, text}>
// ---------------------------------------------------------------------------

export async function generate(http, apiKey, model, req) {
  const key = String(apiKey || '').trim();
  if (!key) throw new GeminiError('no_key');
  const m = normalizeModel(model);
  const body = {
    systemInstruction: { parts: [{ text: systemInstruction() }] },
    contents: [{ role: 'user', parts: [{ text: buildPrompt(req) }] }],
    generationConfig: {
      responseMimeType: 'application/json',
      responseSchema: responseSchema(req.platforms),
    },
  };
  const res = await http(
    'POST',
    `${API_BASE}/models/${m}:generateContent`,
    { 'Content-Type': 'application/json', 'x-goog-api-key': key },
    JSON.stringify(body),
  );
  if (res.status < 200 || res.status >= 300) throw mapApiError(res.status, res.text, m);

  let parsed;
  try {
    parsed = JSON.parse(res.text);
  } catch (e) {
    throw new GeminiError('bad_response', `Неожиданный формат ответа: ${e.message}`);
  }
  const text = extractText(parsed);
  let raw;
  try {
    raw = JSON.parse(stripCodeFence(text));
  } catch (e) {
    throw new GeminiError('bad_response', `Модель вернула некорректный JSON: ${e.message}`);
  }
  const result = normalizeResult(raw, req.platforms, req.schedule !== null && req.schedule !== undefined);
  if (!result.platforms.length) throw new GeminiError('bad_response', 'Модель вернула пустой результат.');
  return result;
}

export async function listModels(http, apiKey) {
  const key = String(apiKey || '').trim();
  if (!key) throw new GeminiError('no_key');
  const names = [];
  let pageToken = '';
  for (let page = 0; page < 5; page++) {
    let url = `${API_BASE}/models?pageSize=1000`;
    if (pageToken) url += `&pageToken=${encodeURIComponent(pageToken)}`;
    const res = await http('GET', url, { 'x-goog-api-key': key }, null);
    if (res.status < 200 || res.status >= 300) throw mapApiError(res.status, res.text, 'models');
    let data;
    try {
      data = JSON.parse(res.text);
    } catch (e) {
      throw new GeminiError('bad_response', e.message);
    }
    for (const m of data.models || []) {
      const name = String(m.name || '').replace(/^models\//, '');
      if ((m.supportedGenerationMethods || []).includes('generateContent') && isTextModel(name)) names.push(name);
    }
    pageToken = data.nextPageToken || '';
    if (!pageToken) break;
  }
  return [...new Set(names)].sort().reverse();
}
