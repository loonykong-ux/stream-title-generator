// Сохранение настроек: API-ключ, модель, ссылки, расписание, история и «Мои игры».
// Хранится в localStorage внутри приложения (данные остаются на телефоне).

import { GAME_PRESETS, LINK_FIELDS, MODES, contentTypesFor, sameGame } from './models.js';

const STORAGE_KEY = 'stg.config.v1';
const MAX_RECENT_GAMES = 12;
const MAX_SAVED_GAMES = 50;

export const DEFAULT_MODEL = 'gemini-2.5-flash';
export const MODEL_PRESETS = [
  'gemini-2.5-flash',
  'gemini-2.5-flash-lite',
  'gemini-2.5-pro',
  'gemini-flash-latest',
  'gemini-3.8-flash',
  'gemini-3.5-flash-lite',
];

/** Модель Nano Banana по умолчанию: основная быстрая модель генерации изображений Gemini. */
export const DEFAULT_IMAGE_MODEL = 'gemini-nano-banana-2.1';

/** Модели Nano Banana для списка. Любой другой ID можно вписать вручную в настройках. */
export const IMAGE_MODEL_PRESETS = [
  { id: 'gemini-nano-banana-2.1', note: 'Nano Banana 2.1 — основная, быстрая' },
  { id: 'gemini-3.1-flash-lite-image', note: 'Nano Banana 2 Lite — самая быстрая и дешёвая' },
  { id: 'gemini-nano-banana-3', note: 'Nano Banana 3 — новейшая, только платный тариф' },
  { id: 'gemini-3.1-flash-image', note: 'Nano Banana 2' },
  { id: 'gemini-3-pro-image', note: 'Nano Banana Pro — максимум качества' },
  { id: 'gemini-2.5-flash-image', note: 'Nano Banana — первая версия' },
];

export function imageModelNote(id) {
  return IMAGE_MODEL_PRESETS.find((m) => m.id === id)?.note || '';
}

export function defaultConfig() {
  const links = { hidden: [] };
  for (const f of LINK_FIELDS) links[f.key] = '';
  return {
    api_key: '',
    model: DEFAULT_MODEL,
    image_model: DEFAULT_IMAGE_MODEL,
    mode: 'stream',
    language: 'ru',
    channel_name: '',
    links,
    schedule: '',
    include_schedule: true,
    recent_games: [],
    saved_games: [...GAME_PRESETS],
    selected_platforms: ['youtube'],
    last_content_type: '',
    last_video_content_type: '',
  };
}

/** Подмешивает сохранённые значения к значениям по умолчанию (старые/частичные данные не ломают загрузку). */
export function mergeConfig(raw) {
  const cfg = defaultConfig();
  if (!raw || typeof raw !== 'object') return cfg;
  for (const key of Object.keys(cfg)) {
    if (key === 'links') continue;
    if (raw[key] !== undefined && typeof raw[key] === typeof cfg[key]) cfg[key] = raw[key];
  }
  if (raw.links && typeof raw.links === 'object') {
    for (const f of LINK_FIELDS) {
      if (typeof raw.links[f.key] === 'string') cfg.links[f.key] = raw.links[f.key];
    }
    if (Array.isArray(raw.links.hidden)) cfg.links.hidden = raw.links.hidden.filter((x) => typeof x === 'string');
  }
  if (!cfg.model.trim()) cfg.model = DEFAULT_MODEL;
  if (!cfg.image_model.trim()) cfg.image_model = DEFAULT_IMAGE_MODEL;
  if (!MODES.some((m) => m.id === cfg.mode)) cfg.mode = 'stream';
  return cfg;
}

/** Последний тип контента для режима (или первый пресет). */
export function lastContentTypeFor(cfg, mode) {
  const last = mode === 'video' ? cfg.last_video_content_type : cfg.last_content_type;
  return String(last || '').trim() || contentTypesFor(mode)[0];
}

export function setLastContentType(cfg, mode, value) {
  const v = String(value || '').trim();
  if (mode === 'video') cfg.last_video_content_type = v;
  else cfg.last_content_type = v;
}

export function loadConfig(storage = globalThis.localStorage) {
  try {
    const text = storage?.getItem(STORAGE_KEY);
    return mergeConfig(text ? JSON.parse(text) : null);
  } catch {
    return defaultConfig();
  }
}

export function saveConfig(cfg, storage = globalThis.localStorage) {
  try {
    storage.setItem(STORAGE_KEY, JSON.stringify(cfg));
    return null;
  } catch (e) {
    return `Не удалось сохранить настройки: ${e?.message || e}`;
  }
}

export function cloneConfig(cfg) {
  return JSON.parse(JSON.stringify(cfg));
}

// --- История и «Мои игры» -------------------------------------------------

export function rememberGame(cfg, game) {
  const g = String(game || '').trim();
  if (!g) return;
  cfg.recent_games = cfg.recent_games.filter((x) => !sameGame(x, g));
  cfg.recent_games.unshift(g);
  cfg.recent_games = cfg.recent_games.slice(0, MAX_RECENT_GAMES);
}

export function forgetGame(cfg, game) {
  cfg.recent_games = cfg.recent_games.filter((x) => x !== game);
}

export function isSavedGame(cfg, game) {
  return cfg.saved_games.some((x) => sameGame(x, game));
}

/** Добавляет игру в «Мои игры». Возвращает false, если она пустая или уже есть. */
export function saveGame(cfg, game) {
  const g = String(game || '').trim();
  if (!g || isSavedGame(cfg, g)) return false;
  cfg.saved_games.push(g);
  cfg.saved_games = cfg.saved_games.slice(0, MAX_SAVED_GAMES);
  return true;
}

/** Заменяет «Мои игры» отредактированным списком: без пустых строк и дублей. */
export function setSavedGames(cfg, games) {
  const out = [];
  for (const raw of games) {
    const g = String(raw || '').split(/\s+/).filter(Boolean).join(' ');
    if (g && !out.some((x) => sameGame(x, g))) out.push(g);
  }
  cfg.saved_games = out.slice(0, MAX_SAVED_GAMES);
}

// --- Ссылки ----------------------------------------------------------------

export function linkFilled(cfg, key) {
  return String(cfg.links[key] || '').trim() !== '';
}

export function linkEnabled(cfg, key) {
  return !cfg.links.hidden.includes(key);
}

export function setLinkEnabled(cfg, key, enabled) {
  cfg.links.hidden = cfg.links.hidden.filter((k) => k !== key);
  if (!enabled) cfg.links.hidden.push(key);
}

/** Ссылки для описания: заполненные и с галочкой → [[название, url], ...]. */
export function filledLinks(cfg) {
  return LINK_FIELDS.filter((f) => linkFilled(cfg, f.key) && linkEnabled(cfg, f.key)).map((f) => [
    f.label,
    cfg.links[f.key].trim(),
  ]);
}
