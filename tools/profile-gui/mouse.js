// Mouse tab: DPI, polling rate, LED colour (every zone or the zones picked), save to on-board memory and, on a wireless model,
// battery. Like headset.js it appears only when `ssgg-gui` served the page and opened a supported mouse. Plain script
// (not a module) for the same reason app.js is. The tab reads no setting back from the mouse, so nothing is marked
// until a value is set from this tab. A mouse may keep a DPI change after unplugging, so DPI is sent only with its
// confirm box ticked (the server refuses it otherwise, as `ssgg mouse dpi` refuses without `--yes`). The save has its
// own confirm box (as `ssgg mouse save --yes`) and shows only where `capabilities.can_save_settings` is true. The zone
// drawing places its markers from `capabilities.zone_places` (identifiers, no text) and shows the colours sent from
// this tab, since ssgg cannot read colours back from a mouse. What the tab says about one model comes from the
// server's `capabilities` (DPI preset, zone count, zone places, save), never from product ID checks or per-model
// text.
'use strict';

(function () {
  const DPI_PRESETS = [400, 800, 1600, 3200];
  const SVG_NS = ['http', '://www', '.w3', '.org/2000/svg'].join('');
  // Marker centres on the generic top-view outline below (viewBox 0 0 100 150), by `zone_places` identifier.
  const ZONE_XY = {
    wheel: [50, 27], logo: [50, 102],
    'left-top': [21, 54], 'left-middle': [18, 80], 'left-bottom': [21, 106],
    'right-top': [79, 54], 'right-middle': [82, 80], 'right-bottom': [79, 106],
    front: [50, 46], middle: [50, 82], rear: [50, 118],
  };
  const OUTLINE = 'M50 6 C78 6 88 30 88 62 L86 112 C84 134 68 144 50 144 C32 144 16 134 14 112 L12 62 C12 30 22 6 50 6 Z';
  const POLL_RATES = [125, 250, 500, 1000];

  function node(tag, props, children) {
    const el = document.createElement(tag);
    Object.assign(el, props);
    for (const child of children || []) el.append(child);
    return el;
  }

  // The preset sentence shows only on a mouse that keeps several DPI presets (capabilities.dpi_preset is a number);
  // the stage sentence only where the server says one value replaces the DPI stages (dpi_preset is null).
  function dpiHint(preset) {
    let presetLine = '';
    if (Number.isInteger(preset)) {
      presetLine = ` This mouse keeps several DPI presets: this sets preset ${preset}, so the pointer speed changes only while preset ${preset} is active.`;
    } else if (preset === null) {
      presetLine = ' One value may replace every DPI stage the mouse holds; the stages cannot be read back first.';
    }
    return `The range and step depend on the model; a value outside them is refused.${presetLine} The box clears after each DPI send, also a failed one.`;
  }

  function colourHint(zones) {
    if (zones === 1) return 'One steady colour on its LED zone.';
    if (Number.isInteger(zones) && zones > 1) {
      return `One steady colour on the zones picked (all ${zones} LED zones when every box is ticked); the other zones keep their colour. Zone numbers are those of ssgg mouse color --zone. The zones show the colours sent from this tab: ssgg cannot read colours back from the mouse, so a zone not set here shows ? (a dashed outline on the drawing, where a ring marks the zones picked).`;
    }
    return 'One steady colour on every LED zone.';
  }

  function svgNode(tag, attrs, children) {
    const el = document.createElementNS(SVG_NS, tag);
    for (const [name, value] of Object.entries(attrs)) el.setAttribute(name, String(value));
    for (const child of children || []) el.append(child);
    return el;
  }

  // The places draw only when there is one known place per zone; otherwise the boxes alone pick the zones.
  function zonePlaces(caps, count) {
    const places = Array.isArray(caps.zone_places) ? caps.zone_places : [];
    return places.length === count && places.every((place) => place in ZONE_XY) ? places : null;
  }

  const SAVE_HINT = 'Writes the running settings (DPI, polling rate, colour) to the mouse\'s on-board memory, so they stay after unplugging. A colour sent from this tab replaces the lighting effect stored by GG, which ssgg cannot write back. The box clears after each save, also a failed one.';

  function mark(buttons, value) {
    for (const b of buttons) {
      const on = Number(b.dataset.value) === value;
      b.classList.toggle('active', on);
      b.setAttribute('aria-pressed', String(on));
    }
  }

  async function mount(doc) {
    const live = globalThis.SsggLive;
    const headset = globalThis.SsggHeadset;
    const root = doc.getElementById('mouseView');
    const tabs = doc.getElementById('viewTabs');
    const token = live && live.tokenFrom(doc);
    if (!root || !tabs || !headset || !token) return false;
    const tab = tabs.querySelector('button[data-view="mouseView"]');
    if (!tab) return false;
    let info;
    try {
      const status = await live.call(token, '/api/status');
      if (!status.mouse) return false;
      info = await live.call(token, '/api/mouse');
    } catch {
      return false;
    }
    const call = (path, body) => live.call(token, path, body);
    const caps = info.capabilities || {};
    const pid = `1038:${info.product_id.toString(16).toUpperCase().padStart(4, '0')}`;
    const result = node('p', { className: 'mono note' });
    result.setAttribute('aria-live', 'polite');

    async function send(path, body, label) {
      try {
        await call(path, body);
        result.textContent = `${label} sent`;
        return true;
      } catch (e) {
        result.textContent = `${label} not changed: ${e.message}`;
        return false;
      }
    }

    // --- DPI: presets plus any value the model accepts; the server answers an off-grid value with the range ---
    const dpiInput = node('input', { type: 'number', min: 50, max: 18000, step: 50, value: 800, ariaLabel: 'DPI' });
    const dpiSet = node('button', { type: 'button', className: 'btn', textContent: 'Set' });
    const dpiButtons = DPI_PRESETS.map((dpi) => node('button', { type: 'button', className: 'btn hs-step', textContent: String(dpi) }));
    dpiButtons.forEach((b, i) => { b.dataset.value = String(DPI_PRESETS[i]); });
    const dpiConfirm = node('input', { type: 'checkbox', checked: false });
    async function setDpi(dpi) {
      if (!Number.isInteger(dpi) || dpi <= 0 || dpi > 65535) {
        result.textContent = 'DPI takes a whole number from 1 to 65535';
        return;
      }
      if (!dpiConfirm.checked) {
        result.textContent = 'DPI not sent: tick "The mouse may keep this DPI after unplugging" first';
        return;
      }
      // One tick allows one DPI write, as one arm of the control panel's Run button allows one run.
      dpiConfirm.checked = false;
      if (await send('/api/mouse/dpi', { value: dpi, confirm: true }, `DPI ${dpi}`)) {
        dpiInput.value = String(dpi);
        mark(dpiButtons, dpi);
      }
    }
    dpiButtons.forEach((b) => b.addEventListener('click', () => setDpi(Number(b.dataset.value))));
    dpiSet.addEventListener('click', () => setDpi(Number(dpiInput.value)));

    // --- polling rate ---
    const pollButtons = POLL_RATES.map((hz) => node('button', { type: 'button', className: 'btn hs-step', textContent: `${hz} Hz` }));
    pollButtons.forEach((b, i) => {
      b.dataset.value = String(POLL_RATES[i]);
      b.addEventListener('click', async () => {
        const hz = POLL_RATES[i];
        if (await send('/api/mouse/poll-rate', { value: hz }, `Polling rate ${hz} Hz`)) mark(pollButtons, hz);
      });
    });

    // --- colour of every LED zone ---
    const colorPick = node('input', { type: 'color', value: '#ff8000', ariaLabel: 'LED colour' });
    const colorText = node('input', { type: 'text', className: 'mono', value: 'FF8000', size: 8, ariaLabel: 'LED colour hex' });
    const colorSet = node('button', { type: 'button', className: 'btn', textContent: 'Set colour' });
    const colorOff = node('button', { type: 'button', className: 'btn', textContent: 'Off' });
    colorPick.addEventListener('input', () => { colorText.value = colorPick.value.slice(1).toUpperCase(); });
    colorText.addEventListener('change', () => {
      const hex = live.normalizeHex(colorText.value);
      if (hex) colorPick.value = `#${hex.toLowerCase()}`;
    });
    // Zone picking only where the mouse has more than one zone: one box per zone (1-based, as --zone) plus "All
    // zones", and a drawing whose markers toggle the same boxes. `sent` holds the colour last sent to each zone from
    // this tab, or null where it is unknown (never sent, or a send that failed).
    const zoneCount = Number.isInteger(caps.zone_count) ? caps.zone_count : 0;
    const sent = Array.from({ length: Math.max(zoneCount, 0) }, () => null);
    const zoneBoxes = [];
    const swatches = [];
    const markers = [];
    let zonePicker = null;
    let allBox = null;
    function paintZones() {
      zoneBoxes.forEach((box, i) => {
        const colour = sent[i] ? `#${sent[i]}` : '';
        swatches[i].style.background = colour;
        swatches[i].textContent = sent[i] ? '' : '?';
        if (markers[i]) {
          markers[i].circle.setAttribute('fill', colour || 'var(--raised)');
          markers[i].group.classList.toggle('unknown', !sent[i]);
          markers[i].group.classList.toggle('picked', box.checked);
        }
      });
      if (allBox) allBox.checked = zoneBoxes.every((box) => box.checked);
    }
    if (zoneCount > 1) {
      allBox = node('input', { type: 'checkbox', checked: true, ariaLabel: 'All zones' });
      allBox.addEventListener('change', () => {
        for (const box of zoneBoxes) box.checked = allBox.checked;
        paintZones();
      });
      const chips = [node('label', { className: 'check mz-all' }, [allBox, ' All zones'])];
      for (let i = 0; i < zoneCount; i += 1) {
        const box = node('input', { type: 'checkbox', checked: true, ariaLabel: `Zone ${i + 1}` });
        box.dataset.zone = String(i + 1);
        box.addEventListener('change', paintZones);
        const swatch = node('span', { className: 'swatch mz-swatch' });
        zoneBoxes.push(box);
        swatches.push(swatch);
        chips.push(node('label', { className: 'check' }, [box, swatch, ` Zone ${i + 1}`]));
      }
      const places = zonePlaces(caps, zoneCount);
      const parts = [];
      if (places) {
        const map = svgNode('svg', { class: 'mz-map', viewBox: '0 0 100 150', 'aria-hidden': 'true' }, [
          svgNode('path', { class: 'mz-body', d: OUTLINE }),
          svgNode('path', { class: 'mz-seam', d: 'M50 6 L50 46 M13 46 C30 50 70 50 87 46' }),
        ]);
        places.forEach((place, i) => {
          const [x, y] = ZONE_XY[place];
          const circle = svgNode('circle', { cx: x, cy: y, r: 7.5 });
          const group = svgNode('g', { class: 'mz-zone' }, [
            svgNode('circle', { cx: x, cy: y, r: 11, class: 'mz-ring' }),
            circle,
            svgNode('text', { x, y: y + 3.5 }, [String(i + 1)]),
          ]);
          group.addEventListener('click', () => {
            zoneBoxes[i].checked = !zoneBoxes[i].checked;
            paintZones();
          });
          markers.push({ group, circle });
          map.append(group);
        });
        parts.push(map);
      }
      parts.push(node('div', { className: 'mz-checks', role: 'group', ariaLabel: 'LED zones' }, chips));
      zonePicker = node('div', { className: 'mz' }, parts);
      paintZones();
    }
    async function setColor(value) {
      const hex = live.normalizeHex(value);
      if (!zonePicker) return send('/api/mouse/color', { color: value }, `Colour ${value}`);
      const picked = zoneBoxes.filter((box) => box.checked).map((box) => Number(box.dataset.zone));
      if (picked.length === 0) {
        result.textContent = 'Colour not sent: pick at least one zone';
        return false;
      }
      const all = picked.length === zoneCount;
      const ok = all
        ? await send('/api/mouse/color', { color: value }, `Colour ${value}`)
        : await send('/api/mouse/color', { color: value, zones: picked }, `Colour ${value} on zone${picked.length > 1 ? 's' : ''} ${picked.join(', ')}`);
      for (const zone of picked) sent[zone - 1] = ok && hex ? hex : null;
      paintZones();
      return ok;
    }
    colorSet.addEventListener('click', () => setColor(colorText.value.trim()));
    colorOff.addEventListener('click', () => setColor('000000'));

    // --- save to on-board memory: one tick allows one save, as for DPI ---
    const saveConfirm = node('input', { type: 'checkbox', checked: false });
    const saveButton = node('button', { type: 'button', className: 'btn', textContent: 'Save to mouse' });
    saveButton.addEventListener('click', async () => {
      if (!saveConfirm.checked) {
        result.textContent = 'Not saved: tick "The mouse keeps its current settings after unplugging" first';
        return;
      }
      saveConfirm.checked = false;
      try {
        await call('/api/mouse/save', { confirm: true });
        result.textContent = 'Save request sent';
      } catch (e) {
        result.textContent = `Settings not saved: ${e.message}`;
      }
    });

    const cards = [];
    if (info.battery_percent != null) {
      cards.push(node('div', { className: 'hs-card' }, [
        node('span', { className: 'hint', textContent: 'Battery' }),
        node('div', { className: 'hs-line' }, [node('strong', { textContent: `${info.battery_percent}%` })]),
      ]));
    }

    const fieldsets = [
      node('fieldset', { className: 'hs-set' }, [
        node('legend', { textContent: 'DPI' }),
        node('div', { className: 'hs-steps', role: 'group', ariaLabel: 'DPI presets' }, dpiButtons),
        node('div', { className: 'hs-line' }, [dpiInput, dpiSet]),
        node('label', { className: 'hs-persist' }, [dpiConfirm, ' The mouse may keep this DPI after unplugging']),
        node('span', { className: 'hint', textContent: dpiHint(caps.dpi_preset) }),
      ]),
      node('fieldset', { className: 'hs-set' }, [
        node('legend', { textContent: 'Polling rate' }),
        node('div', { className: 'hs-steps', role: 'group', ariaLabel: 'Polling rate' }, pollButtons),
        node('span', { className: 'hint', textContent: 'Reports per second the mouse sends.' }),
      ]),
      node('fieldset', { className: zonePicker ? 'hs-set mz-set' : 'hs-set' }, [
        node('legend', { textContent: 'Colour' }),
        ...(zonePicker ? [zonePicker] : []),
        node('div', { className: 'hs-line' }, [colorPick, colorText, colorSet, colorOff]),
        node('span', { className: 'hint', textContent: colourHint(caps.zone_count) }),
      ]),
    ];
    if (caps.can_save_settings === true) {
      fieldsets.push(node('fieldset', { className: 'hs-set' }, [
        node('legend', { textContent: 'Save' }),
        node('label', { className: 'hs-persist' }, [saveConfirm, ' The mouse keeps its current settings after unplugging']),
        node('div', { className: 'hs-line' }, [saveButton]),
        node('span', { className: 'hint', textContent: SAVE_HINT }),
      ]));
    }

    root.replaceChildren(node('section', { className: 'panel hs-panel' }, [
      node('div', { className: 'hs-head' }, [
        node('h2', {}, [`${info.name} `, node('span', { className: 'tag', textContent: '[EXPERIMENTAL]' })]),
        node('p', { className: 'note', textContent: 'Close GG first: it can overwrite settings from other programs.' }),
        node('p', { className: 'mono note dev', textContent: pid }),
      ]),
      ...(cards.length ? [node('div', { className: 'hs-cards' }, cards)] : []),
      node('div', { className: 'hs-sets' }, fieldsets),
      result,
      node('p', { className: 'note', textContent: caps.can_save_settings === true
        ? "Settings change at once. A save command is sent only from Save, nothing goes to config.toml, and the mouse's button bindings are never changed."
        : "Settings change at once. No save command is sent and nothing goes to config.toml, and the mouse's button bindings are never changed." }),
    ]));

    headset.wireTabs(doc, tabs);
    tab.hidden = false;
    tabs.hidden = false;
    return true;
  }

  globalThis.SsggMouse = { mount };

  if (typeof document !== 'undefined') mount(document);
})();
