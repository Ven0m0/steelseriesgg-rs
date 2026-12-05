// Mouse tab: DPI, polling rate, LED colour (every zone or the zones picked), save to on-board memory and, on a wireless
// model, battery. Like headset.js it appears only when `ssgg-gui` served the page and opened a supported mouse. Plain
// script (not a module) for the same reason app.js is. The tab reads no setting back from the mouse, so nothing is
// marked until a value is set from this tab. On a mouse with `capabilities.can_keep_dpi_without_save` (or one the
// server does not describe), a DPI change may stay after unplugging, so DPI is sent only with its confirm box ticked
// (the server refuses it otherwise, as `ssgg mouse dpi` refuses without `--yes`). The save has its own confirm box (as
// `ssgg mouse save --yes`) and shows only where `capabilities.can_save_settings` is true. The zone drawing places its
// markers from `capabilities.zone_places` (identifiers, no text) and shows the colours sent from this tab, since ssgg
// cannot read colours back from a mouse. What the tab says about one model comes from the server's `capabilities` (DPI
// preset, zone count, zone places, save), never from product ID checks or per-model text.
'use strict';

(function () {
  const DPI_PRESETS = [400, 800, 1600, 3200];
  const SVG_NS = ['http', '://www', '.w3', '.org/2000/svg'].join('');
  // The zone schematic: a top view of a mouse in a MAP x MAP pixel box, drawn after a top-view photo of the mouse
  // whose places are known in most detail (side strips along the top shell's lower edges, logo on the palm rest). Each
  // `zone_places` identifier has an LED shape, the point its leader line starts from, the side its toggle sits on and
  // a short label. The labels name a place on the mouse, never a model.
  const MAP = 240;
  const BODY = 'M120 6 C142 6 160 9 168 16 C175 22 176 30 175 36 C174 60 176 100 174 123 C173 145 175 160 174 170 '
    + 'C172 200 158 234 120 234 C82 234 68 200 66 170 C65 160 67 145 66 123 C64 100 66 60 65 36 C64 30 65 22 72 16 '
    + 'C80 9 98 6 120 6 Z';
  // The button split above the wheel, the top shell's lower edges (the strips sit along them) and the button behind
  // the wheel.
  const SEAMS = 'M120 6 L120 18 M98 104 C86 100 73 92 65 80 M142 104 C154 100 167 92 175 80 '
    + 'M114 82 L126 82 L126 108 L114 108 Z';
  const ZONES = {
    wheel: { d: 'M120 24 L120 66', width: 12, at: [120, 45], side: 'left', label: 'Wheel' },
    logo: { circle: [120, 198, 10], width: 5, at: [130, 198], side: 'right', label: 'Logo' },
    'left-top': { d: 'M98 105 L91 118', width: 6, at: [94, 111], side: 'left', label: 'Left strip top' },
    'left-middle': { d: 'M88 125 L82 140', width: 6, at: [85, 132], side: 'left', label: 'Left strip middle' },
    'left-bottom': { d: 'M80 147 L73 163', width: 6, at: [76, 155], side: 'left', label: 'Left strip bottom' },
    'right-top': { d: 'M142 105 L149 118', width: 6, at: [146, 111], side: 'right', label: 'Right strip top' },
    'right-middle': { d: 'M152 125 L158 140', width: 6, at: [155, 132], side: 'right', label: 'Right strip middle' },
    'right-bottom': { d: 'M160 147 L167 163', width: 6, at: [164, 155], side: 'right', label: 'Right strip bottom' },
    front: { d: 'M120 118 L120 140', width: 7, at: [120, 129], side: 'left', label: 'Front' },
    middle: { d: 'M120 148 L120 170', width: 7, at: [120, 159], side: 'right', label: 'Middle' },
    rear: { d: 'M120 178 L120 200', width: 7, at: [120, 189], side: 'left', label: 'Rear' },
  };
  const POLL_RATES = [125, 250, 500, 1000];

  function node(tag, props, children) {
    const el = document.createElement(tag);
    Object.assign(el, props);
    for (const child of children || []) el.append(child);
    return el;
  }

  // The preset sentence shows only on a mouse that keeps several DPI presets (capabilities.dpi_preset is a number);
  // the stage sentence only where the server says one value replaces the DPI stages (dpi_preset is null).
  // `caps` decides each sentence: several presets the DPI button switches (dpi_preset_count), one preset a value sets
  // (dpi_preset), or stages one value replaces (dpi_preset null); whether the mouse keeps a DPI change by itself.
  function dpiHint(caps) {
    const preset = caps.dpi_preset;
    const keeps = caps.can_keep_dpi_without_save !== false;
    let presetLine = '';
    if (Number.isInteger(caps.dpi_preset_count) && caps.dpi_preset_count > 1) {
      presetLine = ' The DPI button on the mouse switches between its presets: pick the preset to set; the other keeps its value.';
    } else if (Number.isInteger(preset)) {
      presetLine = ` This mouse keeps several DPI presets: this sets preset ${preset}, so the pointer speed changes only while preset ${preset} is active.`;
    } else if (preset === null) {
      presetLine = ' One value may replace every DPI stage the mouse holds; the stages cannot be read back first.';
    }
    let keepLine = ' The box clears after each DPI send, also a failed one.';
    if (!keeps) {
      keepLine = caps.can_save_settings === true
        ? ' The mouse keeps a DPI change after unplugging only once it is saved.'
        : ' The mouse does not keep a DPI change after unplugging.';
    }
    return `The range and step depend on the model; a value outside them is refused.${presetLine}${keepLine}`;
  }

  function colourHint(zones) {
    if (zones === 1) return 'One steady colour on its LED zone.';
    if (Number.isInteger(zones) && zones > 1) {
      return `One steady colour on the zones picked (all ${zones} LED zones when every box is ticked); the other zones keep their colour. Zone numbers are those of ssgg mouse color --zone. The zones show the colours sent from this tab: ssgg cannot read colours back from the mouse, so a zone not set here shows ? (a dashed LED on the drawing, where a light outline marks the zones picked).`;
    }
    return 'One steady colour on every LED zone.';
  }

  // Front, middle and rear give the zones' order only; the drawing then places them along the centre line.
  function orderHint(caps, count) {
    const places = zonePlaces(caps, count);
    if (!places || !places.every((place) => ['front', 'middle', 'rear'].includes(place))) return '';
    return ' The drawing shows the order of the zones, front to rear, not where the LEDs sit.';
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
    return places.length === count && places.every((place) => Object.hasOwn(ZONES, place)) ? places : null;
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
    // The confirm box only where the mouse keeps a DPI change by itself (or the server did not say).
    const needsConfirm = caps.can_keep_dpi_without_save !== false;
    const dpiConfirm = needsConfirm ? node('input', { type: 'checkbox', checked: false }) : null;
    // Preset picking only where the DPI button switches between presets that can be set one by one. `dpiSent` holds
    // the value last sent to each preset from this tab, so the value buttons follow the preset picked.
    const presetCount = Number.isInteger(caps.dpi_preset_count) && caps.dpi_preset_count > 1 ? caps.dpi_preset_count : 0;
    const dpiSent = Array.from({ length: Math.max(presetCount, 1) }, () => null);
    let preset = 1;
    const presetButtons = Array.from({ length: presetCount }, (_, i) => {
      const b = node('button', { type: 'button', className: 'btn hs-step', textContent: `Preset ${i + 1}` });
      b.dataset.value = String(i + 1);
      b.addEventListener('click', () => {
        preset = i + 1;
        mark(presetButtons, preset);
        mark(dpiButtons, dpiSent[i]);
        if (dpiSent[i]) dpiInput.value = String(dpiSent[i]);
      });
      return b;
    });
    async function setDpi(dpi) {
      if (!Number.isInteger(dpi) || dpi <= 0 || dpi > 65535) {
        result.textContent = 'DPI takes a whole number from 1 to 65535';
        return;
      }
      if (dpiConfirm && !dpiConfirm.checked) {
        result.textContent = 'DPI not sent: tick "The mouse may keep this DPI after unplugging" first';
        return;
      }
      // One tick allows one DPI write, as one arm of the control panel's Run button allows one run.
      if (dpiConfirm) dpiConfirm.checked = false;
      const body = { value: dpi };
      if (dpiConfirm) body.confirm = true;
      if (presetCount) body.preset = preset;
      if (await send('/api/mouse/dpi', body, presetCount ? `DPI ${dpi} (preset ${preset})` : `DPI ${dpi}`)) {
        dpiSent[presetCount ? preset - 1 : 0] = dpi;
        dpiInput.value = String(dpi);
        mark(dpiButtons, dpi);
      }
    }
    if (presetCount) mark(presetButtons, preset);
    dpiButtons.forEach((b) => b.addEventListener('click', () => setDpi(Number(b.dataset.value))));
    mark(dpiButtons, null);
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
    mark(pollButtons, null);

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
          // An unknown zone gets its grey from style.css: some webviews refuse var() in an SVG attribute.
          if (colour) markers[i].led.setAttribute('stroke', colour);
          else markers[i].led.removeAttribute('stroke');
          markers[i].group.classList.toggle('unknown', !sent[i]);
          markers[i].group.classList.toggle('picked', box.checked);
          markers[i].leader.classList.toggle('picked', box.checked);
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
      const places = zonePlaces(caps, zoneCount);
      const toggles = [];
      for (let i = 0; i < zoneCount; i += 1) {
        const label = places ? ZONES[places[i]].label : `Zone ${i + 1}`;
        const box = node('input', { type: 'checkbox', checked: true, ariaLabel: places ? `Zone ${i + 1}: ${label}` : label });
        box.dataset.zone = String(i + 1);
        box.addEventListener('change', paintZones);
        const swatch = node('span', { className: 'swatch mz-swatch' });
        zoneBoxes.push(box);
        swatches.push(swatch);
        const text = places ? [` ${label} `, node('span', { className: 'mz-num', textContent: String(i + 1) })] : [` ${label}`];
        toggles.push(node('label', { className: 'check' }, [box, swatch, ...text]));
      }
      const all = node('label', { className: 'check mz-all' }, [allBox, ' All zones']);
      const parts = [];
      if (places) {
        // Each side lists its zones from top to bottom in equal rows; a row's centre is where its leader line ends.
        const map = svgNode('svg', { class: 'mz-map', viewBox: `0 0 ${MAP} ${MAP}`, width: MAP, height: MAP, 'aria-hidden': 'true' }, [
          svgNode('path', { class: 'mz-body', d: BODY }),
          svgNode('path', { class: 'mz-seam', d: SEAMS }),
        ]);
        const columns = { left: [], right: [] };
        places.forEach((place, i) => columns[ZONES[place].side].push(i));
        for (const side of ['left', 'right']) columns[side].sort((a, b) => ZONES[places[a]].at[1] - ZONES[places[b]].at[1]);
        const leaders = [];
        const shapes = [];
        places.forEach((place, i) => {
          const zone = ZONES[place];
          const column = columns[zone.side];
          const rowY = ((column.indexOf(i) + 0.5) * MAP) / column.length;
          const [x, y] = zone.at;
          const [elbow, edge] = zone.side === 'left' ? [36, 0] : [MAP - 36, MAP];
          const leader = svgNode('polyline', { class: 'mz-leader', points: `${x},${y} ${elbow},${rowY} ${edge},${rowY}` });
          const shape = (cls, extra) => (zone.circle
            ? svgNode('circle', { cx: zone.circle[0], cy: zone.circle[1], r: zone.circle[2], class: cls, 'stroke-width': zone.width + extra })
            : svgNode('path', { d: zone.d, class: cls, 'stroke-width': zone.width + extra }));
          const led = shape('mz-led', 0);
          const group = svgNode('g', { class: 'mz-zone' }, [shape('mz-halo', 6), led]);
          group.dataset.zone = String(i + 1);
          group.addEventListener('click', () => {
            zoneBoxes[i].checked = !zoneBoxes[i].checked;
            paintZones();
          });
          markers[i] = { group, led, leader };
          leaders.push(leader);
          shapes.push(group);
        });
        // Leader lines under the shapes, so a line never hides an LED.
        for (const el of [...leaders, ...shapes]) map.append(el);
        const column = (side) => node('div', { className: `mz-col ${side}`, role: 'group', ariaLabel: `LED zones, ${side} side` },
          columns[side].map((i) => node('div', { className: 'mz-row' }, [toggles[i]])));
        parts.push(all, node('div', { className: 'mz-schematic' }, [column('left'), map, column('right')]));
      } else {
        parts.push(node('div', { className: 'mz-checks', role: 'group', ariaLabel: 'LED zones' }, [all, ...toggles]));
      }
      zonePicker = node('div', { className: 'mz' }, parts);
      paintZones();
    }
    async function setColor(raw) {
      // A hex code only, so the zones can show what was sent.
      const hex = live.normalizeHex(raw);
      if (!hex) {
        result.textContent = 'Colour not sent: type a hex code such as FF8000';
        return false;
      }
      const value = hex;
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
      for (const zone of picked) sent[zone - 1] = ok ? hex : null;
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
        ...(presetCount ? [node('div', { className: 'hs-steps', role: 'group', ariaLabel: 'DPI preset to set' }, presetButtons)] : []),
        node('div', { className: 'hs-steps', role: 'group', ariaLabel: 'DPI values' }, dpiButtons),
        node('div', { className: 'hs-line' }, [dpiInput, dpiSet]),
        ...(dpiConfirm ? [node('label', { className: 'hs-persist' }, [dpiConfirm, ' The mouse may keep this DPI after unplugging'])] : []),
        node('span', { className: 'hint', textContent: dpiHint(caps) }),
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
        node('span', { className: 'hint', textContent: colourHint(caps.zone_count) + orderHint(caps, zoneCount) }),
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
