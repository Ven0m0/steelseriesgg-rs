// Keyboard page: the on-board profile of one config slot, edited as a whole and written with one Write. Key bindings,
// META bindings, actuation, dual actuation, Rapid Trigger, Key Guard, Rapid Tap and the lock/META colours. It reads the slot from the board,
// sets actuation live, and saves the slot through the gated `ssgg onboard gen3-write`; every write is [EXPERIMENTAL].
// Like lighting.js it appears only when `ssgg-gui` served the page and the keyboard can run the profile commands;
// otherwise the page keeps the profile file editor (app.js). Plain script (not a module) for the same reason app.js is.
'use strict';

(function () {
  const RELEASE_MODES = [[0, 'Off'], [2, 'Rapid Trigger'], [3, 'Key Guard [EXPERIMENTAL]']];
  // GG's Rapid Tap modes and the number its front end sends for each (app.asar RAPID_TAP_MODE_*, read statically
  // 2026-12-13; modes 1-3 and release mode 3 seen in a GG-written slot, 0x1628 fw 1.19.7). "Report both keys" is the separate checkbox.
  const RAPID_TAP_MODES = [[0, 'Last Input Priority'], [1, 'Priority Key 1'], [2, 'Priority Key 2'], [3, 'Neutral']];
  const MIXED = 'mixed';
  // All-zero thresholds: the board has no second actuation point for the key.
  const SECOND_OFF = 'raw:0:0';
  const SUBTABS = [['bindings', 'Key bindings'], ['meta', 'Meta bindings'], ['actuation', 'Actuation'], ['dual', 'Dual actuation'], ['rapid', 'Rapid Trigger'], ['tap', 'Rapid Tap [EXPERIMENTAL]'], ['profile', 'Profile']];
  const BIND_SUBS = { bindings: 'button_mappings', meta: 'button_meta_mappings' };
  // protection_dist_10 (Key Guard distance) has no control here: GG's front end has none either. It is listed so an
  // opened file that changes it shows in Changes.
  const ANALOG_LABELS = { release_mode: 'release mode', adaptive_dist_10: 'Rapid Trigger sensitivity', protection_dist_10: 'Key Guard distance' };
  const modeText = (m) => (RELEASE_MODES.find(([v]) => v === m) || [0, `mode ${m}`])[1];
  const ANALOG_FIELDS = ['actuation', 'second_actuation', 'release_mode', 'adaptive_dist_10', 'protection_dist_10'];
  // Actions a binding cannot be edited into: shown as they are and kept.
  const READ_ONLY = /^(raw|macro|external|cpi)/;
  // GG "Keyboard Functions" (function 0x62 plus a code byte): [text, label, short label]. From GG's UI table for
  // this board, 2026-12-13; writes untested from ssgg.
  const KEYBOARD_FUNCTIONS = [
    ['raw:62:01,00,00,00', 'Switch Profile', 'Profile'],
    ['raw:62:02,01,00,00', 'Toggle Recording', 'Rec'],
    ['raw:62:03,01,00,00', 'Brightness Down', 'Bright-'],
    ['raw:62:04,01,00,00', 'Brightness Up', 'Bright+'],
    ['raw:62:05,00,00,00', 'Windows Key Lock', 'WinLock'],
    ['raw:62:06,00,00,00', 'Actuation Level Down', 'Act-'],
    ['raw:62:07,00,00,00', 'Actuation Level Up', 'Act+'],
    ['raw:62:08,00,00,00', 'Toggle Rapid Trigger', 'RT'],
    ['raw:62:0A,00,00,00', 'Toggle Rapid Tap', 'RTap'],
  ];
  const editable = (text) => !READ_ONLY.test(text) || KEYBOARD_FUNCTIONS.some(([t]) => t === text);
  // GG writes `FF FF` when it removes a key's second actuation point.
  const secondOff = (s) => s === SECOND_OFF || s === 'raw:255:255';

  // Tenths of a mm for a profile actuation entry ("1.8" -> 18); null for a raw pair outside GG's table.
  function tenthsOf(text) {
    const match = /^(\d+)\.(\d)$/.exec(String(text));
    return match ? Number(match[1]) * 10 + Number(match[2]) : null;
  }

  function actuationText(tenths) {
    return `${Math.floor(tenths / 10)}.${tenths % 10}`;
  }

  // The one value the selected keys share, MIXED when they differ, null with nothing selected.
  function common(values) {
    if (!values.length) return null;
    return values.every((v) => v === values[0]) ? values[0] : MIXED;
  }

  const hexByte = (n) => n.toString(16).toUpperCase().padStart(2, '0');

  // The live request for the edited slot: one frame for every analog key, so the board needs no saved frame. Null
  // when a key holds a raw pair outside GG's table, which a live frame cannot carry.
  function liveBody(profile, analogHids) {
    const keys = {};
    for (const [i, hid] of analogHids.entries()) {
      if (!hid) continue;
      const tenths = tenthsOf(profile.actuation[i]);
      if (tenths === null) return null;
      keys[hid] = tenths;
    }
    return { layer: 0, keys };
  }

  // The actions a binding can be set to, as [text, label] pairs in the grammar of `ssgg keymap` (KeyAction).
  function actionOptions(app) {
    const keys = Object.keys(app.KEY_NAMES).map(Number).filter((h) => h < 0x100).sort((a, b) => a - b);
    return [
      ['unbound', 'Unbound'],
      ['meta', 'SteelSeries (META) key'],
      ...[1, 2, 3, 4, 5, 6, 7, 8].map((n) => [`mouse:${n}`, `Mouse button ${n}`]),
      ['wheel:up', 'Wheel up'], ['wheel:down', 'Wheel down'], ['pan:left', 'Pan left'], ['pan:right', 'Pan right'],
      ...KEYBOARD_FUNCTIONS.map(([text, label]) => [text, `${label} (keyboard function)`]),
      ...Object.keys(app.MEDIA_NAMES).map(Number).map((code) => [`consumer:0x${hexByte(code)}`, app.MEDIA_NAMES[code]]),
      ...keys.map((h) => [`key:0x${hexByte(h)}`, `${app.KEY_NAMES[h]} (0x${hexByte(h)})`]),
    ];
  }

  // A short name for the label under a cap.
  function actionLabel(app, text) {
    const known = KEYBOARD_FUNCTIONS.find(([t]) => t === text);
    if (known) return known[2];
    const [kind, arg = ''] = String(text).split(':');
    let label = text;
    if (text === 'unbound') label = '-';
    else if (text === 'meta') label = 'META';
    else if (kind === 'key') label = app.KEY_NAMES[parseInt(arg, 16)] ?? arg;
    else if (kind === 'mouse') label = `M${arg}`;
    else if (kind === 'consumer') label = (app.MEDIA_NAMES[parseInt(arg, 16)] ?? arg).replace('Media ', '');
    else if (kind === 'wheel' || kind === 'pan') label = `${kind} ${arg}`;
    return label.length > 8 ? `${label.slice(0, 7)}.` : label;
  }

  const rgbText = (rgb) => `#${rgb.map((v) => Number(v).toString(16).padStart(2, '0')).join('')}`;
  const rgbOf = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

  // Every difference between the slot as read and the edited profile: { hid, text } with `hid` null for the profile
  // itself. Bindings are listed by the physical key; the analog fields by the analog key of their slot.
  function describeChanges(app, original, edited, analogHids) {
    const out = [];
    const push = (hid, what, from, to) => out.push({ hid, text: `${hid ? app.keyName(hid) : 'Profile'}: ${what} ${from} -> ${to}` });
    if (original.name !== edited.name) push(null, 'name', JSON.stringify(original.name), JSON.stringify(edited.name));
    for (const field of ['lock_keys_color', 'meta_keys_color']) {
      const from = (original.lighting || {})[field];
      const to = (edited.lighting || {})[field];
      if (!same(from, to)) push(null, field === 'lock_keys_color' ? 'lock key colour' : 'META key colour', rgbText(from), rgbText(to));
    }
    for (const [field, what] of [['protection_dur_ms', 'Key Guard duration (ms)'], ['rapid_tap_enable', 'Rapid Tap enabled']]) {
      if (!same(original[field], edited[field])) push(null, what, original[field], edited[field]);
    }
    // All stored pairs, so a pair 6-10 changed by an opened file is listed too.
    const pairText = (p) => (p ? `${p.hid1 ? app.keyName(p.hid1) : '-'}+${p.hid2 ? app.keyName(p.hid2) : '-'} ${(RAPID_TAP_MODES.find(([v]) => v === p.mode) || [0, `mode ${p.mode}`])[1]}${p.report_both ? ' + both keys' : ''}` : '-');
    (edited.rapid_tap || []).forEach((pair, i) => {
      const before = (original.rapid_tap || [])[i];
      if (!same(before, pair)) push(null, `Rapid Tap pair ${i + 1}`, pairText(before), pairText(pair));
    });
    for (const [table, what] of [['button_mappings', 'binding'], ['button_meta_mappings', 'META binding']]) {
      (edited[table] || []).forEach((entry, i) => {
        const before = (original[table] || [])[i];
        if (before && before.key !== entry.key) push(parseInt(entry.hid, 16), what, before.key, entry.key);
      });
    }
    analogHids.forEach((hid, i) => {
      if (!hid) return;
      const fields = [...ANALOG_FIELDS.map((f) => [f, ANALOG_LABELS[f] || f.replace(/_/g, ' ')]), ['ma_mappings', 'second action']];
      for (const [field, what] of fields) {
        const from = field === 'ma_mappings' ? ((original[field] || [])[i] || {}).key : (original[field] || [])[i];
        const to = field === 'ma_mappings' ? ((edited[field] || [])[i] || {}).key : (edited[field] || [])[i];
        if (!same(from, to)) push(hid, what, field === 'release_mode' ? modeText(from) : from, field === 'release_mode' ? modeText(to) : to);
      }
    });
    return out;
  }

  // The physical keys with a difference, for the `edited` mark on the board.
  function changedKeys(original, edited, analogHids, app) {
    const keyApp = app || { keyName: String };
    return [...new Set(describeChanges(keyApp, original, edited, analogHids).map((c) => c.hid).filter(Boolean))];
  }

  // A Gen3 profile file as `ssgg onboard gen3-read` and this page write it.
  function isGen3(doc) {
    return Boolean(doc) && typeof doc === 'object' && Array.isArray(doc.button_mappings) && Array.isArray(doc.actuation) && 'device_profile_schema' in doc;
  }

  // Why a Gen3 file cannot replace `original` (the slot as read), or null when it can: every table the page edits must
  // be there with the same length and, for the binding tables, the same key order.
  function fileProblem(doc, original) {
    const tables = ['button_mappings', 'button_meta_mappings', 'ma_mappings', ...ANALOG_FIELDS];
    for (const table of tables) {
      if (!Array.isArray(doc[table]) || doc[table].length !== (original[table] || []).length) return `${table} does not have ${(original[table] || []).length} entries`;
    }
    for (const table of ['button_mappings', 'button_meta_mappings', 'ma_mappings']) {
      if (doc[table].some((b, i) => !b || String(b.hid).toLowerCase() !== String(original[table][i].hid).toLowerCase() || typeof b.key !== 'string')) return `${table} lists other keys than the keyboard's table`;
    }
    if (Array.isArray(original.rapid_tap) && (!Array.isArray(doc.rapid_tap) || doc.rapid_tap.length !== original.rapid_tap.length)) return `rapid_tap does not have ${original.rapid_tap.length} pairs`;
    if (Array.isArray(doc.rapid_tap) && doc.rapid_tap.some((p) => !p || !Number.isInteger(p.hid1) || !Number.isInteger(p.hid2) || !Number.isInteger(p.mode))) return 'a rapid_tap pair lacks hid1, hid2 or mode';
    const colours = doc.lighting;
    if (!colours || ![colours.lock_keys_color, colours.meta_keys_color].every((c) => Array.isArray(c) && c.length === 3 && c.every((v) => Number.isInteger(v) && v >= 0 && v <= 255))) return 'lighting has no lock and META colours';
    if (typeof doc.name !== 'string') return 'name is missing';
    return null;
  }

  // Why the Rapid Tap pairs would not work as GG defines them (empty list = fine): only the pairs the page shows count.
  // Each key must be in one pair, and a key with Key Guard, a second point or a macro binding cannot be in a pair.
  function tapProblems(app, profile, analogHids) {
    const out = [];
    const owner = new Map();
    const binding = (hid) => (profile.button_mappings || []).find((e) => parseInt(e.hid, 16) === hid);
    (profile.rapid_tap || []).slice(0, app.RAPID_TAP_MAX_PAIRS).forEach((p, n) => {
      if (!p || (!p.hid1 && !p.hid2)) return;
      const tag = `Pair ${n + 1}`;
      if (!p.hid1 || !p.hid2) out.push(`${tag}: needs two keys`);
      for (const hid of [p.hid1, p.hid2]) {
        if (!hid) continue;
        const name = app.keyName(hid);
        if (!owner.has(hid)) owner.set(hid, n + 1);
        else out.push(owner.get(hid) === n + 1 ? `${tag}: ${name} is used twice` : `${tag}: ${name} is also in pair ${owner.get(hid)}`);
        const i = analogHids.indexOf(hid);
        if (i >= 0 && profile.release_mode[i] === 3) out.push(`${tag}: ${name} has Key Guard`);
        if (i >= 0 && !secondOff(profile.second_actuation[i])) out.push(`${tag}: ${name} has a second actuation point`);
        const b = binding(hid);
        if (b && /^macro/.test(b.key)) out.push(`${tag}: ${name} is bound to a macro`);
      }
    });
    return out;
  }

  // Options a select got for a stored value outside its table (marked data-extra) go when another slot is shown.
  function dropExtras(select) {
    for (const o of [...select.querySelectorAll('option')]) if (o.getAttribute('data-extra') !== null) o.remove();
  }

  // A binding picker: a search box over a list of actions. `set` shows the value the selected keys share.
  function actionPicker(app, id, onPick) {
    const { el } = app;
    const options = actionOptions(app);
    const filter = el('input', { type: 'text', id: `${id}Filter`, placeholder: 'Search keys and actions', spellcheck: 'false', autocomplete: 'off' });
    const select = el('select', { id, size: 7, 'aria-label': 'Action' });
    const note = el('p', { class: 'kbe-readonly' });
    const fill = () => {
      const words = filter.value.trim().toLowerCase();
      select.replaceChildren(...options
        .filter(([text, label]) => !words || `${label} ${text}`.toLowerCase().includes(words))
        .map(([text, label]) => el('option', { value: text, text: label })));
    };
    filter.addEventListener('input', fill);
    select.addEventListener('change', () => { if (select.value) onPick(select.value); });
    fill();
    const node = el('div', {}, [filter, select, note]);
    return {
      node,
      controls: [filter, select],
      // `value` is an action text, MIXED, or null for no key; read-only actions lock the list and are named.
      set(value) {
        const locked = typeof value === 'string' && value !== MIXED && !editable(value);
        select.value = value === null || value === MIXED || locked ? '' : value;
        note.textContent = value === MIXED ? 'The selected keys differ.' : locked ? `${value}: kept as it is, this page does not edit it.` : '';
        return locked;
      },
    };
  }

  // `request` is SsggLive.call; the selftest passes a stub server.
  async function mount(doc, request) {
    const live = globalThis.SsggLive;
    const app = globalThis.SsggProfileApp;
    const shell = globalThis.SsggShell;
    const root = doc.getElementById('kbMount');
    const tabs = doc.getElementById('viewTabs');
    const token = live && live.tokenFrom(doc);
    if (!app || !shell || !root || !tabs || !token) return false;
    const send = request || live.call;
    let info;
    try {
      const status = await send(token, '/api/status');
      if (!status.keyboard) return false;
      info = await send(token, '/api/keyboard');
    } catch {
      return false;
    }
    const caps = info.capabilities || {};
    if (!caps.can_read_profile || !Array.isArray(info.analog_hids) || !info.analog_hids.length) return false;

    const { el } = app;
    const status = (text, kind) => shell.status(text, kind, doc);
    const analogHids = info.analog_hids;
    const slotOf = new Map(analogHids.map((hid, i) => [hid, i]).filter(([hid]) => hid));
    const analog = app.LAYOUT.filter((k) => slotOf.has(k.hid));
    const right = analog.length ? Math.max(...analog.map((k) => k.x + k.w)) : 0;
    const drawn = app.LAYOUT.filter((k) => k.x + k.w <= right);
    const drawnHids = new Set(drawn.map((k) => k.hid));
    const legacy = doc.getElementById('keyboardView');
    const legacyBack = doc.getElementById('legacyBack');

    let original = null;
    let profile = null;
    // The slot `original` came from: a Write always goes there, whatever the radios show now.
    let loadedSlot = null;
    let shownSlot = 0;
    let sub = 'bindings';
    let selected = new Set();
    let bindOf = new Map();
    let picker = null;
    const controls = [];
    const capLabels = new Map();

    function track(node) {
      controls.push(node);
      return node;
    }
    const button = (label, onClick, cls = 'btn', extra = {}) => {
      const b = track(el('button', { type: 'button', class: cls, text: label, ...extra }));
      b.addEventListener('click', onClick);
      return b;
    };
    const input = (attrs) => track(el('input', attrs));
    const row = (label, id, ...nodes) => el('div', { class: 'kbe-row' }, [el('label', { for: id, text: label }), ...nodes]);
    const entry = (table, hid) => (profile[table] || [])[bindOf.get(hid)];
    const dirtyCount = () => (profile ? describeChanges(app, original, profile, analogHids).length : 0);

    // --- board: the keys up to the right edge of the analog ones; which are selectable depends on the sub-tab ---
    const boardHost = el('div', { class: 'kbe-board' });
    function pickable() {
      if (!profile) return new Set();
      if (BIND_SUBS[sub]) return new Set([...bindOf.keys()].filter((hid) => drawnHids.has(hid)));
      return new Set(slotOf.keys());
    }
    function rebuildBoard() {
      const ok = pickable();
      picker = live.keyBoard(app, doc, drawn, (hid) => ok.has(hid), (next) => { selected = next; show(); });
      capLabels.clear();
      for (const [hid, group] of picker.caps) {
        const rect = group.children[0];
        const text = app.svg('text', {
          x: Number(rect.getAttribute('x')) + Number(rect.getAttribute('width')) / 2,
          y: Number(rect.getAttribute('y')) + Number(rect.getAttribute('height')) - 5,
          class: 'kb-sub',
        });
        group.appendChild(text);
        capLabels.set(hid, text);
      }
      boardHost.replaceChildren(picker.board);
      picker.select([...selected]);
    }

    // The label under a cap for the current sub-tab: where the key goes, how deep it fires, what it does.
    function capText(hid) {
      if (!profile) return '';
      const table = BIND_SUBS[sub];
      if (table) {
        const e = entry(table, hid);
        if (!e) return '';
        return e.key === (table === 'button_mappings' ? `key:0x${hexByte(hid)}` : 'unbound') ? '' : actionLabel(app, e.key);
      }
      const i = slotOf.get(hid);
      if (sub === 'actuation') return tenthsOf(profile.actuation[i]) === null ? 'raw' : `${profile.actuation[i]}`;
      if (sub === 'dual') {
        const second = profile.second_actuation[i];
        const action = (profile.ma_mappings[i] || {}).key;
        const mm = secondOff(second) ? '' : `${second}`;
        return action && action !== 'unbound' ? `${mm}>${actionLabel(app, action)}`.slice(0, 8) : mm;
      }
      if (sub === 'rapid') return profile.release_mode[i] === 2 ? `RT ${profile.adaptive_dist_10[i]}` : profile.release_mode[i] === 3 ? 'KG' : '';
      if (sub === 'tap') {
        const n = (profile.rapid_tap || []).slice(0, app.RAPID_TAP_MAX_PAIRS).findIndex((p) => p.hid1 === hid || p.hid2 === hid);
        return n < 0 ? '' : `T${n + 1}`;
      }
      return '';
    }

    // --- config ---
    const radios = [0, 1, 2, 3, 4].map((n) => {
      const radio = track(el('input', { type: 'radio', name: 'kbConfig', id: `kbCfg${n}`, value: String(n) }));
      radio.addEventListener('change', () => { if (radio.checked) switchSlot(n); });
      return { n, radio, label: el('label', { class: 'cfg-radio' }, [radio, el('span', { text: String(n + 1) })]) };
    });
    const openInput = track(el('input', { type: 'file', id: 'kbOpen', accept: '.json,application/json' }));
    openInput.addEventListener('change', () => {
      const [file] = [...(openInput.files || [])];
      openInput.value = '';
      if (file) openFile(file);
    });
    const saveFileBtn = button('Save file', saveFile, 'btn', { id: 'kbSaveFile' });
    const reloadBtn = button('Reload', () => reload(), 'btn', { id: 'kbReload' });
    const subButtons = SUBTABS.map(([id, label]) => {
      const b = el('button', { type: 'button', class: 'btn seg', 'data-sub': id, 'aria-pressed': 'false', text: label });
      b.addEventListener('click', () => setSub(id));
      return b;
    });

    // --- key panel: one group per sub-tab, shown by `show` ---
    const bindPick = actionPicker(app, 'kbBind', (value) => setBinding(BIND_SUBS[sub], value));
    const dualPick = actionPicker(app, 'kbDual', (value) => setAnalogAction(value));
    const act = input({ type: 'range', id: 'kbAct', min: 1, max: 40, step: 1 });
    const actText = el('span', { class: 'mono' });
    const secondOn = input({ type: 'checkbox', id: 'kbSecondOn' });
    const second = input({ type: 'range', id: 'kbSecond', min: 1, max: 40, step: 1 });
    const secondText = el('span', { class: 'mono' });
    const release = track(el('select', { id: 'kbRelease' }, [
      el('option', { value: '', text: MIXED }),
      ...RELEASE_MODES.map(([value, label]) => el('option', { value: String(value), text: label })),
    ]));
    const rt = input({ type: 'range', id: 'kbRt', min: 1, max: 40, step: 1 });
    const rtText = el('span', { class: 'mono' });
    const sensitivityRow = row('Sensitivity', 'kbRt', rt, rtText);
    // Rapid Tap: the first RAPID_TAP_MAX_PAIRS pairs; any further stored pair is never shown or touched.
    const tapEnable = input({ type: 'checkbox', id: 'kbTapOn' });
    const tapKeys = analogHids.filter(Boolean);
    const tapOption = (value, text) => el('option', { value: String(value), text });
    const tapRows = Array.from({ length: app.RAPID_TAP_MAX_PAIRS }, (_, n) => {
      const keySelect = (which) => track(el('select', { id: `kbTap${n}k${which}`, 'aria-label': `Pair ${n + 1} key ${which}` }, [
        tapOption(0, '-'), ...tapKeys.map((hid) => tapOption(hid, app.keyName(hid))),
      ]));
      const mode = track(el('select', { id: `kbTap${n}m`, 'aria-label': `Pair ${n + 1} mode` }, RAPID_TAP_MODES.map(([v, label]) => tapOption(v, label))));
      const both = input({ type: 'checkbox', id: `kbTap${n}b`, 'aria-label': `Pair ${n + 1} report both keys` });
      const node = { k1: keySelect(1), k2: keySelect(2), mode, both };
      node.row = el('div', { class: 'kbe-row kbe-pair' }, [el('span', { text: `Pair ${n + 1}` }), node.k1, node.k2, mode, el('label', {}, [both, el('span', { text: 'Report both keys' })])]);
      return node;
    });
    const nameField = input({ type: 'text', id: 'kbName', maxlength: 24, spellcheck: 'false' });
    const lockColor = input({ type: 'color', id: 'kbLock' });
    const metaColor = input({ type: 'color', id: 'kbMeta' });
    const count = el('span', { class: 'hint' });
    const liveBtn = button('Apply actuation live', applyLive, 'btn', { id: 'kbLive' });
    const tapProblemList = el('ul', { class: 'hint', 'aria-label': 'Rapid Tap problems', 'aria-live': 'polite' });
    // Problems the config as read already had do not block an unrelated edit; a new one does.
    const newTapProblems = () => {
      if (!profile || !profile.rapid_tap) return [];
      const before = original && original.rapid_tap ? tapProblems(app, original, analogHids) : [];
      return tapProblems(app, profile, analogHids).filter((p) => !before.includes(p));
    };
    const writeBtn = button('Write to keyboard', write, 'btn primary', { id: 'kbWrite' });
    const discardBtn = button('Discard', discard, 'btn', { id: 'kbDiscard' });
    const changesList = el('ul', { class: 'kbe-changes', 'aria-label': 'Changes' });
    const changesHead = el('h2', { text: 'Changes' });

    const groups = {
      bind: el('div', {}, [bindPick.node, el('div', { class: 'btnrow' }, [button('Undo key', () => undo('bind'), 'btn', { id: 'kbUndoBind' })])]),
      actuation: el('div', {}, [
        row('Distance', 'kbAct', act, actText),
        el('div', { class: 'btnrow' }, [
          button('Apply to all keys', () => setAll('actuation', actuationText(Number(act.value))), 'btn', { id: 'kbActAll' }),
          button('Undo key', () => undo('actuation'), 'btn', { id: 'kbUndoAct' }),
          caps.can_set_actuation_live ? liveBtn : null,
        ]),
        caps.can_set_actuation_live ? el('p', { class: 'hint', text: 'Apply live sends the distance of every key; ssgg does not save it. Everything else takes effect only when written to the config.' }) : null,
      ]),
      dual: el('div', {}, [
        // A mixed checkbox shows unticked: the first click turns the second point on at the distance shown.
        row('Second point', 'kbSecondOn', secondOn, second, secondText),
        el('p', { class: 'hint', text: 'Second action [EXPERIMENTAL]: what the key does when pressed past the second point.' }),
        dualPick.node,
        el('div', { class: 'btnrow' }, [button('Undo key', () => undo('dual'), 'btn', { id: 'kbUndoDual' })]),
      ]),
      rapid: el('div', {}, [
        row('Release', 'kbRelease', release),
        sensitivityRow,
        el('div', { class: 'btnrow' }, [
          button('Rapid Trigger on, all keys', () => setAll('release_mode', 2), 'btn', { id: 'kbRtAllOn' }),
          button('Rapid Trigger off, all keys', () => setAll('release_mode', 0), 'btn', { id: 'kbRtAllOff' }),
          button('Undo key', () => undo('rapid'), 'btn', { id: 'kbUndoRt' }),
        ]),
        el('p', { class: 'hint', text: 'Under a key: KG = Key Guard, RT n = Rapid Trigger at n tenths of a mm.' }),
      ]),
      tap: el('div', {}, [
        row('Enabled', 'kbTapOn', tapEnable),
        ...tapRows.map((r) => r.row),
        tapProblemList,
        el('p', { class: 'hint', text: `Up to ${app.RAPID_TAP_MAX_PAIRS} key pairs. Write is blocked until each key is in one pair only, with no Key Guard, second actuation point or macro on it (pairs 6-10 are not checked). Further pairs stored in the config are kept as they are.` }),
        el('p', { class: 'hint', text: 'T<n> under a key = the key is in Rapid Tap pair n.' }),
        el('p', { class: 'hint dev', text: 'Mode numbers (0 last input, 1 key 1, 2 key 2, 3 neutral) are GG\'s: read from its front end and seen in a GG-written slot (fw 1.19.7, 2026-12-13). Report both keys is bit 7 of the mode byte; GG has no control for it, so it is untested. ssgg\'s write of a slot is still [EXPERIMENTAL].' }),
      ]),
      profile: el('div', {}, [
        row('Name', 'kbName', nameField),
        row('Lock keys', 'kbLock', lockColor),
        row('META keys', 'kbMeta', metaColor),
      ]),
    };
    const groupOf = (id) => (BIND_SUBS[id] ? 'bind' : id);

    // --- editing ---
    // Write `value` into `field` for every selected analog key.
    function setField(field, value) {
      if (!profile) return;
      for (const hid of selected) profile[field][slotOf.get(hid)] = value;
      show();
    }
    function setAll(field, value) {
      if (!profile) return;
      for (const hid of slotOf.keys()) profile[field][slotOf.get(hid)] = value;
      if (field === 'release_mode' && value === 2) keepSensitivity([...slotOf.keys()]);
      show();
    }
    // Rapid Trigger needs a sensitivity of at least 1 (0.1 mm); a key that never had it may hold 0.
    function keepSensitivity(hids) {
      for (const hid of hids) {
        const i = slotOf.get(hid);
        if (profile.release_mode[i] === 2 && profile.adaptive_dist_10[i] < 1) profile.adaptive_dist_10[i] = 1;
      }
    }
    function setBinding(table, value) {
      if (!profile) return;
      for (const hid of selected) {
        const e = entry(table, hid);
        if (e && editable(e.key)) e.key = value;
      }
      show();
    }
    function setAnalogAction(value) {
      if (!profile) return;
      for (const hid of selected) {
        const e = profile.ma_mappings[slotOf.get(hid)];
        if (e && editable(e.key)) e.key = value;
      }
      show();
    }
    // Take the selected keys back to the slot as read, for the fields the sub-tab edits.
    function undo(which) {
      if (!profile) return;
      for (const hid of selected) {
        if (which === 'bind') {
          const table = BIND_SUBS[sub];
          const i = bindOf.get(hid);
          if (profile[table][i]) profile[table][i].key = original[table][i].key;
          continue;
        }
        const i = slotOf.get(hid);
        const fields = { actuation: ['actuation'], dual: ['second_actuation'], rapid: ['release_mode', 'adaptive_dist_10'] }[which];
        for (const f of fields) profile[f][i] = original[f][i];
        if (which === 'dual') profile.ma_mappings[i].key = original.ma_mappings[i].key;
      }
      show();
    }
    act.addEventListener('input', () => setField('actuation', actuationText(Number(act.value))));
    second.addEventListener('input', () => setField('second_actuation', actuationText(Number(second.value))));
    secondOn.addEventListener('change', () => setField('second_actuation', secondOn.checked ? actuationText(Number(second.value)) : SECOND_OFF));
    release.addEventListener('change', () => {
      if (release.value === '') return;
      setField('release_mode', Number(release.value));
      keepSensitivity([...selected]);
      show();
    });
    rt.addEventListener('input', () => setField('adaptive_dist_10', Number(rt.value)));
    tapEnable.addEventListener('change', () => { if (profile) { profile.rapid_tap_enable = tapEnable.checked ? 1 : 0; show(); } });
    tapRows.forEach((r, n) => {
      const edit = (change) => () => { if (profile && profile.rapid_tap[n]) { Object.assign(profile.rapid_tap[n], change()); show(); } };
      r.k1.addEventListener('change', edit(() => ({ hid1: Number(r.k1.value) })));
      r.k2.addEventListener('change', edit(() => ({ hid2: Number(r.k2.value) })));
      r.mode.addEventListener('change', edit(() => ({ mode: Number(r.mode.value) })));
      r.both.addEventListener('change', edit(() => ({ report_both: r.both.checked })));
    });
    nameField.addEventListener('input', () => { if (profile) { profile.name = nameField.value; show(); } });
    lockColor.addEventListener('input', () => { if (profile) { profile.lighting.lock_keys_color = rgbOf(lockColor.value); show(); } });
    metaColor.addEventListener('input', () => { if (profile) { profile.lighting.meta_keys_color = rgbOf(metaColor.value); show(); } });

    function setSub(id) {
      sub = id;
      rebuildBoard();
      show();
    }

    function show() {
      const have = Boolean(profile);
      const edits = have ? describeChanges(app, original, profile, analogHids) : [];
      const editedHids = new Set(edits.map((c) => c.hid).filter(Boolean));
      for (const b of subButtons) {
        const on = b.getAttribute('data-sub') === sub;
        b.classList.toggle('active', on);
        b.setAttribute('aria-pressed', String(on));
      }
      for (const [id, group] of Object.entries(groups)) group.hidden = id !== groupOf(sub);
      for (const { n, radio } of radios) radio.checked = n === shownSlot;
      for (const [hid, group] of picker.caps) {
        group.classList.toggle('picked', selected.has(hid));
        group.classList.toggle('edited', editedHids.has(hid));
        group.setAttribute('aria-pressed', String(selected.has(hid)));
        capLabels.get(hid).textContent = capText(hid);
      }
      const none = !have || selected.size === 0;
      const values = (field) => [...selected].map((hid) => profile[field][slotOf.get(hid)]);
      const table = BIND_SUBS[sub];
      for (const c of bindPick.controls) c.disabled = none;
      if (table) {
        const locked = bindPick.set(none ? null : common([...selected].map((hid) => (entry(table, hid) || { key: 'unbound' }).key)));
        for (const c of bindPick.controls) c.disabled = none || locked;
      }
      for (const c of [act, secondOn, second, release, rt]) c.disabled = none;
      for (const c of dualPick.controls) c.disabled = none;
      if (have && sub !== 'bindings' && sub !== 'meta') {
        const a = none ? null : common(values('actuation'));
        actText.textContent = a === null ? '-' : a === MIXED ? MIXED : tenthsOf(a) === null ? a : `${a} mm`;
        if (a && a !== MIXED && tenthsOf(a) !== null) act.value = String(tenthsOf(a));
        const s = none ? null : common(values('second_actuation'));
        secondOn.checked = s !== null && !secondOff(s) && s !== MIXED;
        secondOn.indeterminate = s === MIXED;
        second.disabled = none || !secondOn.checked;
        secondText.textContent = s === null || secondOff(s) ? '-' : s === MIXED ? MIXED : `${s} mm`;
        if (s && s !== MIXED && tenthsOf(s) !== null) second.value = String(tenthsOf(s));
        dualPick.set(none ? null : common([...selected].map((hid) => (profile.ma_mappings[slotOf.get(hid)] || { key: 'unbound' }).key)));
        const r = none ? null : common(values('release_mode'));
        // A mode outside the known three gets its own entry rather than reading as mixed.
        dropExtras(release);
        if (r !== null && r !== MIXED && ![...release.querySelectorAll('option')].some((o) => o.getAttribute('value') === String(r))) {
          release.append(el('option', { value: String(r), text: `mode ${r} (unknown)`, 'data-extra': '1' }));
        }
        release.value = r === null || r === MIXED ? '' : String(r);
        // Sensitivity belongs to Rapid Trigger only; Key Guard and Off keys do not use it.
        sensitivityRow.hidden = r !== null && r !== MIXED && r !== 2;
        const d = none ? null : common(values('adaptive_dist_10'));
        rt.value = d === null || d === MIXED ? String(rt.value || 5) : String(d);
        rtText.textContent = d === null ? '-' : d === MIXED ? MIXED : `${(d / 10).toFixed(1)} mm`;
      }
      if (have && profile.rapid_tap) {
        tapEnable.checked = profile.rapid_tap_enable === 1;
        // A stored value outside the table gets its own entry, so it is shown and kept rather than reset.
        const ensure = (select, value, text) => {
          if (![...select.querySelectorAll('option')].some((o) => o.getAttribute('value') === String(value))) {
            const extra = tapOption(value, text);
            extra.setAttribute('data-extra', '1');
            select.append(extra);
          }
          select.value = String(value);
        };
        for (const r of tapRows) for (const s of [r.k1, r.k2, r.mode]) dropExtras(s);
        tapRows.forEach((r, n) => {
          const p = profile.rapid_tap[n];
          if (!p) return;
          ensure(r.k1, p.hid1, `0x${hexByte(p.hid1)} (not an analog key)`);
          ensure(r.k2, p.hid2, `0x${hexByte(p.hid2)} (not an analog key)`);
          ensure(r.mode, p.mode, `mode ${p.mode} (unknown)`);
          r.both.checked = Boolean(p.report_both);
        });
      }
      for (const c of [tapEnable, ...tapRows.flatMap((r) => [r.k1, r.k2, r.mode, r.both])]) c.disabled = !have || !profile.rapid_tap;
      for (const c of [nameField, lockColor, metaColor]) c.disabled = !have;
      if (have) {
        nameField.value = profile.name;
        lockColor.value = rgbText(profile.lighting.lock_keys_color);
        metaColor.value = rgbText(profile.lighting.meta_keys_color);
      }
      count.textContent = `${selected.size} key(s) selected`;
      changesHead.textContent = have ? `Changes (${edits.length})` : 'Changes';
      changesList.replaceChildren(...(edits.length ? edits.map((c) => el('li', { text: c.text })) : [el('li', { text: have ? 'No changes against the config as read.' : 'Reading the config...' })]));
      liveBtn.disabled = !have;
      discardBtn.disabled = !edits.length;
      const problems = newTapProblems();
      tapProblemList.replaceChildren(...problems.map((p) => el('li', { text: p })));
      tapProblemList.hidden = !problems.length;
      // The list lives on the Rapid Tap sub-tab only; Changes is visible on every sub-tab.
      if (problems.length) changesList.append(el('li', { text: `Write is off - Rapid Tap: ${problems.join('; ')}` }));
      writeBtn.disabled = !have || !edits.length || problems.length > 0;
      writeBtn.setAttribute('title', problems.length ? `Write is off: ${problems[0]}` : '');
      saveFileBtn.disabled = !have;
    }

    async function run(work) {
      for (const c of controls) c.disabled = true;
      try {
        await work();
      } catch (e) {
        status(`failed: ${e.message}`, 'error');
      } finally {
        for (const c of controls) c.disabled = false;
        show();
      }
    }

    function adopt(reply, slot) {
      original = reply.profile;
      profile = JSON.parse(JSON.stringify(reply.profile));
      loadedSlot = slot;
      shownSlot = slot;
      bindOf = new Map();
      (profile.button_mappings || []).forEach((b, i) => {
        const hid = parseInt(b.hid, 16);
        if (hid) bindOf.set(hid, i);
      });
      rebuildBoard();
    }

    function readSlot(slot) {
      return run(async () => {
        try {
          const reply = await send(token, `/api/keyboard/profile?slot=${slot}`);
          adopt(reply, slot);
        } catch (e) {
          shownSlot = loadedSlot ?? 0;
          throw e;
        }
        status(`config ${slot + 1} read`, 'ok');
      });
    }

    // Leaving a config with edits asks first, in the page.
    async function confirmDiscard() {
      const n = dirtyCount();
      if (!n) return true;
      return shell.popup(app, root, { title: `Discard ${n} change(s)?`, lines: ['The edits to this config are lost; nothing was written.'], confirm: 'Discard' });
    }
    async function switchSlot(n) {
      if (n === loadedSlot) return;
      if (!(await confirmDiscard())) {
        shownSlot = loadedSlot ?? 0;
        show();
        return;
      }
      await readSlot(n);
    }
    async function reload() {
      if (!(await confirmDiscard())) return;
      await readSlot(loadedSlot ?? shownSlot);
    }
    function discard() {
      if (!profile) return;
      profile = JSON.parse(JSON.stringify(original));
      status('changes discarded', 'ok');
      show();
    }

    function saveFile() {
      if (!profile) return;
      app.downloadText(`ssgg-config-${(loadedSlot ?? 0) + 1}.json`, `${JSON.stringify(profile, null, 2)}\n`);
      status(`config ${(loadedSlot ?? 0) + 1} saved as a file`, 'ok');
    }

    // A Gen3 file becomes the pending profile of the shown config; anything else goes to the profile file editor.
    function openFile(file) {
      return run(async () => {
        const text = await file.text();
        let doc = null;
        try { doc = JSON.parse(text); } catch { /* not JSON: the file editor says so */ }
        if (!isGen3(doc)) {
          showLegacy(true);
          app.loadFiles([file]);
          return;
        }
        if (!(await confirmDiscard())) return;
        if (!profile || loadedSlot !== shownSlot) {
          const reply = await send(token, `/api/keyboard/profile?slot=${shownSlot}`);
          adopt(reply, shownSlot);
        }
        const problem = fileProblem(doc, original);
        if (problem) throw new Error(`${file.name} is not a config this keyboard can take: ${problem}`);
        profile = doc;
        selected = new Set();
        rebuildBoard();
        status(`${file.name} loaded as the pending config ${loadedSlot + 1}: ${dirtyCount()} change(s), nothing written yet`, 'ok');
      });
    }

    function showLegacy(on) {
      root.hidden = on;
      if (legacy) legacy.hidden = !on;
      if (legacyBack) legacyBack.hidden = !on;
    }
    if (legacyBack) legacyBack.addEventListener('click', () => showLegacy(false));

    function applyLive() {
      return run(async () => {
        const body = liveBody(profile, analogHids);
        if (!body) throw new Error('a key holds an actuation outside 0.1-4.0 mm: live apply needs a distance on every key');
        await send(token, '/api/keyboard/actuation', body);
        status(`actuation sent for ${Object.keys(body.keys).length} keys. ssgg does not save this; whether the keyboard keeps it is untested [EXPERIMENTAL]`, 'ok');
      });
    }

    // Write opens the confirm popup; only its confirm button sends `confirm: true`.
    async function write() {
      if (!profile || loadedSlot === null) return;
      if (newTapProblems().length) return;
      const slot = loadedSlot;
      const edits = describeChanges(app, original, profile, analogHids);
      const sure = await shell.popup(app, root, {
        title: `Write config ${slot + 1} to the keyboard?`,
        changes: edits.map((c) => c.text),
        lines: [
          'Close SteelSeries GG first: it rewrites the on-board configs.',
          'All five configs are backed up first; the slot is read back and must match what you edited.',
          '[EXPERIMENTAL] This write has not been replayed on hardware yet. A failure after the erase prints the command that restores the config.',
        ],
        confirm: 'Write',
      });
      if (!sure) {
        status('write cancelled: nothing was written', 'info');
        return;
      }
      await run(async () => {
        status(`writing config ${slot + 1}...`, 'info');
        const reply = await send(token, '/api/keyboard/profile', { slot, profile, original, confirm: true });
        const stopped = reply.effect_stopped ? ' The lighting effect was stopped for the write.' : '';
        if (!reply.ok) {
          const failure = reply.timed_out ? 'ssgg timed out' : `ssgg exited with code ${reply.code}`;
          throw new Error(`${failure}. If the slot was erased, restore it with: ${reply.restore}.${stopped}`);
        }
        const fresh = await send(token, `/api/keyboard/profile?slot=${slot}`);
        adopt(fresh, slot);
        const saved = reply.backup ? ` Backup of all five configs: ${reply.backup}.` : '';
        status(`config ${slot + 1} written: stored in the slot; when the keyboard starts using it is untested [EXPERIMENTAL].${saved}${stopped}`, 'ok');
      });
    }

    root.replaceChildren(el('div', { class: 'kbe' }, [
      el('div', { class: 'kbe-main' }, [
        el('section', { class: 'panel' }, [
          el('div', { class: 'cfg-row' }, [
            el('h2', {}, [el('span', { text: 'Config ' }), el('span', { class: 'tag', text: 'experimental' })]),
            el('span', { class: 'cfg-row', role: 'radiogroup', 'aria-label': 'Config' }, radios.map((r) => r.label)),
            reloadBtn,
            el('label', { class: 'btn file' }, [el('span', { text: 'Open file' }), openInput]),
            saveFileBtn,
          ]),
        ]),
        el('nav', { class: 'kbe-sub', 'aria-label': 'Section' }, subButtons),
        boardHost,
        el('div', { class: 'cfg-row' }, [
          button('Select all', () => picker.select(pickable()), 'btn', { id: 'kbSelectAll' }),
          button('Clear selection', () => picker.select([]), 'btn', { id: 'kbClear' }),
          count,
        ]),
      ]),
      el('div', { class: 'kbe-side' }, [
        el('section', { class: 'panel' }, [el('h2', { text: 'Selected keys' }), ...Object.values(groups)]),
        el('section', { class: 'panel' }, [
          changesHead,
          changesList,
          el('div', { class: 'btnrow' }, [discardBtn, caps.can_write_profile ? writeBtn : null]),
          caps.can_write_profile ? null : el('p', { class: 'hint', text: 'This keyboard has no confirmed on-board write: edits can be saved to a file but not written.' }),
        ]),
      ]),
    ]));
    rebuildBoard();
    show();
    root.hidden = false;
    if (legacy) legacy.hidden = true;
    shell.wireTabs(doc, tabs);
    await readSlot(0);
    return true;
  }

  globalThis.SsggKeyboard = { actionLabel, actionOptions, actuationText, changedKeys, common, describeChanges, fileProblem, isGen3, liveBody, mount, tapProblems, tenthsOf };

  if (typeof document !== 'undefined') mount(document).catch((e) => console.error('keyboard tab:', e));
})();
