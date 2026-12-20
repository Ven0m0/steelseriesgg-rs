// OLED tab [EXPERIMENTAL]: turn a picture or a GIF into 128x40 one-bit frames, show one on the keyboard's screen
// now, or save them for the daemon (`[oled] mode = "image"`). Like the other device tabs it appears only when
// `ssgg-gui` served the page (the page carries a token). Plain script (not a module) for the same reason app.js is.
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

  // Grey levels (0-255, W * H, row by row) to a row-major frame, MSB = leftmost pixel, the layout `ssgg oled show`
  // takes. `contrast` -100..100 stretches the levels around the middle; `dither` spreads the rounding error
  // (Floyd-Steinberg) instead of a hard threshold.
  function monoFrame(grey, contrast = 0, dither = true) {
    const c = Math.max(-100, Math.min(100, Number(contrast) || 0));
    const factor = (259 * (c + 255)) / (255 * (259 - c));
    const level = Float32Array.from(grey, (v) => Math.max(0, Math.min(255, factor * (v - 128) + 128)));
    const out = new Array(FRAME_BYTES).fill(0);
    for (let y = 0; y < H; y++) {
      for (let x = 0; x < W; x++) {
        const i = y * W + x;
        const on = level[i] >= 128;
        if (on) out[y * (W / 8) + (x >> 3)] |= 0x80 >> (x & 7);
        if (!dither) continue;
        const err = level[i] - (on ? 255 : 0);
        if (x + 1 < W) level[i + 1] += (err * 7) / 16;
        if (y + 1 < H) {
          if (x > 0) level[i + W - 1] += (err * 3) / 16;
          level[i + W] += (err * 5) / 16;
          if (x + 1 < W) level[i + W + 1] += err / 16;
        }
      }
    }
    return out;
  }

  // RGBA pixels (W * H * 4) to grey levels; transparent pixels count as black, the colour of an unlit OLED.
  function greyOf(rgba) {
    const grey = new Float32Array(W * H);
    for (let i = 0; i < grey.length; i++) {
      const [r, g, b, a] = [rgba[i * 4], rgba[i * 4 + 1], rgba[i * 4 + 2], rgba[i * 4 + 3]];
      grey[i] = ((0.299 * r + 0.587 * g + 0.114 * b) * a) / 255;
    }
    return grey;
  }

  function hexOf(bytes) {
    return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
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

  // The grey levels of every picture in a file, each converted and released as soon as it is decoded: every GIF
  // frame where the webview has `ImageDecoder`, else the first only. Throws on a picture over 20 megapixels.
  async function decode(file, toGrey) {
    const take = (image) => {
      try {
        const [w, h] = sizeOf(image);
        if (w * h > MAX_PIXELS) throw new Error('the picture is over 20 megapixels');
        return toGrey(image, w, h);
      } finally {
        if (image.close) image.close();
      }
    };
    if (file.type === 'image/gif' && typeof ImageDecoder === 'function') {
      const decoder = new ImageDecoder({ data: await file.arrayBuffer(), type: file.type });
      await decoder.tracks.ready;
      const total = decoder.tracks.selectedTrack.frameCount;
      const greys = [];
      for (let i = 0; i < Math.min(total, MAX_FRAMES); i++) greys.push(take((await decoder.decode({ frameIndex: i })).image));
      decoder.close();
      return { greys, note: total > MAX_FRAMES ? `only the first ${MAX_FRAMES} frames are kept` : '' };
    }
    const greys = [take(await createImageBitmap(file))];
    return { greys, note: file.type === 'image/gif' ? 'this webview cannot read GIF frames: only the first is used' : '' };
  }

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

    let greys = [];
    let frames = [];
    let shown = 0;
    let timer = null;

    const work = el(doc, 'canvas', { width: W, height: H });
    const preview = el(doc, 'canvas', { width: W, height: H, class: 'oled-preview', 'aria-label': 'Preview' });
    const input = el(doc, 'input', { type: 'file', id: 'oledFile', accept: TYPES.join(',') });
    const contrast = el(doc, 'input', { type: 'range', id: 'oledContrast', min: -100, max: 100, step: 1, value: 0 });
    const dither = el(doc, 'input', { type: 'checkbox', id: 'oledDither' });
    dither.checked = true;
    const info = el(doc, 'p', { class: 'hint', text: 'No picture yet.' });

    // Fit a picture into 128x40 on black, keeping its shape.
    function greyFrom(image, width, height) {
      const ctx = work.getContext('2d', { willReadFrequently: true });
      ctx.fillStyle = '#000';
      ctx.fillRect(0, 0, W, H);
      const scale = Math.min(W / width, H / height);
      const [w, h] = [width * scale, height * scale];
      ctx.drawImage(image, (W - w) / 2, (H - h) / 2, w, h);
      return greyOf(ctx.getImageData(0, 0, W, H).data);
    }

    function paint() {
      const frame = frames[shown];
      if (!frame) return;
      const ctx = preview.getContext('2d');
      const pixels = ctx.createImageData(W, H);
      for (let i = 0; i < W * H; i++) {
        const lit = frame[(i / W | 0) * (W / 8) + ((i % W) >> 3)] & (0x80 >> (i % W & 7));
        pixels.data.set(lit ? [255, 255, 255, 255] : [0, 0, 0, 255], i * 4);
      }
      ctx.putImageData(pixels, 0, 0);
    }

    function convert() {
      frames = greys.map((grey) => monoFrame(grey, contrast.value, dither.checked));
      shown = 0;
      if (timer) clearInterval(timer);
      timer = frames.length > 1 ? setInterval(() => { shown = (shown + 1) % frames.length; paint(); }, FRAME_MS) : null;
      paint();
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
        const decoded = await decode(file, greyFrom);
        greys = decoded.greys;
        info.textContent = `${greys.length} frame(s)${decoded.note ? `; ${decoded.note}` : ''}`;
        convert();
        result.textContent = `${file.name} loaded`;
      } catch (e) {
        result.textContent = `not loaded: ${e.message}`;
      }
    });
    contrast.addEventListener('change', () => { if (greys.length) convert(); });
    dither.addEventListener('change', () => { if (greys.length) convert(); });

    async function send(path, body, done) {
      try {
        const reply = await call(path, body);
        result.textContent = done(reply);
      } catch (e) {
        result.textContent = `failed: ${e.message}`;
      }
    }
    const button = (text, onClick, cls = 'btn') => {
      const b = el(doc, 'button', { type: 'button', class: cls, text });
      b.addEventListener('click', onClick);
      return b;
    };
    const needFrames = (action) => () => (frames.length ? action() : (result.textContent = 'failed: load a picture first'));

    root.replaceChildren(el(doc, 'section', { class: 'panel' }, [
      el(doc, 'h2', {}, [el(doc, 'span', { text: 'OLED ' }), el(doc, 'span', { class: 'tag', text: 'experimental' })]),
      el(doc, 'div', { class: 'set-row' }, [el(doc, 'label', { for: 'oledFile', text: 'Picture or GIF' }), input]),
      el(doc, 'div', { class: 'set-row' }, [el(doc, 'label', { for: 'oledContrast', text: 'Contrast' }), contrast]),
      el(doc, 'div', { class: 'set-row' }, [el(doc, 'label', { for: 'oledDither', text: 'Dithering' }), dither]),
      preview,
      info,
      el(doc, 'div', { class: 'btnrow' }, [
        button('Show now', needFrames(() => send('/api/oled/show', { frame: hexOf(frames[shown]) }, () => 'shown on the OLED'))),
        button('Use as screen', needFrames(() => send('/api/oled/animation', { frames: frames.map(hexOf).join('') },
          (reply) => `saved ${reply.frames} frame(s); ${reply.note || ''}`)), 'btn primary'),
        button('Give back the screen', () => send('/api/oled/reset', {}, () => 'the OLED is back to the keyboard')),
      ]),
      el(doc, 'p', { class: 'hint', text: 'Use as screen saves the frames and sets the OLED to Picture in Settings; the daemon plays them, 100 ms per frame. Close SteelSeries GG first: it redraws the screen.' }),
    ]));

    globalThis.SsggShell.wireTabs(doc, tabs);
    tab.hidden = false;
    tabs.hidden = false;
    return true;
  }

  globalThis.SsggOled = { FRAME_BYTES, MAX_FRAMES, fileProblem, greyOf, hexOf, monoFrame, mount };

  if (typeof document !== 'undefined') mount(document).catch((e) => console.error('OLED tab:', e));
})();
