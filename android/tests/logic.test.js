// Тесты логики Android-версии: те же сценарии, что и в Rust-тестах десктопа.
import test from 'node:test';
import assert from 'node:assert/strict';

import {
  YOUTUBE_TAGS_TARGET,
  MAX_HASHTAGS,
  platformById,
  youtubeTagsLength,
} from '../app/src/main/assets/js/models.js';
import {
  defaultConfig,
  filledLinks,
  isSavedGame,
  loadConfig,
  mergeConfig,
  rememberGame,
  saveConfig,
  saveGame,
  setLinkEnabled,
  setSavedGames,
} from '../app/src/main/assets/js/config.js';
import {
  GeminiError,
  buildPrompt,
  cleanDescription,
  errorView,
  extractText,
  generate,
  listModels,
  mapApiError,
  normalizeModel,
  normalizeResult,
  normalizeTags,
  responseSchema,
} from '../app/src/main/assets/js/gemini.js';

const baseReq = {
  platforms: ['youtube', 'tiktok'],
  game: 'Apex Legends',
  contentType: 'Рейтинговый гринд',
  details: '',
  language: 'ru',
  channelName: '',
  links: [],
  schedule: '',
};

test('hashtags are built from items', () => {
  const tags = { items: ['apex legends', '#ranked', 'Ranked', ''] };
  normalizeTags(tags, null);
  assert.deepEqual(tags.items, ['apex legends', 'ranked']);
  assert.equal(tags.comma_line, 'apex legends, ranked');
  assert.equal(tags.hashtag_line, '#ApexLegends #Ranked');
});

test('youtube tags are trimmed close to the limit', () => {
  const items = Array.from({ length: 60 }, (_, i) => `fortnite тег номер ${i}`);
  const tags = { items };
  normalizeTags(tags, platformById('youtube'));
  const len = youtubeTagsLength(tags.items);
  assert.ok(len <= YOUTUBE_TAGS_TARGET, `len = ${len}`);
  assert.ok(len > YOUTUBE_TAGS_TARGET - 30, `too short: ${len}`);
  assert.equal(tags.items[0], 'fortnite тег номер 0');
  assert.ok(tags.hashtag_line.split(' ').length <= MAX_HASHTAGS);
});

test('twitch tags follow platform rules', () => {
  const tags = { items: Array.from({ length: 14 }, (_, i) => `apex ranked ${i}`) };
  normalizeTags(tags, platformById('twitch'));
  assert.equal(tags.items.length, 10);
  assert.equal(tags.items[0], 'ApexRanked0');
});

test('link placeholders are removed, schedule optional', () => {
  const text =
    'Хук\n\nInstagram: https://instagram.com/x\nTelegram: [ССЫЛКА: Telegram]\nDiscord: [ссылка: Discord]\n\n\n[РАСПИСАНИЕ СТРИМОВ]\n\n#Fortnite\n';
  assert.equal(
    cleanDescription(text, true),
    'Хук\n\nInstagram: https://instagram.com/x\n\n[РАСПИСАНИЕ СТРИМОВ]\n\n#Fortnite',
  );
  assert.equal(cleanDescription(text, false), 'Хук\n\nInstagram: https://instagram.com/x\n\n#Fortnite');
});

test('structured response is parsed, cleaned and ordered', () => {
  const inner = {
    platforms: [
      {
        platform: 'Twitch',
        titles: ['A', ' "B" '],
        description: 'd',
        tags: { items: ['x'], comma_line: '', hashtag_line: '' },
        thumbnail_prompt: 'p',
      },
      {
        platform: 'YouTube',
        titles: ['C'],
        description: 'd',
        tags: { items: [], comma_line: '', hashtag_line: '' },
        thumbnail_prompt: 'p',
      },
    ],
  };
  const resp = { candidates: [{ content: { parts: [{ text: JSON.stringify(inner) }] }, finishReason: 'STOP' }] };
  const result = normalizeResult(JSON.parse(extractText(resp)), ['youtube', 'twitch'], true);
  assert.equal(result.platforms[0].platform, 'YouTube');
  assert.deepEqual(result.platforms[1].titles, ['A', 'B']);
  assert.equal(result.platforms[1].tags.hashtag_line, '#X');
});

test('thought parts are skipped and blocks are reported', () => {
  const resp = {
    candidates: [{ content: { parts: [{ text: 'thinking', thought: true }, { text: '{}' }] }, finishReason: 'STOP' }],
  };
  assert.equal(extractText(resp), '{}');
  assert.throws(() => extractText({ promptFeedback: { blockReason: 'SAFETY' } }), (e) => e.kind === 'blocked');
  assert.throws(
    () => extractText({ candidates: [{ content: { parts: [{ text: '{"a":' }] }, finishReason: 'MAX_TOKENS' }] }),
    (e) => e.kind === 'truncated',
  );
});

test('common API errors are mapped', () => {
  const invalid = JSON.stringify({
    error: { code: 400, message: 'API key not valid. Please pass a valid API key.', details: [{ reason: 'API_KEY_INVALID' }] },
  });
  assert.equal(mapApiError(400, invalid, 'm').kind, 'invalid_key');
  const region = JSON.stringify({ error: { code: 400, message: 'User location is not supported for the API use.' } });
  assert.equal(mapApiError(400, region, 'm').kind, 'region');
  const quota = JSON.stringify({ error: { code: 429, message: 'Quota exceeded', details: [{ retryDelay: '37s' }] } });
  const rate = mapApiError(429, quota, 'm');
  assert.equal(rate.kind, 'rate_limit');
  assert.equal(rate.retryAfter, '37 сек');
  assert.match(errorView(rate).message, /через 37 сек\.$/);
  assert.equal(mapApiError(404, '{}', 'gemini-x').kind, 'model_unavailable');
  assert.equal(mapApiError(503, 'oops', 'm').kind, 'server');
  assert.equal(errorView(new GeminiError('no_key')).offerSettings, true);
});

test('model names are validated', () => {
  assert.equal(normalizeModel(' models/gemini-2.5-flash '), 'gemini-2.5-flash');
  assert.throws(() => normalizeModel('gemini/../x'));
  assert.throws(() => normalizeModel(''));
});

test('prompt and schema cover platforms, links and schedule', () => {
  const prompt = buildPrompt(baseReq);
  assert.ok(prompt.includes('Apex Legends') && prompt.includes('TikTok'));
  assert.ok(prompt.includes('[РАСПИСАНИЕ СТРИМОВ]'));
  assert.ok(prompt.includes('Links: none'));
  assert.ok(!buildPrompt({ ...baseReq, schedule: null }).includes('[РАСПИСАНИЕ СТРИМОВ]'));
  const withLinks = buildPrompt({ ...baseReq, links: [['Instagram', 'https://instagram.com/x']] });
  assert.ok(withLinks.includes('- Instagram: https://instagram.com/x'));
  assert.equal(responseSchema(baseReq.platforms).properties.platforms.maxItems, 2);
});

test('generate() sends key in header and returns normalized result', async () => {
  let seen;
  const inner = {
    platforms: [
      {
        platform: 'YouTube',
        titles: ['T1', 'T2', 'T3'],
        description: 'Хук\nTelegram: [ССЫЛКА: Telegram]',
        tags: { items: ['apex'], comma_line: '', hashtag_line: '' },
        thumbnail_prompt: 'prompt',
      },
    ],
  };
  const http = async (method, url, headers, body) => {
    seen = { method, url, headers, body: JSON.parse(body) };
    return { status: 200, text: JSON.stringify({ candidates: [{ content: { parts: [{ text: JSON.stringify(inner) }] } }] }) };
  };
  const result = await generate(http, ' KEY ', 'gemini-2.5-flash', { ...baseReq, platforms: ['youtube'] });
  assert.equal(seen.method, 'POST');
  assert.ok(seen.url.endsWith('/models/gemini-2.5-flash:generateContent'));
  assert.ok(!seen.url.includes('KEY'));
  assert.equal(seen.headers['x-goog-api-key'], 'KEY');
  assert.equal(seen.body.generationConfig.responseMimeType, 'application/json');
  assert.equal(result.platforms[0].description, 'Хук');
  await assert.rejects(generate(http, '', 'm', baseReq), (e) => e.kind === 'no_key');
  const failing = async () => ({ status: 429, text: '{"error":{"message":"slow down"}}' });
  await assert.rejects(generate(failing, 'k', 'gemini-2.5-flash', baseReq), (e) => e.kind === 'rate_limit');
});

test('listModels() filters text models and follows pages', async () => {
  const pages = [
    {
      models: [
        { name: 'models/gemini-2.5-flash', supportedGenerationMethods: ['generateContent'] },
        { name: 'models/text-embedding-004', supportedGenerationMethods: ['embedContent'] },
        { name: 'models/gemini-2.5-flash-preview-tts', supportedGenerationMethods: ['generateContent'] },
      ],
      nextPageToken: 'p2',
    },
    { models: [{ name: 'models/gemini-3.8-flash', supportedGenerationMethods: ['generateContent'] }] },
  ];
  let call = 0;
  const http = async () => ({ status: 200, text: JSON.stringify(pages[call++]) });
  assert.deepEqual(await listModels(http, 'k'), ['gemini-3.8-flash', 'gemini-2.5-flash']);
});

test('config: defaults, merge of old data, games and links', () => {
  const cfg = defaultConfig();
  assert.ok(isSavedGame(cfg, 'apex legends'));
  assert.equal(saveGame(cfg, '  Apex Legends '), false);
  assert.equal(saveGame(cfg, 'Marvel Rivals'), true);
  setSavedGames(cfg, [' Fortnite  Zero Build ', '', 'fortnite zero build', 'Deadlock']);
  assert.deepEqual(cfg.saved_games, ['Fortnite Zero Build', 'Deadlock']);

  for (let i = 0; i < 20; i++) rememberGame(cfg, `Game ${i}`);
  rememberGame(cfg, 'game 19');
  assert.equal(cfg.recent_games.length, 12);
  assert.equal(cfg.recent_games[0], 'game 19');

  cfg.links.instagram = 'https://instagram.com/x';
  cfg.links.telegram = 'https://t.me/x';
  assert.equal(filledLinks(cfg).length, 2);
  setLinkEnabled(cfg, 'telegram', false);
  assert.deepEqual(filledLinks(cfg), [['Instagram', 'https://instagram.com/x']]);

  const old = mergeConfig({ api_key: 'abc', links: { telegram: 't' }, model: '' });
  assert.equal(old.api_key, 'abc');
  assert.equal(old.model, 'gemini-2.5-flash');
  assert.equal(old.links.telegram, 't');
  assert.deepEqual(old.saved_games, defaultConfig().saved_games);
  assert.equal(old.include_schedule, true);
});

test('config: save/load roundtrip through storage', () => {
  const mem = new Map();
  const storage = { getItem: (k) => mem.get(k) ?? null, setItem: (k, v) => mem.set(k, v) };
  const cfg = defaultConfig();
  cfg.api_key = 'key';
  cfg.saved_games = ['Deadlock'];
  assert.equal(saveConfig(cfg, storage), null);
  assert.deepEqual(loadConfig(storage), cfg);
  mem.set('stg.config.v1', '{broken');
  assert.deepEqual(loadConfig(storage), defaultConfig());
});
