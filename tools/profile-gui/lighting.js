// Lighting tab: effects, a per-key board and a colour card, laid out like GG's lighting page. Like headset.js and
// mouse.js it appears only when `ssgg-gui` served the page and opened a keyboard that takes per-key frames: served
// from a file or any other server there is no token, so the tab never appears. Plain script (not a module) for the
// same reason app.js is: a page opened from the filesystem refuses module scripts.
'use strict';

(function () {
  const HEX = /^#?([0-9a-fA-F]{6})$/;
  const OFF = '000000';
  const MIN_DRAG = 0.15;

  // The effects `/api/rgb/effect` runs; the animated ones take the speed slider.
  const EFFECTS = [
    { name: 'off', label: 'Off' },
    { name: 'breathe', label: 'Breathe', animated: true },
    { name: 'colorshift', label: 'ColorShift', animated: true },
    { name: 'wave', label: 'Wave', animated: true },
    { name: 'single', label: 'Single color' },
  ];

  // Six hex digits, upper case, no '#': the form `ssgg rgb color` takes. Null when the text is not a colour.
  function normalizeHex(text) {
    const match = HEX.exec(String(text).trim());
    return match ? match[1].toUpperCase() : null;
  }

  // `ssgg-gui` serves the page with its per-run token in a meta tag; no tag means no device access.
  function tokenFrom(doc) {
    const meta = doc.querySelector('meta[name="ssgg-live-token"]');
    return meta ? meta.getAttribute('content') : null;
  }

  async function call(token, path, body) {
    const post = body !== undefined;
    const headers = { 'X-Ssgg-Token': token };
    if (post) headers['Content-Type'] = 'application/json';
    const res = await fetch(path, { method: post ? 'POST' : 'GET', headers, body: post ? JSON.stringify(body) : undefined });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(data.error || `HTTP ${res.status}`);
    return data;
  }

  function effectBody(name, speed, color) {
    return { name, speed: Number(speed), color };
  }

  function keysBody(hids, color) {
    return { colors: Object.fromEntries([...hids].map((hid) => [String(hid), color])) };
  }

  // The board keys the keyboard's frame carries, in drawing order.
  function frameKeys(layout, keys) {
    const wanted = new Set(keys);
    return layout.filter((key) => wanted.has(key.hid));
  }

  // Hue 0-360 and shade 0-100 (0 black, 50 the full colour, 100 white) as six hex digits: HSL at full saturation.
  function hueShadeHex(hue, shade) {
    const l = Math.max(0, Math.min(100, Number(shade))) / 100;
    const a = Math.min(l, 1 - l);
    const f = (n) => {
      const k = (n + Number(hue) / 30) % 12;
      return l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    };
    return [f(0), f(8), f(4)].map((v) => Math.round(v * 255).toString(16).padStart(2, '0')).join('').toUpperCase();
  }

  // The sliders for a typed colour: its hue and lightness. Saturation has no slider, so a grey keeps hue 0.
  function hexHueShade(hex) {
    const [r, g, b] = [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    const d = max - min;
    let h = 0;
    if (d) h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    return { hue: Math.round((h * 60 + 360) % 360), shade: Math.round(((max + min) / 2) * 100) };
  }

  // A plain click picks one key (or drops it when it was the only one); Shift/Ctrl toggles it in the selection.
  function pickKey(selected, hid, additive) {
    if (!additive) return new Set(selected.size === 1 && selected.has(hid) ? [] : [hid]);
    const next = new Set(selected);
    if (next.has(hid)) next.delete(hid);
    else next.add(hid);
    return next;
  }

  // The keys a drag box touches; box and keys in key units.
  function keysInBox(keys, box) {
    const x0 = Math.min(box.x0, box.x1);
    const x1 = Math.max(box.x0, box.x1);
    const y0 = Math.min(box.y0, box.y1);
    const y1 = Math.max(box.y0, box.y1);
    return keys.filter((k) => k.x < x1 && k.x + k.w > x0 && k.y < y1 && k.y + k.h > y0).map((k) => k.hid);
  }

  // A board of `keys` (LAYOUT entries) with GG's selection: click picks one key, Shift/Ctrl-click toggles one, a drag
  // box selects every key it touches, Enter/Space on a focused key acts as a click. Keys `canPick` refuses are drawn
  // dim and never selected. `onPick(selected)` runs after every change; `select(hids)` replaces the selection.
  function keyBoard(app, doc, keys, canPick, onPick) {
    const { svg, UNIT, GAP } = app;
    let selected = new Set();
    const select = (hids) => {
      selected = new Set([...hids].filter(canPick));
      onPick(selected);
    };
    const minX = keys.length ? Math.min(...keys.map((k) => k.x)) : 0;
    const width = keys.length ? (Math.max(...keys.map((k) => k.x + k.w)) - minX) * UNIT : UNIT;
    const height = keys.length ? Math.max(...keys.map((k) => k.y + k.h)) * UNIT : UNIT;
    const board = svg('svg', { viewBox: `0 0 ${width} ${height}`, class: 'board lt-board', width: '100%', role: 'group', 'aria-label': 'Keys' });
    const caps = new Map();
    let suppressClick = false;
    for (const key of keys) {
      const x = (key.x - minX) * UNIT + GAP / 2;
      const y = key.y * UNIT + GAP / 2;
      const w = key.w * UNIT - GAP;
      const h = key.h * UNIT - GAP;
      const label = app.ARROW_GLYPHS[key.hid] || app.boardLabel(key.hid);
      const pickable = canPick(key.hid);
      const attrs = pickable
        ? { class: 'key lt-key', tabindex: '0', role: 'button', 'aria-pressed': 'false' }
        : { class: 'key lt-key lt-fixed', 'aria-disabled': 'true' };
      const group = svg('g', { ...attrs, 'data-hid': String(key.hid), 'aria-label': app.keyName(key.hid) }, [
        svg('rect', { x, y, width: w, height: h, rx: 6, class: 'cap' }),
        svg('text', { x: x + w / 2, y: y + h / 2 + 4, class: `label ${app.labelClass(label)}`.trim(), text: label }),
      ]);
      board.appendChild(group);
      if (!pickable) continue;
      const pick = (event) => select(pickKey(selected, key.hid, event.shiftKey || event.ctrlKey || event.metaKey));
      group.addEventListener('click', (event) => {
        if (!suppressClick) pick(event);
      });
      group.addEventListener('keydown', (event) => {
        if (event.key !== 'Enter' && event.key !== ' ') return;
        event.preventDefault();
        pick(event);
      });
      caps.set(key.hid, group);
    }
    const dragBox = svg('rect', { class: 'lt-drag', visibility: 'hidden' });
    board.appendChild(dragBox);

    // Pointer position in key units, from the drawn board's size (the svg scales to its column).
    function unitPoint(event) {
      const rect = board.getBoundingClientRect();
      return { x: ((event.clientX - rect.left) / rect.width) * (width / UNIT) + minX, y: ((event.clientY - rect.top) / rect.height) * (height / UNIT) };
    }
    board.addEventListener('pointerdown', (event) => {
      if (event.button !== 0) return;
      suppressClick = false;
      const start = unitPoint(event);
      const additive = event.shiftKey || event.ctrlKey || event.metaKey;
      let box = null;
      const move = (e) => {
        const p = unitPoint(e);
        if (!box && Math.hypot(p.x - start.x, p.y - start.y) < MIN_DRAG) return;
        box = { x0: start.x, y0: start.y, x1: p.x, y1: p.y };
        dragBox.setAttribute('x', String((Math.min(box.x0, box.x1) - minX) * UNIT));
        dragBox.setAttribute('y', String(Math.min(box.y0, box.y1) * UNIT));
        dragBox.setAttribute('width', String(Math.abs(box.x1 - box.x0) * UNIT));
        dragBox.setAttribute('height', String(Math.abs(box.y1 - box.y0) * UNIT));
        dragBox.setAttribute('visibility', 'visible');
      };
      const up = () => {
        doc.removeEventListener('pointermove', move);
        doc.removeEventListener('pointerup', up);
        dragBox.setAttribute('visibility', 'hidden');
        if (!box) return;
        suppressClick = true;
        const hits = keysInBox(keys, box);
        select(additive ? [...selected, ...hits] : hits);
      };
      doc.addEventListener('pointermove', move);
      doc.addEventListener('pointerup', up);
    });
    return { board, caps, select };
  }

  // `request` is `call`; the selftest passes a stub server.
  async function mount(doc, request = call) {
    const app = globalThis.SsggProfileApp;
    const root = doc.getElementById('lightingView');
    const tabs = doc.getElementById('viewTabs');
    const token = tokenFrom(doc);
    if (!app || !root || !tabs || !token) return false;
    let frame;
    try {
      const status = await request(token, '/api/status');
      if (!status.keyboard) return false;
      frame = await request(token, '/api/rgb/frame');
    } catch {
      return false;
    }
    if (!frame || !Array.isArray(frame.keys)) return false;

    const { el } = app;
    const colors = { ...(frame.colors || {}) };
    let selected = new Set();
    let effect = null;
    const controls = [];
    // Results and errors go to the status bar (shell.js), whichever page is open.
    const result = globalThis.SsggShell.resultSink(doc);

    // --- colour card ---
    const hue = el('input', { type: 'range', id: 'ltHue', min: 0, max: 360, class: 'lt-hue' });
    const shade = el('input', { type: 'range', id: 'ltShade', min: 0, max: 100, class: 'lt-shade' });
    const hex = el('input', { type: 'text', id: 'ltHex', size: 8, maxlength: 7, class: 'mono', spellcheck: 'false' });
    const swatch = el('div', { class: 'lt-swatch', 'aria-hidden': 'true' });
    hue.value = '0';
    shade.value = '50';
    hex.value = 'FF0000';

    function showCard() {
      const color = normalizeHex(hex.value);
      if (color) swatch.style.background = `#${color}`;
      shade.style.background = `linear-gradient(to right, #000, #${hueShadeHex(hue.value, 50)}, #fff)`;
    }
    function fromSliders() {
      hex.value = hueShadeHex(hue.value, shade.value);
      showCard();
    }
    hue.addEventListener('input', fromSliders);
    shade.addEventListener('input', fromSliders);
    hex.addEventListener('input', () => {
      const color = normalizeHex(hex.value);
      if (!color) return;
      const hs = hexHueShade(color);
      hue.value = String(hs.hue);
      shade.value = String(hs.shade);
      showCard();
    });
    hex.addEventListener('keydown', (event) => { if (event.key === 'Enter') applyColor(); });

    // --- effects ---
    const speed = el('input', { type: 'range', id: 'ltSpeed', min: 0.1, max: 5, step: 0.1 });
    const speedText = el('span', { class: 'mono', text: '1.0x' });
    speed.value = '1';
    const level = el('input', { type: 'range', id: 'ltLevel', min: 0, max: 100 });
    // The level ssgg last set; a keyboard that dims in hardware reports none, so the slider starts at 100.
    level.value = String(frame.brightness ?? 100);
    const levelText = el('span', { class: 'mono', text: `${level.value}%` });
    const radios = EFFECTS.map((fx) => {
      const radio = el('input', { type: 'radio', name: 'ssgg-effect', value: fx.name });
      radio.addEventListener('change', () => { if (radio.checked) sendEffect(fx.name); });
      controls.push(radio);
      return { fx, radio, row: el('label', { class: 'lt-effect' }, [radio, el('span', { text: fx.label })]) };
    });
    const speedRow = el('div', { class: 'lt-row' }, [el('label', { for: 'ltSpeed', text: 'Speed' }), speed, speedText]);

    function syncEffects() {
      for (const { fx, radio } of radios) radio.checked = fx.name === effect;
      const fx = EFFECTS.find((item) => item.name === effect);
      speed.disabled = !(fx && fx.animated);
    }

    // --- board ---
    const keys = frameKeys(app.LAYOUT, frame.keys);
    const picker = keyBoard(app, doc, keys, () => true, (next) => {
      selected = next;
      paint();
    });
    const { board, caps } = picker;

    const count = el('span', { class: 'hint' });
    const disableBtn = button('Disable key(s)', () => setKeys(OFF, `${selected.size} key(s) disabled`));
    const applyBtn = button('Apply', applyColor, 'btn primary');

    function paint() {
      for (const [hid, group] of caps) {
        const color = colors[String(hid)];
        group.style.color = color && color !== OFF ? `#${color}` : '';
        group.classList.toggle('picked', selected.has(hid));
        group.setAttribute('aria-pressed', String(selected.has(hid)));
      }
      count.textContent = selected.size
        ? `${selected.size} key(s) selected: Apply colours only these`
        : 'No keys selected: Apply colours the whole board';
      disableBtn.disabled = selected.size === 0;
    }

    function button(label, onClick, cls = 'btn') {
      const b = el('button', { type: 'button', class: cls, text: label });
      b.addEventListener('click', onClick);
      controls.push(b);
      return b;
    }

    async function send(path, body, done, after) {
      for (const c of controls) c.disabled = true;
      try {
        await request(token, path, body);
        await after();
        result.textContent = `${done} (the keyboard accepted the call; check the keys - lighting is experimental)`;
      } catch (e) {
        result.textContent = `failed: ${e.message}`;
      } finally {
        for (const c of controls) c.disabled = false;
        syncEffects();
        paint();
      }
    }

    function cardColor() {
      const color = normalizeHex(hex.value);
      if (!color) result.textContent = 'colour must be six hex digits, for example FF8800';
      return color;
    }

    // Only Single color and Breathe use the card's colour; the others send it as it is, or black when it is not one.
    function sendEffect(name) {
      const color = name === 'single' || name === 'breathe' ? cardColor() : normalizeHex(hex.value) || OFF;
      if (!color) return syncEffects();
      const fx = EFFECTS.find((item) => item.name === name);
      return send('/api/rgb/effect', effectBody(name, speed.value, color), `${fx.label} sent`, () => {
        effect = name;
        if (name === 'single' || name === 'off') {
          for (const hid of frame.keys) colors[String(hid)] = name === 'off' ? OFF : color;
        }
      });
    }

    // Keys merge onto the frame the board shows; after an animated effect that is its last frame, so read it back.
    function setKeys(color, done) {
      const hids = [...selected];
      const fx = EFFECTS.find((item) => item.name === effect);
      return send('/api/rgb/keys', keysBody(hids, color), done, async () => {
        effect = null;
        for (const hid of hids) colors[String(hid)] = color;
        if (fx && fx.animated) {
          const fresh = await request(token, '/api/rgb/frame');
          for (const hid of Object.keys(colors)) delete colors[hid];
          Object.assign(colors, fresh.colors || {});
        }
      });
    }

    // With keys selected Apply colours those keys; with none it colours the whole board, or restarts Breathe in it.
    function applyColor() {
      const color = cardColor();
      if (!color) return;
      if (selected.size) return setKeys(color, `${selected.size} key(s) set to ${color}`);
      return sendEffect(effect === 'breathe' ? 'breathe' : 'single');
    }

    speed.addEventListener('input', () => { speedText.textContent = `${Number(speed.value).toFixed(1)}x`; });
    speed.addEventListener('change', () => {
      const fx = EFFECTS.find((item) => item.name === effect);
      if (fx && fx.animated) sendEffect(effect);
    });
    level.addEventListener('input', () => { levelText.textContent = `${level.value}%`; });
    level.addEventListener('change', () => send('/api/rgb/brightness', { level: Number(level.value) }, `brightness ${level.value}% sent`, () => {}));

    root.replaceChildren(el('div', { class: 'lt-page' }, [
      el('section', { class: 'panel lt-side' }, [
        el('h2', { text: 'Effects' }),
        el('div', { class: 'lt-effects', role: 'group', 'aria-label': 'Effect' }, radios.map((r) => r.row)),
        speedRow,
        el('div', { class: 'lt-row' }, [el('label', { for: 'ltLevel', text: 'Brightness' }), level, levelText]),
        el('p', { class: 'hint', text: 'Close SteelSeries GG first: it overwrites the lighting other programs send.' }),
      ]),
      el('section', { class: 'panel lt-main' }, [
        el('h2', {}, [el('span', { text: 'Lighting ' }), el('span', { class: 'tag', text: 'experimental' })]),
        board,
        el('div', { class: 'lt-tools' }, [
          button('Select all', () => picker.select(frame.keys)),
          button('Clear selection', () => picker.select([])),
          count,
        ]),
      ]),
      el('section', { class: 'panel lt-card' }, [
        el('h2', { text: 'Colour' }),
        swatch,
        el('div', { class: 'lt-row' }, [el('label', { for: 'ltHue', text: 'Hue' }), hue]),
        el('div', { class: 'lt-row' }, [el('label', { for: 'ltShade', text: 'Shade' }), shade]),
        el('div', { class: 'lt-row' }, [el('label', { for: 'ltHex', text: 'Hex' }), hex]),
        el('div', { class: 'btnrow' }, [applyBtn, disableBtn]),
      ]),
    ]));
    showCard();
    syncEffects();
    paint();

    globalThis.SsggShell.wireTabs(doc, tabs);
    const tab = tabs.querySelector('button[data-view="lightingView"]');
    if (tab) tab.hidden = false;
    tabs.hidden = false;
    return true;
  }

  globalThis.SsggLive = { call, effectBody, EFFECTS, frameKeys, hexHueShade, hueShadeHex, keyBoard, keysBody, keysInBox, mount, normalizeHex, pickKey, tokenFrom };

  if (typeof document !== 'undefined') mount(document).catch((e) => console.error('lighting tab:', e));
})();
