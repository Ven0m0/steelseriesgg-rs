// Mouse tab: DPI, polling rate, LED colour and, on a wireless model, battery. Like headset.js it appears only when
// `ssgg-gui` served the page and opened a supported mouse. Plain script (not a module) for the same reason app.js
// is. The tab reads no setting back from the mouse, so nothing is marked until a value is set from this tab. No save
// command is sent, but a mouse may keep a DPI change after unplugging, so DPI is sent only with the confirm box
// ticked (the server refuses it otherwise, as `ssgg mouse dpi` refuses without `--yes`). What the tab says about one
// model comes from the server's `capabilities` (DPI preset, zone count), never from product ID checks or per-model
// text.
'use strict';

(function () {
  const DPI_PRESETS = [400, 800, 1600, 3200];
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
    if (Number.isInteger(zones) && zones > 1) return `One steady colour on all ${zones} LED zones.`;
    return 'One steady colour on every LED zone.';
  }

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
    const setColor = (value) => send('/api/mouse/color', { color: value }, `Colour ${value}`);
    colorSet.addEventListener('click', () => setColor(colorText.value.trim()));
    colorOff.addEventListener('click', () => setColor('000000'));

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
      node('fieldset', { className: 'hs-set' }, [
        node('legend', { textContent: 'Colour' }),
        node('div', { className: 'hs-line' }, [colorPick, colorText, colorSet, colorOff]),
        node('span', { className: 'hint', textContent: colourHint(caps.zone_count) }),
      ]),
    ];

    root.replaceChildren(node('section', { className: 'panel hs-panel' }, [
      node('div', { className: 'hs-head' }, [
        node('h2', {}, [`${info.name} `, node('span', { className: 'tag', textContent: '[EXPERIMENTAL]' })]),
        node('p', { className: 'note', textContent: 'Close GG first: it can overwrite settings from other programs.' }),
        node('p', { className: 'mono note dev', textContent: pid }),
      ]),
      ...(cards.length ? [node('div', { className: 'hs-cards' }, cards)] : []),
      node('div', { className: 'hs-sets' }, fieldsets),
      result,
      node('p', { className: 'note', textContent: "Settings change at once. No save command is sent and nothing goes to config.toml, and the mouse's button bindings are never changed." }),
    ]));

    headset.wireTabs(doc, tabs);
    tab.hidden = false;
    tabs.hidden = false;
    return true;
  }

  globalThis.SsggMouse = { mount };

  if (typeof document !== 'undefined') mount(document);
})();
