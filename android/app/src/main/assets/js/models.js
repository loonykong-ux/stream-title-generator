// Данные приложения: платформы, пресеты, правила для промта и мелкие чистые функции.
// Здесь нет ни DOM, ни сети, ни хранилища.

export const PLATFORMS = [
  {
    id: 'youtube',
    label: 'YouTube',
    aspect: '16:9',
    maxTags: null,
    tagsBudget: 480,
    rules:
      "YouTube live stream / VOD. Titles: max 100 characters, ideally 45-70, the strongest hook in the first 40 characters. " +
      "Description: first 2 lines are a hook (they show before 'Show more'), then what happens on the stream, " +
      'then the links block (only if links are given), schedule (only if requested), a short call to subscribe, and 3 hashtags at the very end. ' +
      'Tags: 35-45 search tags ordered from most to least important (game name and its spellings, mode, rank, season, ' +
      "language, 'стрим', long-tail search phrases). Aim for about 550 characters in total: the app trims the least " +
      "important tags at the end to fit YouTube's 500-character limit.",
  },
  {
    id: 'twitch',
    label: 'Twitch',
    aspect: '16:9',
    maxTags: 10,
    tagsBudget: null,
    rules:
      'Twitch live stream. Titles: max 140 characters, energetic, can include one short [TAG] like [RU] or [!drops]. ' +
      "Description: text for the 'About' panel / go-live announcement in Telegram or Discord: short, with links block and schedule (only if given). " +
      'Tags: up to 10 Twitch tags, each max 25 characters, letters and digits only, no spaces (CamelCase allowed).',
  },
  {
    id: 'tiktok',
    label: 'TikTok',
    aspect: '9:16',
    maxTags: null,
    tagsBudget: null,
    rules:
      'TikTok LIVE / short clip. Titles: very short punchy hooks, ideally under 40 characters. ' +
      'Description: caption-style, 1-3 short lines, max 150 characters before hashtags, light emoji usage. ' +
      'Tags: 5-8 hashtags mixing broad and niche (game, genre, trend).',
  },
  {
    id: 'reels',
    label: 'Instagram Reels',
    aspect: '9:16',
    maxTags: null,
    tagsBudget: null,
    rules:
      'Instagram Reels / live. Titles: short hooks for the first line of the caption, under 60 characters. ' +
      'Description: caption with a hook line, 2-4 short lines about the content, a call to action, links block. ' +
      'Tags: 5-10 hashtags, relevant to the game and gaming community.',
  },
];

export function platformById(id) {
  return PLATFORMS.find((p) => p.id === id) || null;
}

export function platformByLabel(label) {
  const l = String(label || '').trim().toLowerCase();
  return (
    PLATFORMS.find((p) => p.label.toLowerCase() === l) ||
    (l.includes('instagram') ? platformById('reels') : null)
  );
}

/** Стартовый набор для списка «Мои игры». */
export const GAME_PRESETS = [
  'Apex Legends',
  'Fortnite',
  'Valorant',
  'Counter-Strike 2',
  'Minecraft',
  'Dota 2',
  'Warzone',
  'GTA V RP',
];

export const CONTENT_TYPES = [
  'Рейтинговый гринд',
  'Казуальная игра',
  'Челлендж',
  'Разбор билдов / гайд',
  'Нарезка лучших моментов',
  'Первое прохождение',
  'Турнир / кастомки',
  'Новый сезон / обновление',
  'Общение с чатом',
];

/** Типы контента для режима «Видео». */
export const VIDEO_CONTENT_TYPES = [
  'Челлендж',
  'Гайд / Разбор',
  'Нарезка моментов',
  'Прохождение',
  'Обзор',
  'Летсплей',
  'Турнир',
];

/** Режимы генерации: прямой эфир или уже смонтированный ролик. */
export const MODES = [
  { id: 'stream', label: 'Стрим', icon: '📡', hint: 'Прямой эфир: названия, описание и теги для трансляции' },
  { id: 'video', label: 'Видео', icon: '🎬', hint: 'Готовый ролик: Gemini докрутит название, описание с таймкодами, теги и превью' },
];

export function modeById(id) {
  return MODES.find((m) => m.id === id) || MODES[0];
}

export function contentTypesFor(mode) {
  return mode === 'video' ? VIDEO_CONTENT_TYPES : CONTENT_TYPES;
}

/** Готов ли ввод к генерации: стрим — платформа и игра, видео — идея ролика. */
export function isInputReady(input) {
  if (input.mode === 'video') return String(input.videoIdea || '').trim() !== '';
  return input.platforms.length > 0 && String(input.game || '').trim() !== '';
}

export function notReadyHint(input) {
  return input.mode === 'video' ? 'Впишите примерное название или идею видео' : 'Выберите платформу и укажите игру';
}

/** Для каких площадок генерировать: видео — всегда ролик для YouTube. */
export function targetPlatforms(input) {
  return input.mode === 'video' ? ['youtube'] : [...input.platforms];
}

export const LANGUAGES = [
  { id: 'ru', label: 'Русский', prompt: 'Russian' },
  { id: 'en', label: 'English', prompt: 'English' },
];

export const LINK_FIELDS = [
  { key: 'youtube', label: 'YouTube', hint: 'https://youtube.com/@канал' },
  { key: 'twitch', label: 'Twitch', hint: 'https://twitch.tv/ник' },
  { key: 'tiktok', label: 'TikTok', hint: 'https://tiktok.com/@ник' },
  { key: 'instagram', label: 'Instagram', hint: 'https://instagram.com/ник' },
  { key: 'telegram', label: 'Telegram', hint: 'https://t.me/канал' },
  { key: 'discord', label: 'Discord', hint: 'https://discord.gg/код' },
  { key: 'donate', label: 'Донаты', hint: 'Boosty / DonationAlerts / …' },
];

export const YOUTUBE_TAGS_LIMIT = 500;
export const YOUTUBE_TAGS_TARGET = 480;
export const MAX_HASHTAGS = 15;

/** Количество символов (кодовых точек), как `chars().count()` в Rust. */
export function charCount(text) {
  return [...String(text || '')].length;
}

/** Длина тегов так, как её считает YouTube Studio: запятые + кавычки у тегов с пробелом. */
export function youtubeTagsLength(items) {
  const tags = items.reduce((sum, t) => sum + charCount(t) + (t.includes(' ') ? 2 : 0), 0);
  return tags + Math.max(items.length - 1, 0);
}

/** Весь блок платформы одним текстом — для «Копировать всё». */
export function platformContentAsText(pc) {
  const titles = pc.titles.map((t, i) => `${i + 1}. ${t}`).join('\n');
  return (
    `НАЗВАНИЯ\n${titles}\n\nОПИСАНИЕ\n${pc.description}\n\nТЕГИ\n` +
    `${pc.tags.comma_line}\n${pc.tags.hashtag_line}\n\nПРОМТ ДЛЯ ПРЕВЬЮ (NANO BANANA)\n${pc.thumbnail_prompt}\n`
  );
}

export function sameGame(a, b) {
  const x = String(b || '').trim().toLowerCase();
  return x !== '' && String(a || '').trim().toLowerCase() === x;
}
