// Вся вёрстка Android-версии. Здесь только разметка и точечные обновления DOM:
// никаких запросов, хранилища и буфера обмена — это делает app.js.
//
// Кнопки и поля помечены атрибутами, по которым app.js понимает действие:
//   data-action="…" data-arg="…"  — нажатие;
//   data-input="…"  data-arg="…"  — ввод текста;
//   data-change="…" data-arg="…"  — флажки и списки.

import {
  LANGUAGES,
  LINK_FIELDS,
  MODES,
  PLATFORMS,
  YOUTUBE_TAGS_LIMIT,
  charCount,
  contentTypesFor,
  isInputReady,
  modeById,
  platformById,
  platformByLabel,
  sameGame,
  targetPlatforms,
  youtubeTagsLength,
} from './models.js';
import { IMAGE_MODEL_PRESETS, MODEL_PRESETS, imageModelNote, isSavedGame, linkEnabled, linkFilled } from './config.js';

export const AI_STUDIO_URL = 'https://aistudio.google.com/apikey';
export const COPIED_MS = 1600;

export function esc(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

const attr = (name, value) => (value === undefined || value === null ? '' : ` ${name}="${esc(value)}"`);
const when = (cond, html) => (cond ? html : '');

// ---------------------------------------------------------------------------
// Экран целиком
// ---------------------------------------------------------------------------

export function renderApp(s) {
  const onInput = s.tab === 'input';
  return (
    topBar(s) +
    `<main class="${onInput ? 'with-generate' : ''}">${onInput ? inputScreen(s) : resultScreen(s)}</main>` +
    (onInput ? generateBar(s) : '') +
    bottomNav(s) +
    (s.settingsDraft ? settingsScreen(s) : '')
  );
}

function topBar(s) {
  const hasKey = s.config.api_key.trim() !== '';
  const status = hasKey
    ? `<span class="dot ok"></span>${esc(s.config.model)}`
    : `<span class="dot warn"></span>API-ключ не задан`;
  return `
    <header class="topbar">
      <div class="brand">
        <div class="logo">▶</div>
        <div style="min-width:0">
          <div class="app-title">Stream Title Generator</div>
          <div class="app-sub">${status}</div>
        </div>
      </div>
      <button class="icon-btn" data-action="open-settings" aria-label="Настройки">⚙</button>
    </header>`;
}

function bottomNav(s) {
  const badge = s.result && s.tab !== 'result' ? '<span class="nav-badge"></span>' : '';
  const loading = s.status.kind === 'loading' && s.tab !== 'result' ? '<span class="nav-badge"></span>' : '';
  return `
    <nav class="bottom-nav">
      <button class="nav-btn ${s.tab === 'input' ? 'on' : ''}" data-action="tab" data-arg="input">
        <span class="nav-ico">✎</span>Стрим
      </button>
      <button class="nav-btn ${s.tab === 'result' ? 'on' : ''}" data-action="tab" data-arg="result">
        <span class="nav-ico">★</span>Результат${badge || loading}
      </button>
    </nav>`;
}

// ---------------------------------------------------------------------------
// Экран «Стрим» (ввод)
// ---------------------------------------------------------------------------

function inputScreen(s) {
  const video = s.input.mode === 'video';
  return (
    modeTabs(s) +
    (video ? videoIdeaCard(s) : platformsCard(s)) +
    gameCard(s) +
    contentTypeCard(s) +
    detailsCard(s) +
    extrasCard(s) +
    languageCard(s)
  );
}

/** Вкладки режима: «Стрим» (прямой эфир) / «Видео» (готовый ролик). */
function modeTabs(s) {
  const tabs = MODES.map(
    (m) =>
      `<button class="mode-tab ${s.input.mode === m.id ? 'on' : ''}" data-action="set-mode" data-arg="${m.id}">${m.icon} ${esc(m.label)}</button>`,
  ).join('');
  return `
    <div class="mode-tabs">${tabs}</div>
    <p class="faint mode-hint">${esc(modeById(s.input.mode).hint)}</p>`;
}

/** Режим «Видео»: главное поле — черновик названия / идея ролика. */
function videoIdeaCard(s) {
  const empty = !s.input.videoIdea.trim();
  return `
    <section class="card">
      <h2 class="section-title">Примерное название / идея видео</h2>
      <textarea data-input="video-idea" data-autogrow rows="2"
        placeholder="Например: Взял Predator за 3 дня соло — что реально помогло">${esc(s.input.videoIdea)}</textarea>
      <p class="warn-text" data-dyn="idea-hint" ${empty ? '' : 'hidden'}>Главное поле: из черновика Gemini сделает 5 сильных названий</p>
      <p class="faint">Ролик для YouTube · превью 16:9</p>
    </section>`;
}

function platformsCard(s) {
  const chips = PLATFORMS.map(
    (p) =>
      `<button class="chip ${s.input.platforms.includes(p.id) ? 'on' : ''}" data-platform="${p.id}" ` +
      `data-action="toggle-platform" data-arg="${p.id}">${esc(p.label)}</button>`,
  ).join('');
  return `
    <section class="card">
      <h2 class="section-title">Платформы</h2>
      <div class="chips">${chips}</div>
      ${when(!s.input.platforms.length, '<p class="warn-text">Выберите хотя бы одну платформу</p>')}
    </section>`;
}

export function canSaveGame(s) {
  return s.input.game.trim() !== '' && !isSavedGame(s.config, s.input.game);
}

function gameCard(s) {
  return `
    <section class="card">
      <div class="card-head"><h2 class="section-title">Игра</h2>${s.input.mode === 'video' ? '<span class="faint">необязательно</span>' : ''}</div>
      <div class="row">
        <input data-input="game" value="${esc(s.input.game)}" placeholder="Например: Apex Legends"
          autocomplete="off" enterkeyhint="done" />
        <button class="btn square" data-action="save-game" data-dyn="save-game" aria-label="Сохранить в «Мои игры»"
          ${canSaveGame(s) ? '' : 'disabled'}>⭐</button>
      </div>
      ${s.gamesEditor ? gamesEditor(s) : recentGames(s) + savedGames(s)}
    </section>`;
}

function recentGames(s) {
  const recent = s.config.recent_games.filter((g) => !isSavedGame(s.config, g));
  if (!recent.length) return '';
  const chips = recent
    .map(
      (g) => `
      <span class="chip-group ${sameGame(g, s.input.game) ? 'on' : ''}" data-game-chip="${esc(g)}">
        <button class="chip small" data-action="pick-game" data-arg="${esc(g)}">${esc(g)}</button>
        <button class="chip-x" data-action="remove-recent" data-arg="${esc(g)}" aria-label="Убрать из истории">✕</button>
      </span>`,
    )
    .join('');
  return `<div class="sub-head"><span class="field-label">Недавние</span></div><div class="chips">${chips}</div>`;
}

function savedGames(s) {
  const chips = s.config.saved_games
    .map(
      (g) =>
        `<button class="chip small ${sameGame(g, s.input.game) ? 'on' : ''}" data-game-chip="${esc(g)}" ` +
        `data-action="pick-game" data-arg="${esc(g)}">${esc(g)}</button>`,
    )
    .join('');
  return `
    <div class="sub-head">
      <span class="field-label">Мои игры <span class="faint">· ⭐ — добавить текущую</span></span>
      <button class="text-btn" data-action="edit-games">✏ Изменить</button>
    </div>
    ${s.config.saved_games.length ? `<div class="chips">${chips}</div>` : '<p class="faint">Список пуст — введите игру и нажмите ⭐.</p>'}`;
}

function gamesEditor(s) {
  const list = s.gamesEditor;
  const rows = list
    .map(
      (g, i) => `
      <div class="editor-row">
        <input data-input="games-editor" data-arg="${i}" value="${esc(g)}" placeholder="Название игры" autocomplete="off" />
        <button class="icon-btn sm" data-action="games-move" data-arg="${i}:-1" ${i === 0 ? 'disabled' : ''} aria-label="Выше">▲</button>
        <button class="icon-btn sm" data-action="games-move" data-arg="${i}:1" ${i === list.length - 1 ? 'disabled' : ''} aria-label="Ниже">▼</button>
        <button class="icon-btn sm" data-action="games-delete" data-arg="${i}" aria-label="Удалить">🗑</button>
      </div>`,
    )
    .join('');
  return `
    <div class="editor">
      <div class="field-label">Мои игры — редактирование</div>
      ${list.length ? rows : '<p class="faint">Пока пусто — добавьте первую игру.</p>'}
      <div class="row wrap">
        <button class="btn sm" data-action="games-add">+ Добавить игру</button>
        <button class="text-btn" data-action="games-reset">↺ Стандартный набор</button>
      </div>
    </div>
    <div class="row wrap">
      <button class="btn primary" data-action="games-save">Сохранить список</button>
      <button class="btn" data-action="games-cancel">Отмена</button>
    </div>`;
}

function contentTypeCard(s) {
  const chips = contentTypesFor(s.input.mode).map(
    (t) =>
      `<button class="chip small ${s.input.contentType === t ? 'on' : ''}" data-ct-chip="${esc(t)}" ` +
      `data-action="pick-content-type" data-arg="${esc(t)}">${esc(t)}</button>`,
  ).join('');
  return `
    <section class="card">
      <h2 class="section-title">Тип контента</h2>
      <div class="chips">${chips}</div>
      <div class="field-label">…или свой вариант</div>
      <input data-input="content-type" value="${esc(s.input.contentType)}" placeholder="Свой тип контента" autocomplete="off" />
    </section>`;
}

function detailsCard(s) {
  const [title, hint] =
    s.input.mode === 'video'
      ? ['Детали видео', 'Длительность, ключевые моменты, что происходило на монтаже, фишки…']
      : ['Детали стрима', 'Цель стрима, режим, ранг, ивенты, розыгрыши, гости, новый сезон…'];
  return `
    <section class="card">
      <div class="card-head"><h2 class="section-title">${title}</h2><span class="faint">необязательно</span></div>
      <textarea data-input="details" data-autogrow rows="3" placeholder="${hint}">${esc(s.input.details)}</textarea>
    </section>`;
}

function extrasCard(s) {
  const filled = LINK_FIELDS.filter((f) => linkFilled(s.config, f.key));
  const linkChips = filled
    .map((f) => {
      const on = linkEnabled(s.config, f.key);
      return `<button class="chip small ${on ? 'on' : ''}" data-action="toggle-link" data-arg="${f.key}">${on ? '✔ ' : ''}${esc(f.label)}</button>`;
    })
    .join('');
  const sched = s.config.include_schedule;
  const schedChip = `<button class="chip small ${sched ? 'on' : ''}" data-action="toggle-schedule">${sched ? '✔ ' : ''}Расписание</button>`;
  return `
    <section class="card">
      <div class="card-head"><h2 class="section-title">В описание</h2><span class="faint">нажмите, чтобы добавить или убрать</span></div>
      <div class="chips">${linkChips}${schedChip}</div>
      ${when(
        !filled.length,
        `<p class="faint">Ссылки на соцсети добавляются в настройках.
          <button class="text-btn" data-action="open-settings">⚙ Открыть</button></p>`,
      )}
    </section>`;
}

function languageCard(s) {
  const chips = LANGUAGES.map(
    (l) =>
      `<button class="chip small ${s.config.language === l.id ? 'on' : ''}" data-action="set-language" data-arg="${l.id}">${esc(l.label)}</button>`,
  ).join('');
  return `
    <section class="card">
      <div class="card-head"><h2 class="section-title">Язык текста</h2><span class="spacer"></span><div class="chips">${chips}</div></div>
    </section>`;
}

export function canGenerate(s) {
  return isInputReady(s.input) && s.status.kind !== 'loading';
}

function generateBar(s) {
  const loading = s.status.kind === 'loading';
  const label = loading ? '<span class="spinner sm"></span> Генерирую…' : '✨ Сгенерировать';
  return `
    <div class="generate-bar">
      <button class="btn primary big" data-action="generate" data-dyn="generate" ${canGenerate(s) ? '' : 'disabled'}>${label}</button>
    </div>`;
}

// ---------------------------------------------------------------------------
// Экран «Результат»
// ---------------------------------------------------------------------------

function resultScreen(s) {
  if (s.status.kind === 'loading') return loadingCard(s);
  let html = '';
  if (s.status.kind === 'error') html += errorCard(s, s.status.view);
  if (s.result && s.result.platforms.length) html += resultsView(s);
  else if (s.status.kind !== 'error') html += emptyCard(s);
  return html;
}

function emptyCard(s) {
  if (!s.config.api_key.trim()) {
    return `
      <section class="card center">
        <div class="big-emoji">🎮</div>
        <h2 class="section-title">Сначала добавьте Gemini API Key</h2>
        <p class="dim">Ключ бесплатный и создаётся за минуту в Google AI Studio.</p>
        <div class="row wrap" style="justify-content:center">
          <button class="btn primary" data-action="open-settings">⚙ Открыть настройки</button>
        </div>
        <button class="link-btn" data-action="open-url" data-arg="${AI_STUDIO_URL}">Получить ключ в Google AI Studio</button>
      </section>`;
  }
  return `
    <section class="card center">
      <div class="big-emoji">🎮</div>
      <h2 class="section-title">Здесь появится результат</h2>
      <p class="dim">На вкладке «Стрим» выберите платформы, укажите игру и нажмите «Сгенерировать».</p>
      <p class="faint">5 названий, описание, теги и промт для превью под каждую платформу.</p>
    </section>`;
}

function loadingCard(s) {
  const names = targetPlatforms(s.input).map((id) => platformById(id)?.label).filter(Boolean).join(', ');
  return `
    <section class="card center">
      <div class="spinner"></div>
      <h2 class="section-title" style="margin-top:12px">Gemini пишет тексты…</h2>
      <p class="dim">Платформы: ${esc(names)}</p>
      <p class="faint"><span data-elapsed>${elapsedSeconds(s)}</span> с · обычно 5–20 секунд</p>
    </section>`;
}

function elapsedSeconds(s) {
  return s.status.kind === 'loading' ? Math.floor((Date.now() - s.status.started) / 1000) : 0;
}

function errorCard(s, err) {
  const ready = isInputReady(s.input);
  return `
    <section class="card error">
      <div class="error-head">
        <b>⚠ ${esc(err.title)}</b>
        <button class="icon-btn sm" data-action="dismiss-error" aria-label="Скрыть">✕</button>
      </div>
      <p class="error-msg">${esc(err.message)}</p>
      ${when(err.hint, `<p class="dim">${esc(err.hint)}</p>`)}
      <div class="row wrap">
        ${when(err.offerSettings, '<button class="btn" data-action="open-settings">⚙ Открыть настройки</button>')}
        ${when(ready, '<button class="btn" data-action="generate">↻ Повторить</button>')}
      </div>
    </section>`;
}

function copyButton(s, id, label = 'Копировать') {
  const key = `${s.activeTab}:${id}`;
  const ok = s.copied && s.copied.id === key && Date.now() - s.copied.at < COPIED_MS;
  return `<button class="btn copy ${ok ? 'ok' : ''}" data-action="copy" data-arg="${id}" data-label="${esc(label)}">${ok ? '✔ Скопировано!' : esc(label)}</button>`;
}

function resultsView(s) {
  const tabs = s.result.platforms
    .map((pc, i) => {
      const pl = platformByLabel(pc.platform);
      return `<button class="chip ${i === s.activeTab ? 'on' : ''}" ${attr('data-platform', pl?.id)} data-action="result-tab" data-arg="${i}">${esc(pc.platform)}</button>`;
    })
    .join('');
  const pc = s.result.platforms[s.activeTab];
  return `
    <div class="result-tabs">
      <div class="chips">${tabs}</div>
      ${copyButton(s, 'all', 'Копировать всё')}
    </div>
    ${titlesCard(s, pc)}${descriptionCard(s, pc)}${tagsCard(s, pc)}${previewCard(s, pc)}`;
}

function titlesCard(s, pc) {
  const rows = pc.titles
    .map(
      (t, k) => `
      <div class="title-row">
        <div class="title-text"><span class="num">${k + 1}.</span>${esc(t)}</div>
        <div class="title-meta"><span class="faint">${charCount(t)} симв.</span>${copyButton(s, `title:${k}`)}</div>
      </div>`,
    )
    .join('');
  return `
    <section class="card">
      <div class="card-head">
        <h2 class="section-title">Названия</h2><span class="faint">${pc.titles.length} вариантов</span>
        <span class="spacer"></span>${copyButton(s, 'titles', 'Все')}
      </div>
      ${rows}
    </section>`;
}

function descriptionCard(s, pc) {
  return `
    <section class="card">
      <div class="card-head">
        <h2 class="section-title">Описание</h2><span class="spacer"></span>${copyButton(s, 'description')}
      </div>
      <p class="faint" style="margin:0 0 8px">Можно отредактировать перед копированием</p>
      <textarea data-input="description" data-autogrow rows="6">${esc(pc.description)}</textarea>
    </section>`;
}

function tagsCard(s, pc) {
  const isYoutube = platformByLabel(pc.platform)?.id === 'youtube';
  const len = youtubeTagsLength(pc.tags.items);
  const counter = isYoutube
    ? `<span class="faint counter ${len > YOUTUBE_TAGS_LIMIT ? 'over' : ''}">${len} / ${YOUTUBE_TAGS_LIMIT} символов</span>`
    : '';
  const chips = pc.tags.items.map((t) => `<span class="chip static">${esc(t)}</span>`).join('');
  return `
    <section class="card">
      <div class="card-head">
        <h2 class="section-title">Теги и хэштеги</h2><span class="faint">${pc.tags.items.length} шт.</span>${counter}
      </div>
      <div class="chips">${chips}</div>
      <div class="field-label">Через запятую${isYoutube ? ' — для поля «Теги» YouTube' : ''}</div>
      <div class="line-box">${esc(pc.tags.comma_line)}</div>
      <div class="row">${copyButton(s, 'tags_comma')}</div>
      <div class="field-label">Хэштеги</div>
      <div class="line-box">${esc(pc.tags.hashtag_line)}</div>
      <div class="row">${copyButton(s, 'tags_hash')}</div>
    </section>`;
}

function imageModelOptions(selected, fetched) {
  const ids = [...IMAGE_MODEL_PRESETS.map((m) => m.id)];
  for (const m of fetched) if (!ids.includes(m)) ids.push(m);
  if (selected && !ids.includes(selected)) ids.unshift(selected);
  return ids
    .map((id) => {
      const note = imageModelNote(id);
      return `<option value="${esc(id)}" ${id === selected ? 'selected' : ''}>${esc(note ? `${id} — ${note}` : id)}</option>`;
    })
    .join('');
}

/** Блок «Превью (Nano Banana)»: промт, модель, картинка строго по кнопке. */
function previewCard(s, pc) {
  const tab = s.activeTab;
  const preview = s.previews[tab] || { status: { kind: 'idle' }, image: null };
  const loading = preview.status.kind === 'loading';
  const img = preview.image;
  const aspect = platformByLabel(pc.platform)?.aspect || '16:9';
  const hasPrompt = pc.thumbnail_prompt.trim() !== '';

  let action = '';
  if (loading) {
    action = `
      <div class="row preview-loading">
        <span class="spinner sm accent"></span>
        <span class="dim">Nano Banana рисует превью ${aspect}… <span data-preview-elapsed>${previewElapsed(preview)}</span> с</span>
      </div>`;
  } else if (!img) {
    action = `<button class="btn primary big" data-action="generate-preview" data-arg="${tab}" ${hasPrompt ? '' : 'disabled'}>🎨 Сгенерировать превью (Nano Banana)</button>`;
  }

  const err = preview.status.kind === 'error' ? preview.status.view : null;
  const errorHtml = err
    ? `
      <div class="card error inner">
        <b class="error-title">⚠ ${esc(err.title)}</b>
        <p class="error-msg">${esc(err.message)}</p>
        ${when(err.hint, `<p class="dim">${esc(err.hint)}</p>`)}
        ${when(err.offerSettings, '<div class="row wrap"><button class="btn" data-action="open-settings">⚙ Открыть настройки</button></div>')}
      </div>`
    : '';

  const imageHtml = img
    ? `
      <div class="preview-frame"><img class="preview-img" src="data:${esc(img.mime)};base64,${img.data}" alt="Превью" /></div>
      <p class="faint">${img.width}×${img.height} · ${esc(img.mime)} · ${esc(img.model)}</p>
      <div class="preview-actions">
        <button class="btn" data-action="save-preview" data-arg="${tab}">💾 Сохранить</button>
        <button class="btn" data-action="share-preview" data-arg="${tab}">📤 Поделиться</button>
        <button class="btn" data-action="generate-preview" data-arg="${tab}" ${loading ? 'disabled' : ''}>🔄 Ещё раз</button>
      </div>`
    : '';

  return `
    <section class="card">
      <div class="card-head">
        <h2 class="section-title">🍌 Превью (Nano Banana)</h2><span class="spacer"></span>${copyButton(s, 'thumb', 'Копировать промт')}
      </div>
      <p class="faint" style="margin:0 0 8px">Картинка рисуется только по кнопке. Промт (EN) можно поправить.</p>
      <textarea class="mono" data-input="thumb" data-autogrow rows="4">${esc(pc.thumbnail_prompt)}</textarea>
      <label class="field-label">Модель Nano Banana</label>
      <select data-change="pick-image-model">${imageModelOptions(s.config.image_model, s.availableImageModels)}</select>
      <div class="preview-action">${action}</div>
      <p class="faint">Формат ${aspect}. Каждая генерация расходует лимит или бюджет Gemini API.</p>
      ${errorHtml}
      ${imageHtml}
    </section>`;
}

function previewElapsed(preview) {
  return preview.status.kind === 'loading' ? Math.floor((Date.now() - preview.status.started) / 1000) : 0;
}

// ---------------------------------------------------------------------------
// Экран настроек
// ---------------------------------------------------------------------------

function settingsScreen(s) {
  const d = s.settingsDraft;
  const models = s.availableModels.length ? s.availableModels : MODEL_PRESETS;
  const options = [...new Set([d.model, ...models])]
    .filter(Boolean)
    .map((m) => `<option value="${esc(m)}" ${m === d.model ? 'selected' : ''}>${esc(m)}</option>`)
    .join('');
  const modelsInfo = s.modelsError
    ? `<p class="error-text">${esc(s.modelsError)}</p>`
    : s.availableModels.length || s.availableImageModels.length
      ? `<p class="faint">Доступно для вашего ключа: ${s.availableModels.length} текстовых, ${s.availableImageModels.length} Nano Banana</p>`
      : '';
  const langChips = LANGUAGES.map(
    (l) =>
      `<button class="chip small ${d.language === l.id ? 'on' : ''}" data-action="draft-language" data-arg="${l.id}">${esc(l.label)}</button>`,
  ).join('');
  const links = LINK_FIELDS.map((f) => {
    const filled = linkFilled(d, f.key);
    const on = filled && linkEnabled(d, f.key);
    return `
      <div class="link-row">
        <label class="check">
          <input type="checkbox" data-change="draft-link-enabled" data-arg="${f.key}" data-dyn-link="${f.key}"
            ${on ? 'checked' : ''} ${filled ? '' : 'disabled'} />
          <span>${esc(f.label)}</span>
        </label>
        <input data-input="draft-link" data-arg="${f.key}" value="${esc(d.links[f.key])}" placeholder="${esc(f.hint)}"
          inputmode="url" autocomplete="off" autocapitalize="off" spellcheck="false" />
      </div>`;
  }).join('');

  return `
    <div class="overlay" data-keep-scroll="settings">
      <header class="overlay-head">
        <button class="icon-btn" data-action="close-settings" data-arg="cancel" aria-label="Назад">←</button>
        <div class="app-title">Настройки</div>
        <button class="btn primary sm" data-action="close-settings" data-arg="save">Сохранить</button>
      </header>
      <div class="overlay-body">
        <section class="card">
          <h2 class="section-title">Gemini API</h2>
          <label class="field-label">API-ключ</label>
          <div class="row">
            <input type="${s.showKey ? 'text' : 'password'}" data-input="draft" data-arg="api_key" value="${esc(d.api_key)}"
              placeholder="AIza…" autocomplete="off" autocapitalize="off" spellcheck="false" />
            <button class="btn" data-action="toggle-key">${s.showKey ? 'Скрыть' : 'Показать'}</button>
          </div>
          <button class="link-btn" data-action="open-url" data-arg="${AI_STUDIO_URL}">Получить ключ бесплатно в Google AI Studio</button>

          <label class="field-label">Модель</label>
          <div class="row">
            <select data-change="pick-model">${options}</select>
            <button class="btn" data-action="fetch-models" ${s.modelsLoading ? 'disabled' : ''}>
              ${s.modelsLoading ? '<span class="spinner sm"></span>' : '↻ Список'}
            </button>
          </div>
          <input data-input="draft" data-arg="model" value="${esc(d.model)}" placeholder="или впишите имя модели вручную"
            autocomplete="off" autocapitalize="off" spellcheck="false" style="margin-top:8px" />
          ${modelsInfo}

          <label class="field-label">Модель картинок превью (Nano Banana)</label>
          <select data-change="draft-image-model">${imageModelOptions(d.image_model, s.availableImageModels)}</select>
          <input data-input="draft" data-arg="image_model" value="${esc(d.image_model)}"
            placeholder="или впишите ID модели вручную, например gemini-nano-banana-2.1"
            autocomplete="off" autocapitalize="off" spellcheck="false" style="margin-top:8px" />
          <p class="faint">Картинка рисуется только кнопкой в блоке «Превью» — основная генерация её не тратит.</p>
        </section>

        <section class="card">
          <h2 class="section-title">Канал</h2>
          <label class="field-label">Ник / название канала</label>
          <input data-input="draft" data-arg="channel_name" value="${esc(d.channel_name)}" placeholder="Как к вам обращаются зрители" />
          <label class="field-label">Язык генерации</label>
          <div class="chips">${langChips}</div>
        </section>

        <section class="card">
          <h2 class="section-title">Постоянные ссылки</h2>
          <p class="faint" style="margin:0 0 10px">Галочка — ссылка попадёт в описание. Пустые поля в описание не попадают.</p>
          ${links}
          <label class="field-label">Расписание стримов</label>
          <textarea data-input="draft" data-arg="schedule" data-autogrow rows="2" placeholder="Например: Пн, Ср, Пт — 20:00">${esc(d.schedule)}</textarea>
          <label class="check" style="margin-top:6px">
            <input type="checkbox" data-change="draft-include-schedule" ${d.include_schedule ? 'checked' : ''} />
            <span>Добавлять расписание в описание</span>
          </label>
          <p class="faint" data-dyn="schedule-hint" ${scheduleHintVisible(d) ? '' : 'hidden'}>
            Поле пустое — в описании будет плейсхолдер [РАСПИСАНИЕ СТРИМОВ].
          </p>
        </section>

        <p class="faint" style="text-align:center">Настройки и ключ хранятся только на этом телефоне · версия ${esc(s.version)}</p>
      </div>
    </div>`;
}

function scheduleHintVisible(d) {
  return d.include_schedule && !d.schedule.trim();
}

// ---------------------------------------------------------------------------
// Точечные обновления (без перерисовки, чтобы не закрывать клавиатуру)
// ---------------------------------------------------------------------------

/** Обновляет то, что зависит от введённого текста: кнопки и подсветку чипов. */
export function refreshDynamic(root, s) {
  const saveBtn = root.querySelector('[data-dyn="save-game"]');
  if (saveBtn) saveBtn.disabled = !canSaveGame(s);
  const genBtn = root.querySelector('[data-dyn="generate"]');
  if (genBtn) genBtn.disabled = !canGenerate(s);
  const ideaHint = root.querySelector('[data-dyn="idea-hint"]');
  if (ideaHint) ideaHint.hidden = s.input.videoIdea.trim() !== '';
  const genPreview = root.querySelector('.preview-action [data-action="generate-preview"]');
  const pc = s.result?.platforms[s.activeTab];
  if (genPreview && pc) genPreview.disabled = !pc.thumbnail_prompt.trim();
  root.querySelectorAll('[data-game-chip]').forEach((el) => {
    el.classList.toggle('on', sameGame(el.dataset.gameChip, s.input.game));
  });
  root.querySelectorAll('[data-ct-chip]').forEach((el) => {
    el.classList.toggle('on', el.dataset.ctChip === s.input.contentType);
  });
  const d = s.settingsDraft;
  if (d) {
    root.querySelectorAll('[data-dyn-link]').forEach((el) => {
      const key = el.dataset.dynLink;
      const filled = linkFilled(d, key);
      el.disabled = !filled;
      el.checked = filled && linkEnabled(d, key);
    });
    const hint = root.querySelector('[data-dyn="schedule-hint"]');
    if (hint) hint.hidden = !scheduleHintVisible(d);
  }
}

/** Обновляет надписи «Копировать» / «✔ Скопировано!». */
export function refreshCopied(root, s) {
  root.querySelectorAll('[data-action="copy"]').forEach((el) => {
    const key = `${s.activeTab}:${el.dataset.arg}`;
    const ok = s.copied && s.copied.id === key && Date.now() - s.copied.at < COPIED_MS;
    el.classList.toggle('ok', !!ok);
    el.textContent = ok ? '✔ Скопировано!' : el.dataset.label;
  });
}

export function updateElapsed(root, s) {
  const el = root.querySelector('[data-elapsed]');
  if (el) el.textContent = String(elapsedSeconds(s));
  const pe = root.querySelector('[data-preview-elapsed]');
  const preview = s.previews[s.activeTab];
  if (pe && preview) pe.textContent = String(previewElapsed(preview));
}

/** Высота текстовых полей под содержимое. */
export function autoGrow(el) {
  el.style.height = 'auto';
  el.style.height = `${el.scrollHeight + 2}px`;
}

export function afterRender(root) {
  root.querySelectorAll('textarea[data-autogrow]').forEach(autoGrow);
}

let toastTimer = null;
export function showToast(text, isError = false) {
  const el = document.getElementById('toast');
  if (!el) return;
  el.textContent = text;
  el.classList.toggle('error', isError);
  el.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('show'), 2600);
}
