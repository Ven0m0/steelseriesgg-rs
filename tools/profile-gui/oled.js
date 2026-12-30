// OLED tab [EXPERIMENTAL]: pick what the screen shows (off, the system monitor, or a picture), preview the monitor,
// and turn a picture or a GIF into 128x40 one-bit frames to show now, draw on, or save for the daemon. Like the other
// device tabs it appears only when `ssgg-gui` served the page (the page carries a token). Plain script (not a
// module) for the same reason app.js is.
'use strict';

(function () {
  const W = 128;
  const H = 40;
  const FRAME_BYTES = (W * H) / 8;
  const MAX_FRAMES = 600;
  const FRAME_MS = 100;
  const MAX_FILE_BYTES = 10 * 1024 * 1024;
  const MAX_PIXELS = 20 * 1000 * 1000;
  const TYPES = ['image/png', 'image/jpeg', 'image/webp', 'image/bmp', 'image/gif'];

  // Colours to grey levels, after GG's screen converter as OpenGG ports it. `pictures` are `{data, x, y, w, h}`: RGBA
  // pixels of a W x H canvas and where the picture sits on it. A dark background (read once, from the edge of the
  // first picture, so every frame of an animation is treated alike) counts each pixel as its brightest channel, a light
  // one as its darkest, so saturated colours stay visible against it.
  function greyOf(pictures) {
    const first = pictures[0];
    let sum = 0;
    let count = 0;
    for (let x = first.x; x < first.x + first.w; x++) {
      for (let y = first.y; y < first.y + first.h; y++) {
        if (x !== first.x && x !== first.x + first.w - 1 && y !== first.y && y !== first.y + first.h - 1) continue;
        const o = (y * W + x) * 4;
        sum += 0.2126 * first.data[o] + 0.7152 * first.data[o + 1] + 0.0722 * first.data[o + 2];
        count++;
      }
    }
    const dark = !count || sum / count < 128;
    return pictures.map(({ data }) => {
      const grey = new Float32Array(W * H);
      for (let i = 0; i < grey.length; i++) {
        const [r, g, b] = [data[i * 4], data[i * 4 + 1], data[i * 4 + 2]];
        grey[i] = dark ? Math.max(r, g, b) : Math.min(r, g, b);
      }
      return grey;
    });
  }

  // S curve around the middle grey, `contrast` -20..100: black and white stay, so a black background never turns into
  // dots; the shades between move towards the middle (below 0) or towards black and white (above 0).
  function curve(value, contrast) {
    const k = 2 ** (Math.max(-20, Math.min(100, contrast)) / 40);
    const x = Math.max(0, Math.min(1, value / 255));
    return (x < 0.5 ? 0.5 * (2 * x) ** k : 1 - 0.5 * (2 * (1 - x)) ** k) * 255;
  }

  // Grey levels (W * H, row by row) to W * H booleans, lit above 127. `dither` is GG's: Atkinson, rows in a serpentine,
  // an eighth of the error passed to six neighbours; the levels are clamped bytes, as GG keeps them.
  function convert(grey, { dither = true, contrast = 0 } = {}) {
    const level = Uint8ClampedArray.from(grey, (v) => curve(v, contrast));
    const pixels = new Array(W * H).fill(false);
    for (let y = 0; y < H; y++) {
      const step = y & 1 ? -1 : 1;
      for (let n = 0; n < W; n++) {
        const x = step === 1 ? n : W - 1 - n;
        const i = y * W + x;
        const lit = level[i] > 127;
        pixels[i] = lit;
        if (!dither) continue;
        const error = Math.floor((level[i] - (lit ? 255 : 0)) / 8);
        if (!error) continue;
        for (const [dx, dy] of [[step, 0], [2 * step, 0], [-step, 1], [0, 1], [step, 2], [0, 2]]) {
          const [nx, ny] = [x + dx, y + dy];
          if (nx >= 0 && nx < W && ny < H) level[ny * W + nx] += error;
        }
      }
    }
    return pixels;
  }

  // Booleans to a row-major frame, MSB = leftmost pixel, the layout `ssgg oled show` takes; and back.
  function packPixels(pixels) {
    const out = new Array(FRAME_BYTES).fill(0);
    for (let i = 0; i < W * H; i++) if (pixels[i]) out[i >> 3] |= 0x80 >> (i & 7);
    return out;
  }

  function unpackBytes(bytes) {
    return Array.from({ length: W * H }, (_, i) => (bytes[i >> 3] & (0x80 >> (i & 7))) !== 0);
  }

  // Grey levels to a frame in one step.
  function monoFrame(grey, contrast = 0, dither = true) {
    return packPixels(convert(grey, { dither, contrast: Number(contrast) || 0 }));
  }

  // Bresenham line from `from` to `to` ({x, y}, both inside the canvas), written into `pixels` (W wide) as `value`.
  function line(pixels, width, from, to, value) {
    let { x, y } = from;
    const dx = Math.abs(to.x - x);
    const dy = -Math.abs(to.y - y);
    const sx = x < to.x ? 1 : -1;
    const sy = y < to.y ? 1 : -1;
    let error = dx + dy;
    for (;;) {
      pixels[y * width + x] = value;
      if (x === to.x && y === to.y) break;
      const twice = 2 * error;
      if (twice >= dy) { error += dy; x += sx; }
      if (twice <= dx) { error += dx; y += sy; }
    }
  }

  // Pointer drawing on a canvas, as OpenGG's pencil: the left button draws, the right erases, a stroke is previewed
  // locally and `commit` gets the finished pixels once, on release. `image()` returns `{pixels}` or null (no drawing).
  function attachPencil(canvas, { image, preview, commit, onError }) {
    let stroke = null;
    let saving = false;
    function point(event) {
      const box = canvas.getBoundingClientRect();
      if (!box.width || !box.height) return null;
      const x = Math.floor(((event.clientX - box.left) * canvas.width) / box.width);
      const y = Math.floor(((event.clientY - box.top) * canvas.height) / box.height);
      return x >= 0 && x < canvas.width && y >= 0 && y < canvas.height ? { x, y } : null;
    }
    function paint(event) {
      const next = point(event);
      if (next) line(stroke.pixels, canvas.width, stroke.last || next, next, stroke.value);
      // No line across an excursion outside the canvas.
      stroke.last = next;
    }
    function detach() {
      const finished = stroke;
      stroke = null;
      if (canvas.hasPointerCapture(finished.id)) canvas.releasePointerCapture(finished.id);
      return finished;
    }
    canvas.addEventListener('pointerdown', (event) => {
      if (stroke || saving || event.isPrimary === false || ![0, 2].includes(event.button)) return;
      const current = image();
      const start = point(event);
      if (!current || !start) return;
      event.preventDefault();
      canvas.setPointerCapture(event.pointerId);
      stroke = { id: event.pointerId, pixels: current.pixels.slice(), last: start, value: event.button !== 2 };
      paint(event);
      preview(stroke.pixels);
    });
    canvas.addEventListener('pointermove', (event) => {
      if (!stroke || stroke.id !== event.pointerId) return;
      event.preventDefault();
      for (const sample of event.getCoalescedEvents?.() || []) paint(sample);
      paint(event);
      preview(stroke.pixels);
    });
    canvas.addEventListener('pointerup', async (event) => {
      if (!stroke || stroke.id !== event.pointerId) return;
      event.preventDefault();
      paint(event);
      const finished = detach();
      saving = true;
      try {
        await commit(finished.pixels);
      } catch (e) {
        onError(e);
      } finally {
        saving = false;
        preview();
      }
    });
    for (const type of ['pointercancel', 'lostpointercapture']) {
      canvas.addEventListener(type, (event) => {
        if (stroke && stroke.id === event.pointerId) { detach(); preview(); }
      });
    }
    canvas.addEventListener('contextmenu', (event) => event.preventDefault());
  }

  function hexOf(bytes) {
    return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
  }

  function bytesOf(hex) {
    return Array.from({ length: hex.length >> 1 }, (_, i) => parseInt(hex.slice(i * 2, i * 2 + 2), 16));
  }

  // Why a file cannot be used, or null.
  function fileProblem(file) {
    if (!TYPES.includes(file.type)) return `${file.type || 'this file'} is not PNG, JPEG, WebP, BMP or GIF`;
    if (file.size > MAX_FILE_BYTES) return 'the file is over 10 MB';
    return null;
  }

  function el(doc, tag, attrs = {}, children = []) {
    const node = doc.createElement(tag);
    for (const [key, value] of Object.entries(attrs)) {
      if (key === 'class') node.className = value;
      else if (key === 'text') node.textContent = value;
      else node.setAttribute(key, String(value));
    }
    for (const child of children) node.appendChild(child);
    return node;
  }

  // Width and height of an ImageBitmap or of a VideoFrame (what `ImageDecoder` gives).
  function sizeOf(image) {
    return [image.displayWidth ?? image.width, image.displayHeight ?? image.height];
  }

  // Every picture in a file as `{data, x, y, w, h}` (see greyOf), each fitted and released as soon as it is decoded:
  // every GIF frame where the webview has `ImageDecoder`, else the first only. Throws on a picture over 20 megapixels.
  async function decode(file, fit) {
    const take = (image) => {
      try {
        const [w, h] = sizeOf(image);
        if (w * h > MAX_PIXELS) throw new Error('the picture is over 20 megapixels');
        return fit(image, w, h);
      } finally {
        if (image.close) image.close();
      }
    };
    if (file.type === 'image/gif' && typeof ImageDecoder === 'function') {
      const decoder = new ImageDecoder({ data: await file.arrayBuffer(), type: file.type });
      await decoder.tracks.ready;
      const total = decoder.tracks.selectedTrack.frameCount;
      const pictures = [];
      for (let i = 0; i < Math.min(total, MAX_FRAMES); i++) pictures.push(take((await decoder.decode({ frameIndex: i })).image));
      decoder.close();
      return { pictures, note: total > MAX_FRAMES ? `only the first ${MAX_FRAMES} frames are kept` : '' };
    }
    const pictures = [take(await createImageBitmap(file))];
    return { pictures, note: file.type === 'image/gif' ? 'this webview cannot read GIF frames: only the first is used' : '' };
  }

  const MODES = [['off', 'Off'], ['monitor', 'Monitor'], ['image', 'Image']];
  const PAGES = [['auto', 'Auto'], ['cpu', 'CPU'], ['gpu', 'GPU'], ['ram', 'RAM'], ['temp', 'Temperature']];

  async function mount(doc) {
    const live = globalThis.SsggLive;
    const root = doc.getElementById('oledView');
    const tabs = doc.getElementById('viewTabs');
    const token = live && live.tokenFrom(doc);
    if (!root || !tabs || !token) return false;
    const tab = tabs.querySelector('button[data-view="oledView"]');
    if (!tab) return false;
    try {
      if (!(await live.call(token, '/api/status')).oled_screen) return false;
    } catch {
      return false;
    }
    const result = globalThis.SsggShell.resultSink(doc);
    const call = (path, body) => live.call(token, path, body);

    let mode = 'off';
    let page = 'auto';
    try {
      const saved = (await call('/api/settings')).oled || {};
      if (MODES.some(([value]) => value === saved.mode)) mode = saved.mode;
      if (PAGES.some(([value]) => value === saved.page)) page = saved.page;
    } catch (e) {
      result.textContent = `settings not read: ${e.message}`;
    }

    let greys = [];
    let frames = [new Array(FRAME_BYTES).fill(0)];
    let shown = 0;
    let timer = null;

    const work = el(doc, 'canvas', { width: W, height: H });
    const preview = el(doc, 'canvas', { width: W, height: H, class: 'oled-preview', 'aria-label': 'Preview' });
    const input = el(doc, 'input', { type: 'file', id: 'oledFile', accept: TYPES.join(',') });
    const contrast = el(doc, 'input', { type: 'range', id: 'oledContrast', min: -20, max: 100, step: 1, value: 0 });
    const dither = el(doc, 'input', { type: 'checkbox', id: 'oledDither' });
    dither.checked = true;
    const info = el(doc, 'p', { class: 'hint', text: 'No picture yet. Draw with the left mouse button, erase with the right.' });

    // Fit a picture into 128x40 on black, keeping its shape.
    function fit(image, width, height) {
      const ctx = work.getContext('2d', { willReadFrequently: true });
      ctx.fillStyle = '#000';
      ctx.fillRect(0, 0, W, H);
      const scale = Math.min(W / width, H / height);
      const [w, h] = [Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale))];
      const [x, y] = [Math.floor((W - w) / 2), Math.floor((H - h) / 2)];
      ctx.drawImage(image, x, y, w, h);
      return { data: ctx.getImageData(0, 0, W, H).data, x, y, w, h };
    }

    function paintPixels(pixels) {
      const ctx = preview.getContext('2d');
      const image = ctx.createImageData(W, H);
      for (let i = 0; i < W * H; i++) image.data.set(pixels[i] ? [255, 255, 255, 255] : [0, 0, 0, 255], i * 4);
      ctx.putImageData(image, 0, 0);
    }

    function paint(pixels) {
      if (pixels) paintPixels(pixels);
      else if (frames[shown]) paintPixels(unpackBytes(frames[shown]));
    }

    const single = () => frames.length === 1;
    const showNow = () => call('/api/oled/show', { frame: hexOf(frames[shown]) });

    function convertAll() {
      frames = greys.map((grey) => monoFrame(grey, contrast.value, dither.checked));
      shown = 0;
      if (timer) clearInterval(timer);
      timer = frames.length > 1 ? setInterval(() => { shown = (shown + 1) % frames.length; if (mode === 'image') paint(); }, FRAME_MS) : null;
      if (mode === 'image') paint();
      editing();
    }

    input.addEventListener('change', async () => {
      const file = input.files && input.files[0];
      if (!file) return;
      const problem = fileProblem(file);
      if (problem) {
        result.textContent = `not loaded: ${problem}`;
        return;
      }
      try {
        const decoded = await decode(file, fit);
        greys = greyOf(decoded.pictures);
        info.textContent = `${greys.length} frame(s)${decoded.note ? `; ${decoded.note}` : ''}`;
        convertAll();
        result.textContent = `${file.name} loaded`;
      } catch (e) {
        result.textContent = `not loaded: ${e.message}`;
      }
    });
    contrast.addEventListener('change', () => { if (greys.length) convertAll(); });
    dither.addEventListener('change', () => { if (greys.length) convertAll(); });

    async function send(promise, done) {
      try {
        result.textContent = done(await promise);
      } catch (e) {
        result.textContent = `failed: ${e.message}`;
      }
    }
    const button = (text, onClick, cls = 'btn') => {
      const b = el(doc, 'button', { type: 'button', class: cls, text });
      b.addEventListener('click', onClick);
      return b;
    };

    // Drawing, Clear, Invert and Reset work on one frame and show the result at once; an animation is shown as converted.
    async function edit(pixels) {
      frames = [packPixels(pixels)];
      shown = 0;
      paint();
      await send(showNow(), () => 'shown on the OLED');
    }
    const clearBtn = button('Clear', () => edit(new Array(W * H).fill(false)));
    const invertBtn = button('Invert', () => edit(unpackBytes(frames[0]).map((on) => !on)));
    const resetBtn = button('Reset', async () => {
      if (!greys.length) return edit(new Array(W * H).fill(false));
      convertAll();
      return send(showNow(), () => 'back to the loaded picture');
    });
    function editing() {
      for (const b of [clearBtn, invertBtn, resetBtn]) {
        if (single()) b.removeAttribute('disabled');
        else b.setAttribute('disabled', '');
      }
      preview.className = mode === 'image' && single() ? 'oled-preview draw' : 'oled-preview';
    }
    attachPencil(preview, {
      image: () => (mode === 'image' && single() ? { pixels: unpackBytes(frames[0]) } : null),
      preview: paint,
      commit: edit,
      onError: (e) => { result.textContent = `failed: ${e.message}`; },
    });

    // Mode and monitor page: a click saves at once, and a running daemon follows within a few seconds.
    const modeButtons = {};
    const pageButtons = {};
    const monitorBox = el(doc, 'div', { class: 'set-row' }, []);
    const imageBox = el(doc, 'div', {}, []);
    const offBox = el(doc, 'p', { class: 'hint', text: 'The keyboard shows its own screen.' });
    // Only a running daemon sends frames; the tab only saves the mode. The line says which of the two holds.
    const daemonLine = el(doc, 'span', { class: 'hint', text: '' });
    const startBtn = button('Start daemon', startDaemon);
    const daemonBox = el(doc, 'div', { class: 'set-row' }, [daemonLine, startBtn]);
    const ggNote = el(doc, 'p', { class: 'hint', text: 'SteelSeries GG is running and redraws the screen: close it.' });
    let refreshing = false;
    async function refreshDaemon() {
      if (mode === 'off' || root.hidden || doc.visibilityState === 'hidden' || refreshing) return;
      refreshing = true;
      try {
        const status = await call('/api/status');
        daemonLine.textContent = status.daemon_running ? 'Daemon: running'
          : 'Daemon: not running - the keyboard keeps its own screen until it runs.';
        startBtn.hidden = !!status.daemon_running;
        ggNote.hidden = !status.gg_running;
      } catch (e) {
        daemonLine.textContent = `Daemon state unknown: ${e.message}`;
        startBtn.hidden = false;
        ggNote.hidden = true;
      } finally {
        refreshing = false;
      }
    }
    let starting = false;
    async function startDaemon() {
      if (starting) return;
      starting = true;
      startBtn.setAttribute('disabled', '');
      try {
        await call('/api/daemon/start', {});
        result.textContent = 'daemon started';
      } catch (e) {
        result.textContent = `failed: ${e.message}`;
      }
      starting = false;
      startBtn.removeAttribute('disabled');
      await refreshDaemon();
    }
    function refresh() {
      daemonBox.hidden = mode === 'off';
      if (mode === 'off') ggNote.hidden = true;
      else refreshDaemon();
      for (const [value, b] of Object.entries(modeButtons)) b.setAttribute('aria-pressed', String(value === mode));
      for (const [value, b] of Object.entries(pageButtons)) b.setAttribute('aria-pressed', String(value === page));
      monitorBox.hidden = mode !== 'monitor';
      imageBox.hidden = mode !== 'image';
      offBox.hidden = mode !== 'off';
      preview.hidden = mode === 'off';
      editing();
      if (mode === 'monitor') poll();
      else if (mode === 'image') paint();
    }
    async function save(oled) {
      try {
        const reply = await call('/api/settings', { oled });
        mode = reply.oled.mode;
        page = reply.oled.page;
        result.textContent = reply.note || 'saved';
      } catch (e) {
        result.textContent = `failed: ${e.message}`;
      }
      refresh();
    }
    for (const [value, label] of MODES) modeButtons[value] = button(label, () => save({ mode: value }), 'btn seg');
    for (const [value, label] of PAGES) pageButtons[value] = button(label, () => save({ mode: 'monitor', page: value }), 'btn seg');

    // The monitor preview: one request a second while the page is shown.
    let polling = false;
    async function poll() {
      if (mode !== 'monitor' || root.hidden || doc.visibilityState === 'hidden' || polling) return;
      polling = true;
      try {
        const reply = await call(`/api/oled/monitor?page=${page}`);
        if (mode === 'monitor') paintPixels(unpackBytes(bytesOf(reply.frame)));
      } catch (e) {
        result.textContent = `monitor preview failed: ${e.message}`;
      } finally {
        polling = false;
      }
    }
    setInterval(poll, 1000);
    setInterval(refreshDaemon, 5000);

    monitorBox.appendChild(el(doc, 'span', { class: 'seg', role: 'group', 'aria-label': 'Statistics' }, Object.values(pageButtons)));
    monitorBox.appendChild(el(doc, 'p', { class: 'hint', text: 'On Windows the CPU temperature comes from LibreHardwareMonitor (see the guide).' }));
    for (const node of [
      el(doc, 'div', { class: 'set-row' }, [el(doc, 'label', { for: 'oledFile', text: 'Picture or GIF' }), input]),
      el(doc, 'div', { class: 'set-row' }, [el(doc, 'label', { for: 'oledContrast', text: 'Contrast' }), contrast]),
      el(doc, 'div', { class: 'set-row' }, [el(doc, 'label', { for: 'oledDither', text: 'Dithering' }), dither]),
      info,
      el(doc, 'div', { class: 'btnrow' }, [
        button('Show now', () => send(showNow(), () => 'shown on the OLED')),
        clearBtn,
        invertBtn,
        resetBtn,
        button('Use as screen', () => send(call('/api/oled/animation', { frames: frames.map(hexOf).join('') }),
          (reply) => `saved ${reply.frames} frame(s); ${reply.note || ''}`), 'btn primary'),
        button('Give back the screen', () => send(call('/api/oled/reset', {}), () => 'the OLED is back to the keyboard')),
      ]),
      el(doc, 'p', { class: 'hint', text: 'Use as screen saves the frames and sets the mode to Image; the daemon plays them, 100 ms per frame, and redraws the saved picture, so save a drawing with it. Close SteelSeries GG first: it redraws the screen.' }),
    ]) imageBox.appendChild(node);

    root.replaceChildren(el(doc, 'section', { class: 'panel' }, [
      el(doc, 'h2', {}, [el(doc, 'span', { text: 'OLED ' }), el(doc, 'span', { class: 'tag', text: 'experimental' })]),
      el(doc, 'div', { class: 'set-row' }, [el(doc, 'span', { text: 'Screen shows' }),
        el(doc, 'span', { class: 'seg', role: 'group', 'aria-label': 'Screen mode' }, Object.values(modeButtons))]),
      daemonBox,
      ggNote,
      monitorBox,
      preview,
      offBox,
      imageBox,
    ]));

    editing();
    refresh();
    globalThis.SsggShell.wireTabs(doc, tabs);
    // The view is hidden while mounting: look again once a click on the tab has shown it.
    tab.addEventListener('click', () => Promise.resolve().then(refreshDaemon));
    tab.hidden = false;
    tabs.hidden = false;
    return true;
  }

  globalThis.SsggOled = { FRAME_BYTES, MAX_FRAMES, convert, fileProblem, greyOf, hexOf, line, mount, monoFrame };

  if (typeof document !== 'undefined') mount(document).catch((e) => console.error('OLED tab:', e));
})();
