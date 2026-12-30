const CONFIG_KEY = 'jitori_config';

const DEFAULT_CONFIG = {
  url: 'http://127.0.0.1:8765',
  deckName: '',
  noteType: '',
  fields: {
    sentence: '',
    translation: '',
    word: '',
    wordDefinition: '',
    audio: ''
  },
  highlightTargetWord: false
};

function defaultConfig() {
  return {
    ...DEFAULT_CONFIG,
    fields: { ...DEFAULT_CONFIG.fields }
  };
}

function normalizeConfig(raw) {
  const config = defaultConfig();
  if (!raw || typeof raw !== 'object') return config;
  if (typeof raw.url === 'string') config.url = raw.url;
  if (typeof raw.deckName === 'string') config.deckName = raw.deckName;
  if (typeof raw.noteType === 'string') config.noteType = raw.noteType;
  if (typeof raw.highlightTargetWord === 'boolean') config.highlightTargetWord = raw.highlightTargetWord;
  if (raw.fields && typeof raw.fields === 'object') {
    for (const key of Object.keys(config.fields)) {
      if (typeof raw.fields[key] === 'string') config.fields[key] = raw.fields[key];
    }
  }
  return config;
}

function loadConfig() {
  try {
    const raw = localStorage.getItem(CONFIG_KEY);
    return normalizeConfig(raw ? JSON.parse(raw) : null);
  } catch {
    return defaultConfig();
  }
}

function saveConfig(config) {
  try {
    localStorage.setItem(CONFIG_KEY, JSON.stringify(config));
  } catch {
    return;
  }
}

function buildNoteFields(config, note) {
  const fields = {};
  if (config.fields.sentence) fields[config.fields.sentence] = note.sentence;
  if (config.fields.translation) fields[config.fields.translation] = note.translation;
  if (config.fields.word) fields[config.fields.word] = note.word;
  if (config.fields.wordDefinition) fields[config.fields.wordDefinition] = note.wordDefinition;
  return fields;
}

function buildAddNote(config, note) {
  const payload = {
    deckName: config.deckName,
    modelName: config.noteType,
    fields: buildNoteFields(config, note)
  };
  if (config.fields.audio && note.audioUrl && note.audioFilename) {
    payload.audio = [{
      url: note.audioUrl,
      filename: note.audioFilename,
      fields: [config.fields.audio]
    }];
  }
  return payload;
}

function buildDuplicateQuery(config, word) {
  return `deck:"${config.deckName}" "${config.fields.word}:${word}"`;
}

function noteFromButton(button, config) {
  const data = button.dataset;
  const useHighlight = config.highlightTargetWord && data.sentenceHighlighted;
  return {
    sentence: useHighlight ? data.sentenceHighlighted : (data.sentence || ''),
    translation: data.translation || '',
    word: data.word || '',
    wordDefinition: data.wordDefinition || '',
    audioUrl: data.audioUrl || '',
    audioFilename: data.audioFilename || ''
  };
}

function errorMessage(error) {
  return error instanceof Error ? error.message : String(error || 'Request failed.');
}

function endpoint(url) {
  return url.trim().replace(/\/+$/, '');
}

async function ankiRequest(config, action, params) {
  const response = await fetch(endpoint(config.url), {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ action, version: 6, params })
  });
  if (!response.ok) {
    throw new Error(`AnkiConnect error: ${response.status} ${response.statusText}`);
  }
  const data = await response.json();
  if (data.error) throw new Error(data.error);
  return data.result;
}

function init() {
  const ankiUrl = document.getElementById('anki-url');
  if (!ankiUrl) {
    initAudio();
    initDialogs();
    initExport();
    return;
  }

  const els = {
    url: ankiUrl,
    deck: document.getElementById('anki-deck'),
    noteType: document.getElementById('anki-note-type'),
    refresh: document.getElementById('anki-refresh'),
    connected: document.getElementById('anki-connected'),
    offline: document.getElementById('anki-offline'),
    offlineInfo: document.getElementById('anki-offline-info'),
    mapping: document.getElementById('anki-mapping'),
    highlight: document.getElementById('highlight-target-word'),
    save: document.getElementById('anki-save'),
    saveLabel: document.getElementById('anki-save-label')
  };
  const fieldSelects = {};
  for (const select of document.querySelectorAll('[data-field]')) {
    fieldSelects[select.dataset.field] = select;
  }
  const prompt = document.getElementById('duplicate-dialog');
  const duplicateConfirm = document.getElementById('duplicate-confirm');
  const statusLine = document.getElementById('app-status');
  const errorLine = document.getElementById('app-error');

  let config = loadConfig();
  let hydrated = false;
  let pending = null;

  function showStatus(message) {
    if (!statusLine) return;
    statusLine.textContent = message;
    statusLine.hidden = false;
    if (errorLine) errorLine.hidden = true;
  }

  function showError(message) {
    if (!errorLine) return;
    errorLine.textContent = message;
    errorLine.hidden = false;
    if (statusLine) statusLine.hidden = true;
  }

  function clearMessages() {
    if (statusLine) {
      statusLine.textContent = '';
      statusLine.hidden = true;
    }
    if (errorLine) {
      errorLine.textContent = '';
      errorLine.hidden = true;
    }
  }

  function persist() {
    saveConfig(config);
  }

  function readConfigFromInputs() {
    config.url = els.url.value.trim() || DEFAULT_CONFIG.url;
    config.highlightTargetWord = els.highlight.checked;
    return config;
  }

  function updateControls() {
    els.url.value = config.url;
    els.highlight.checked = config.highlightTargetWord;
    for (const [key, select] of Object.entries(fieldSelects)) {
      select.value = config.fields[key] || '';
    }
  }

  function fillSelect(select, options, placeholder, value) {
    select.replaceChildren();
    const first = document.createElement('option');
    first.value = '';
    first.textContent = placeholder;
    select.append(first);
    for (const option of options) {
      const element = document.createElement('option');
      element.value = option;
      element.textContent = option;
      select.append(element);
    }
    select.value = options.includes(value) ? value : '';
    return select.value;
  }

  function setConnected(connected) {
    els.connected.hidden = !connected;
    els.offline.hidden = connected;
    els.offlineInfo.hidden = connected || !hydrated;
    els.deck.disabled = !connected;
    els.noteType.disabled = !connected;
  }

  async function loadAnkiFields(noteType, restore) {
    if (!noteType) {
      els.mapping.hidden = true;
      return;
    }
    const fields = await ankiRequest(config, 'modelFieldNames', { modelName: noteType }).catch(() => []);
    els.mapping.hidden = fields.length === 0;
    for (const [key, select] of Object.entries(fieldSelects)) {
      const selected = fillSelect(select, fields, '-- None --', restore ? config.fields[key] : '');
      config.fields[key] = selected;
    }
    persist();
  }

  async function loadAnkiData(restore) {
    const [decks, noteTypes] = await Promise.all([
      ankiRequest(config, 'deckNames').catch(() => []),
      ankiRequest(config, 'modelNames').catch(() => [])
    ]);
    const savedDeck = config.deckName;
    const savedNoteType = config.noteType;
    const deck = fillSelect(els.deck, decks, 'Select a deck', savedDeck);
    const noteType = fillSelect(els.noteType, noteTypes, 'Select a note type', savedNoteType);
    if (restore) {
      config.deckName = deck;
      config.noteType = noteType;
    }
    await loadAnkiFields(config.noteType, restore);
    if (restore) persist();
  }

  async function checkConnection() {
    els.refresh.disabled = true;
    els.refresh.classList.add('is-loading');
    readConfigFromInputs();
    persist();
    let connected = false;
    try {
      const version = await ankiRequest(config, 'version');
      connected = typeof version === 'number';
    } catch {
      connected = false;
    }
    setConnected(connected);
    if (connected) {
      await loadAnkiData(true);
    } else {
      els.mapping.hidden = true;
      fillSelect(els.deck, [], 'Select a deck', '');
      fillSelect(els.noteType, [], 'Select a note type', '');
    }
    els.refresh.disabled = false;
    els.refresh.classList.remove('is-loading');
  }

  async function addCard(note) {
    await ankiRequest(config, 'guiAddCards', { note: buildAddNote(config, note) });
  }

  function setButtonLoading(button, loading) {
    if (!button) return;
    button.disabled = loading;
    button.classList.toggle('is-loading', loading);
    const label = button.querySelector('.export-label');
    if (label) label.textContent = loading ? 'Exporting' : 'Export to Anki';
  }

  async function exportButton(button) {
    clearMessages();
    readConfigFromInputs();
    if (!config.deckName || !config.noteType) {
      showError('Set your Anki deck and note type before exporting.');
      return;
    }
    const note = noteFromButton(button, config);
    setButtonLoading(button, true);
    try {
      const duplicates = await ankiRequest(config, 'findNotes', { query: buildDuplicateQuery(config, note.word) }).catch(() => []);
      if (duplicates && duplicates.length > 0) {
        pending = { note, button };
        setButtonLoading(button, false);
        prompt.showModal();
        return;
      }
      await addCard(note);
      showStatus('Anki Add window opened.');
    } catch (error) {
      showError(errorMessage(error));
    } finally {
      if (!prompt.open) setButtonLoading(button, false);
    }
  }

  els.url.addEventListener('change', () => {
    readConfigFromInputs();
    persist();
    checkConnection();
  });
  els.refresh.addEventListener('click', checkConnection);
  els.deck.addEventListener('change', () => {
    config.deckName = els.deck.value;
    persist();
  });
  els.noteType.addEventListener('change', async () => {
    config.noteType = els.noteType.value;
    persist();
    await loadAnkiFields(config.noteType, false);
  });
  for (const [key, select] of Object.entries(fieldSelects)) {
    select.addEventListener('change', () => {
      config.fields[key] = select.value;
      persist();
    });
  }
  els.highlight.addEventListener('change', () => {
    readConfigFromInputs();
    persist();
  });
  els.save.addEventListener('click', () => {
    readConfigFromInputs();
    persist();
    els.save.disabled = true;
    els.saveLabel.textContent = 'Saving...';
    setTimeout(() => {
      els.save.disabled = false;
      els.saveLabel.textContent = 'Save';
    }, 350);
  });

  document.addEventListener('click', (event) => {
    const button = event.target.closest('[data-export="sentence"], [data-export="word"]');
    if (!button || button.disabled) return;
    exportButton(button);
  });

  duplicateConfirm.addEventListener('click', async () => {
    const current = pending;
    pending = null;
    prompt.close();
    if (!current) return;
    setButtonLoading(current.button, true);
    try {
      await addCard(current.note);
      showStatus('Anki Add window opened.');
    } catch (error) {
      showError(errorMessage(error));
    } finally {
      setButtonLoading(current.button, false);
    }
  });
  prompt.addEventListener('close', () => {
    pending = null;
  });

  async function start() {
    updateControls();
    config = readConfigFromInputs();
    await checkConnection();
    hydrated = true;
    els.offlineInfo.hidden = els.offline.hidden;
  }

  start();
  initAudio();
  initDialogs();
}

function initAudio() {
  const statusLine = document.getElementById('app-status');
  const errorLine = document.getElementById('app-error');
  let player = null;
  let active = null;

  function stop() {
    if (player) {
      player.pause();
      try {
        player.currentTime = 0;
      } catch {
        player = null;
      }
    }
    if (active) {
      active.classList.remove('is-playing');
      active.setAttribute('aria-pressed', 'false');
      const label = active.querySelector('.play-label');
      if (label) label.textContent = 'Play audio';
    }
    player = null;
    active = null;
  }

  document.addEventListener('click', async (event) => {
    const button = event.target.closest('.play-btn');
    if (!button) return;
    if (active === button) {
      stop();
      return;
    }
    stop();
    if (statusLine) statusLine.hidden = true;
    if (errorLine) errorLine.hidden = true;

    const audioUrl = button.dataset.audioUrl;
    if (!audioUrl) return;
    const next = new Audio(audioUrl);
    player = next;
    active = button;
    button.classList.add('is-playing');
    button.setAttribute('aria-pressed', 'true');
    const label = button.querySelector('.play-label');
    if (label) label.textContent = 'Pause';

    next.addEventListener('ended', () => {
      if (active === button) stop();
    });
    next.addEventListener('error', () => {
      if (active !== button) return;
      if (errorLine) {
        errorLine.textContent = 'Failed to play audio.';
        errorLine.hidden = false;
      }
      stop();
    });
    try {
      await next.play();
    } catch {
      if (active === button) {
        if (errorLine) {
          errorLine.textContent = 'Playback was blocked by the browser. Try clicking again.';
          errorLine.hidden = false;
        }
        stop();
      }
    }
  });
}

function initDialogs() {
  const kanjiDialog = document.getElementById('kanji-dialog');
  const kanjiContent = document.getElementById('kanji-dialog-content');

  document.addEventListener('click', (event) => {
    const close = event.target.closest('[data-close-dialog]');
    if (close) {
      const dialog = close.closest('dialog');
      if (dialog) dialog.close();
      return;
    }
    const dialog = event.target.closest('dialog');
    if (dialog && event.target === dialog) dialog.close();
  });

  document.addEventListener('click', async (event) => {
    const link = event.target.closest('a[data-kanji-link]');
    if (!link || !kanjiDialog || !kanjiContent || typeof kanjiDialog.showModal !== 'function') return;
    event.preventDefault();
    if (!kanjiDialog.open) kanjiDialog.showModal();
    kanjiContent.innerHTML = '<div class="kanji-popup-header"><h3>Kanji details</h3><form method="dialog"><button class="close-btn" aria-label="Close kanji details"><svg class="icon icon-sm"><use href="#i-x"></use></svg></button></form></div><div class="popup-loading"><svg class="icon icon-lg spinner"><use href="#i-loader"></use></svg><p>Loading kanji entry...</p></div>';
    try {
      const response = await fetch(`${link.href}?fragment=1`, { headers: { Accept: 'text/html' } });
      if (!response.ok) throw new Error('Kanji lookup failed.');
      kanjiContent.innerHTML = await response.text();
    } catch {
      kanjiContent.innerHTML = '<div class="kanji-popup-header"><h3>Kanji details</h3><form method="dialog"><button class="close-btn" aria-label="Close kanji details"><svg class="icon icon-sm"><use href="#i-x"></use></svg></button></form></div><div class="popup-error"><svg class="icon icon-lg"><use href="#i-search-x"></use></svg><p>Kanji lookup failed.</p></div>';
    }
  });
}

if (typeof document !== 'undefined') init();
