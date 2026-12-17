// Связка: состояние приложения, действия из ui.js, запросы к Gemini, буфер обмена, хранилище.
// В приложении Android сеть, буфер обмена и ссылки идут через мост `window.AndroidBridge`
// (см. MainActivity.java). В обычном браузере — через fetch / navigator.clipboard.

import * as ui from './ui.js';
import { CONTENT_TYPES, GAME_PRESETS, PLATFORMS, platformContentAsText } from './models.js';
import {
  DEFAULT_MODEL,
  cloneConfig,
  filledLinks,
  forgetGame,
  linkEnabled,
  loadConfig,
  rememberGame,
  saveConfig,
  saveGame,
  setLinkEnabled,
  setSavedGames,
} from './config.js';
import { GeminiError, REQUEST_TIMEOUT_SECS, errorView, generate, listModels } from './gemini.js';

const bridge = window.AndroidBridge || null;
const root = document.getElementById('app');

// ---------------------------------------------------------------------------
// Состояние
// ---------------------------------------------------------------------------

const initialConfig = loadConfig();
const validIds = new Set(PLATFORMS.map((p) => p.id));
const startPlatforms = initialConfig.selected_platforms.filter((id) => validIds.has(id));

const state = {
  config: initialConfig,
  input: {
    platforms: startPlatforms.length ? startPlatforms : ['youtube'],
    game: initialConfig.recent_games[0] || '',
    contentType: initialConfig.last_content_type || CONTENT_TYPES[0],
    details: '',
  },
  tab: 'input',
  status: { kind: 'idle' },
  result: null,
  activeTab: 0,
  settingsDraft: null,
  showKey: false,
  availableModels: [],
  modelsLoading: false,
  modelsError: null,
  gamesEditor: null,
  copied: null,
  version: safeCall(() => bridge?.appVersion?.()) || 'web',
};

function safeCall(fn) {
  try {
    return fn();
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------------------
// Отрисовка
// ---------------------------------------------------------------------------

let focusAfterRender = null;
let scrollTopAfterRender = false;
let pendingRender = false;

function render() {
  pendingRender = false;
  const winY = window.scrollY;
  const overlayY = root.querySelector('[data-keep-scroll]')?.scrollTop || 0;
  root.innerHTML = ui.renderApp(state);
  ui.afterRender(root);
  const overlay = root.querySelector('[data-keep-scroll]');
  if (overlay) overlay.scrollTop = overlayY;
  window.scrollTo(0, scrollTopAfterRender ? 0 : winY);
  scrollTopAfterRender = false;
  if (focusAfterRender) {
    root.querySelector(focusAfterRender)?.focus();
    focusAfterRender = null;
  }
}

/** Перерисовка по фоновому событию: если пользователь печатает — ждём, пока он уйдёт из поля. */
function requestRender() {
  const active = document.activeElement;
  const typing = active && root.contains(active) && /^(INPUT|TEXTAREA)$/.test(active.tagName) && active.type !== 'checkbox';
  if (typing) pendingRender = true;
  else render();
}

root.addEventListener('focusout', () => {
  if (pendingRender) setTimeout(() => pendingRender && requestRender(), 0);
});

function persist() {
  const err = saveConfig(state.config);
  if (err) ui.showToast(err, true);
  return err;
}

// ---------------------------------------------------------------------------
// Сеть
// ---------------------------------------------------------------------------

const pendingHttp = new Map();
let httpSeq = 0;

// Вызывается из Java: window.__nativeHttp(id, status, text, errorKind, errorMessage)
window.__nativeHttp = (id, status, text, errorKind, errorMessage) => {
  const p = pendingHttp.get(id);
  if (!p) return;
  pendingHttp.delete(id);
  if (errorKind) p.reject(new GeminiError(errorKind, errorMessage || ''));
  else p.resolve({ status, text: text || '' });
};

function http(method, url, headers, body) {
  if (bridge?.httpRequest) {
    return new Promise((resolve, reject) => {
      const id = ++httpSeq;
      pendingHttp.set(id, { resolve, reject });
      bridge.httpRequest(id, method, url, JSON.stringify(headers || {}), body ?? '');
    });
  }
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), REQUEST_TIMEOUT_SECS * 1000);
  return fetch(url, { method, headers, body: body ?? undefined, signal: ctrl.signal })
    .then(async (r) => ({ status: r.status, text: await r.text() }))
    .catch((e) => {
      throw e?.name === 'AbortError'
        ? new GeminiError('timeout')
        : new GeminiError('network', 'Не удалось подключиться к generativelanguage.googleapis.com.');
    })
    .finally(() => clearTimeout(timer));
}

// ---------------------------------------------------------------------------
// Буфер обмена и ссылки
// ---------------------------------------------------------------------------

async function writeClipboard(text) {
  if (bridge?.copyText) {
    bridge.copyText(text);
    return;
  }
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const ta = document.createElement('textarea');
    ta.value = text;
    document.body.appendChild(ta);
    ta.select();
    document.execCommand('copy');
    ta.remove();
  }
}

function openUrl(url) {
  if (bridge?.openUrl) bridge.openUrl(url);
  else window.open(url, '_blank', 'noopener');
}

function copyTextFor(id) {
  const pc = state.result?.platforms[state.activeTab];
  if (!pc) return '';
  if (id === 'all') return platformContentAsText(pc);
  if (id === 'titles') return pc.titles.join('\n');
  if (id.startsWith('title:')) return pc.titles[Number(id.slice(6))] || '';
  if (id === 'description') return pc.description;
  if (id === 'tags_comma') return pc.tags.comma_line;
  if (id === 'tags_hash') return pc.tags.hashtag_line;
  if (id === 'thumb') return pc.thumbnail_prompt;
  return '';
}

let copiedTimer = null;
function copy(id) {
  const text = copyTextFor(id);
  if (!text.trim()) return;
  writeClipboard(text);
  state.copied = { id: `${state.activeTab}:${id}`, at: Date.now() };
  ui.refreshCopied(root, state);
  clearTimeout(copiedTimer);
  copiedTimer = setTimeout(() => {
    state.copied = null;
    ui.refreshCopied(root, state);
  }, ui.COPIED_MS);
}

// ---------------------------------------------------------------------------
// Генерация и список моделей
// ---------------------------------------------------------------------------

async function startGeneration() {
  if (state.status.kind === 'loading') return;
  const cfg = state.config;
  if (!state.input.platforms.length || !state.input.game.trim()) {
    ui.showToast('Выберите платформу и укажите игру', true);
    return;
  }
  if (!cfg.api_key.trim()) {
    state.status = { kind: 'error', view: errorView(new GeminiError('no_key')) };
    openSettings();
    return;
  }

  rememberGame(cfg, state.input.game);
  cfg.selected_platforms = [...state.input.platforms];
  cfg.last_content_type = state.input.contentType.trim();
  persist();

  const req = {
    platforms: [...state.input.platforms],
    game: state.input.game,
    contentType: state.input.contentType,
    details: state.input.details,
    language: cfg.language,
    channelName: cfg.channel_name,
    links: filledLinks(cfg),
    schedule: cfg.include_schedule ? cfg.schedule : null,
  };

  const started = Date.now();
  state.status = { kind: 'loading', started };
  state.tab = 'result';
  scrollTopAfterRender = true;
  render();
  const tick = setInterval(() => ui.updateElapsed(root, state), 500);

  try {
    const result = await generate(http, cfg.api_key, cfg.model, req);
    state.result = result;
    state.activeTab = 0;
    const seconds = (Date.now() - started) / 1000;
    state.status = { kind: 'done', seconds };
    ui.showToast(`✔ Готово за ${seconds.toFixed(1)} с`);
  } catch (e) {
    state.status = { kind: 'error', view: errorView(e) };
  } finally {
    clearInterval(tick);
    requestRender();
  }
}

async function fetchModels() {
  if (state.modelsLoading) return;
  const key = (state.settingsDraft?.api_key ?? state.config.api_key).trim();
  if (!key) {
    state.modelsError = 'Сначала введите API-ключ.';
    render();
    return;
  }
  state.modelsLoading = true;
  state.modelsError = null;
  render();
  try {
    const list = await listModels(http, key);
    if (list.length) state.availableModels = list;
    else state.modelsError = 'Сервер вернул пустой список моделей.';
  } catch (e) {
    const v = errorView(e);
    state.modelsError = `${v.title}: ${v.message}`;
  } finally {
    state.modelsLoading = false;
    requestRender();
  }
}

// ---------------------------------------------------------------------------
// Настройки
// ---------------------------------------------------------------------------

function openSettings() {
  state.settingsDraft = cloneConfig(state.config);
  state.showKey = false;
  state.modelsError = null;
  render();
}

function saveSettings() {
  const d = state.settingsDraft;
  if (!d) return;
  d.api_key = d.api_key.trim().replace(/^"+|"+$/g, '').trim();
  d.model = d.model.trim().replace(/^models\//, '') || DEFAULT_MODEL;
  // История и последние выборы живут в основном конфиге — не затираем их черновиком.
  d.recent_games = state.config.recent_games;
  d.saved_games = state.config.saved_games;
  d.selected_platforms = state.config.selected_platforms;
  d.last_content_type = state.config.last_content_type;

  const keyChanged = d.api_key !== state.config.api_key;
  state.config = d;
  state.settingsDraft = null;
  if (keyChanged && state.status.kind === 'error' && state.status.view.offerSettings) {
    state.status = { kind: 'idle' };
  }
  const err = persist();
  if (!err) ui.showToast('Настройки сохранены');
  render();
}

// ---------------------------------------------------------------------------
// Действия
// ---------------------------------------------------------------------------

function act(action, arg) {
  const s = state;
  switch (action) {
    case 'toggle-platform': {
      const set = new Set(s.input.platforms);
      if (set.has(arg)) set.delete(arg);
      else set.add(arg);
      s.input.platforms = PLATFORMS.map((p) => p.id).filter((id) => set.has(id));
      break;
    }
    case 'pick-game':
      s.input.game = arg;
      break;
    case 'save-game': {
      const g = s.input.game.trim();
      if (saveGame(s.config, g)) {
        persist();
        ui.showToast(`«${g}» добавлена в «Мои игры»`);
      }
      break;
    }
    case 'remove-recent':
      forgetGame(s.config, arg);
      persist();
      break;
    case 'edit-games':
      s.gamesEditor = [...s.config.saved_games];
      break;
    case 'games-move': {
      const [i, dir] = arg.split(':').map(Number);
      const j = i + dir;
      const list = s.gamesEditor;
      if (list && j >= 0 && j < list.length) [list[i], list[j]] = [list[j], list[i]];
      break;
    }
    case 'games-delete':
      s.gamesEditor?.splice(Number(arg), 1);
      break;
    case 'games-add':
      s.gamesEditor?.push('');
      focusAfterRender = `[data-input="games-editor"][data-arg="${s.gamesEditor.length - 1}"]`;
      break;
    case 'games-reset':
      s.gamesEditor = [...GAME_PRESETS];
      break;
    case 'games-save':
      if (s.gamesEditor) {
        setSavedGames(s.config, s.gamesEditor);
        s.gamesEditor = null;
        persist();
        ui.showToast('Список «Мои игры» сохранён');
      }
      break;
    case 'games-cancel':
      s.gamesEditor = null;
      break;
    case 'pick-content-type':
      s.input.contentType = arg;
      break;
    case 'toggle-link':
      setLinkEnabled(s.config, arg, !linkEnabled(s.config, arg));
      persist();
      break;
    case 'toggle-schedule':
      s.config.include_schedule = !s.config.include_schedule;
      persist();
      break;
    case 'set-language':
      s.config.language = arg;
      persist();
      break;
    case 'generate':
      startGeneration();
      return;
    case 'tab':
      s.tab = arg;
      scrollTopAfterRender = true;
      break;
    case 'result-tab':
      s.activeTab = Number(arg);
      break;
    case 'copy':
      copy(arg);
      return;
    case 'open-settings':
      openSettings();
      return;
    case 'close-settings':
      if (arg === 'save') saveSettings();
      else {
        s.settingsDraft = null;
        render();
      }
      return;
    case 'toggle-key':
      s.showKey = !s.showKey;
      break;
    case 'draft-language':
      if (s.settingsDraft) s.settingsDraft.language = arg;
      break;
    case 'fetch-models':
      fetchModels();
      return;
    case 'dismiss-error':
      s.status = { kind: 'idle' };
      break;
    case 'open-url':
      openUrl(arg);
      return;
    default:
      return;
  }
  render();
}

function onInput(name, arg, value) {
  const s = state;
  const pc = s.result?.platforms[s.activeTab];
  switch (name) {
    case 'game':
      s.input.game = value;
      break;
    case 'content-type':
      s.input.contentType = value;
      break;
    case 'details':
      s.input.details = value;
      break;
    case 'games-editor':
      if (s.gamesEditor) s.gamesEditor[Number(arg)] = value;
      break;
    case 'description':
      if (pc) pc.description = value;
      break;
    case 'thumb':
      if (pc) pc.thumbnail_prompt = value;
      break;
    case 'draft':
      if (s.settingsDraft) s.settingsDraft[arg] = value;
      break;
    case 'draft-link':
      if (s.settingsDraft) s.settingsDraft.links[arg] = value;
      break;
    default:
      return;
  }
  ui.refreshDynamic(root, s);
}

function onChange(name, arg, value) {
  const d = state.settingsDraft;
  switch (name) {
    case 'pick-model':
      if (d) {
        d.model = value;
        render();
      }
      break;
    case 'draft-link-enabled':
      if (d) setLinkEnabled(d, arg, value);
      break;
    case 'draft-include-schedule':
      if (d) {
        d.include_schedule = value;
        ui.refreshDynamic(root, state);
      }
      break;
    default:
      break;
  }
}

root.addEventListener('click', (e) => {
  const el = e.target.closest('[data-action]');
  if (!el || el.disabled || !root.contains(el)) return;
  e.preventDefault();
  act(el.dataset.action, el.dataset.arg);
});

root.addEventListener('input', (e) => {
  const el = e.target.closest('[data-input]');
  if (!el) return;
  if (el.tagName === 'TEXTAREA' && el.hasAttribute('data-autogrow')) ui.autoGrow(el);
  onInput(el.dataset.input, el.dataset.arg, el.value);
});

root.addEventListener('change', (e) => {
  const el = e.target.closest('[data-change]');
  if (!el) return;
  onChange(el.dataset.change, el.dataset.arg, el.type === 'checkbox' ? el.checked : el.value);
});

// Системная кнопка «Назад» (вызывается из Java). true — событие обработано.
window.__onBack = () => {
  if (state.settingsDraft) {
    state.settingsDraft = null;
    render();
    return true;
  }
  if (state.gamesEditor) {
    state.gamesEditor = null;
    render();
    return true;
  }
  if (state.tab === 'result') {
    state.tab = 'input';
    scrollTopAfterRender = true;
    render();
    return true;
  }
  return false;
};

render();
