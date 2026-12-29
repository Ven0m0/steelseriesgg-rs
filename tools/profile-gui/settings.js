// Settings page: theme and accent, the daemon settings in config.toml, start at login, Technical details and About.
// The theme lives in config.toml, not localStorage: the page origin is 127.0.0.1:<port> and the port can change per run.
// The Technical details switch is kept in localStorage, which the ssgg-gui port change empties on the next start.
// Appearance applies on load, whichever page is shown. Plain script (not a module) for the same reason app.js is.
'use strict';

(function () {
  const THEMES = [['auto', 'System'], ['light', 'Light'], ['dark', 'Dark']];
  const MIN_PORT = 1024;
  const MAX_PORT = 65535;

  // The theme the page paints: `auto` follows the system.
  function resolveTheme(theme, prefersLight) {
    if (theme === 'light' || theme === 'dark') return theme;
    return prefersLight ? 'light' : 'dark';
  }

  // The `--system-accent` value for the settings, or null to keep the stylesheet's fallback blue.
  function accentCss(settings) {
    const rgb = settings && settings.system_accent && Array.isArray(settings.accent) ? settings.accent : null;
    return rgb && rgb.length === 3 ? `rgb(${rgb.join(', ')})` : null;
  }

  // A GameSense port as typed: a whole number in 1024-65535, else null.
  function parsePort(text) {
    const value = String(text).trim();
    if (!/^\d+$/.test(value)) return null;
    const port = Number(value);
    return port >= MIN_PORT && port <= MAX_PORT ? port : null;
  }

  function setVar(root, name, value) {
    if (root.style.setProperty) {
      if (value === null) root.style.removeProperty(name);
      else root.style.setProperty(name, value);
    } else {
      root.style[name] = value;
    }
  }

  // Paint the theme and the accent onto the page root.
  function applyAppearance(doc, settings) {
    const root = doc.documentElement;
    if (!root) return;
    const media = typeof globalThis.matchMedia === 'function' ? globalThis.matchMedia('(prefers-color-scheme: light)') : null;
    root.setAttribute('data-theme', resolveTheme(settings.theme, Boolean(media && media.matches)));
    setVar(root, '--system-accent', accentCss(settings));
  }

  function setDev(doc, on) {
    if (doc.body) doc.body.classList.toggle('show-dev', on);
    try { globalThis.localStorage.setItem('ssgg-dev', on ? '1' : '0'); } catch { /* storage may be blocked */ }
  }

  // `request` is SsggLive.call; the selftest passes a stub server.
  async function mount(doc, request) {
    const live = globalThis.SsggLive;
    const app = globalThis.SsggProfileApp;
    const shell = globalThis.SsggShell;
    const root = doc.getElementById('settingsView');
    if (!app || !shell || !root) return false;
    const token = live && live.tokenFrom(doc);
    const send = request || (live && live.call);
    let settings = null;
    if (token && send) {
      try {
        settings = await send(token, '/api/settings');
        applyAppearance(doc, settings);
      } catch {
        settings = null;
      }
    }
    const { el } = app;
    const status = (text, kind) => shell.status(text, kind, doc);
    let dev = false;
    try { dev = globalThis.localStorage.getItem('ssgg-dev') === '1'; } catch { /* storage may be blocked */ }
    setDev(doc, dev);

    function toggle(id, label, checked, onChange, hint) {
      const input = el('input', { type: 'checkbox', id, role: 'switch' });
      input.checked = checked;
      input.addEventListener('change', () => onChange(input.checked, input));
      return el('div', { class: 'set-row' }, [el('label', { for: id, text: label }), input, hint ? el('p', { class: 'hint', text: hint }) : null]);
    }

    // POST the changed keys, show what the server says, keep what it answered.
    async function save(body, input) {
      try {
        const reply = await send(token, '/api/settings', body);
        settings = reply;
        applyAppearance(doc, settings);
        status(reply.note || 'saved to config.toml', 'ok');
        return true;
      } catch (e) {
        status(`failed: ${e.message}`, 'error');
        if (input) input.checked = !input.checked;
        return false;
      }
    }

    const cards = [];
    if (settings) {
      const themeButtons = THEMES.map(([value, label]) => {
        const button = el('button', { type: 'button', class: 'btn seg', 'data-theme-value': value, 'aria-pressed': 'false', text: label });
        button.addEventListener('click', async () => {
          if (await save({ theme: value })) markTheme();
        });
        return button;
      });
      function markTheme() {
        for (const b of themeButtons) {
          const on = b.getAttribute('data-theme-value') === settings.theme;
          b.classList.toggle('active', on);
          b.setAttribute('aria-pressed', String(on));
        }
      }
      markTheme();
      cards.push(el('section', { class: 'set-card' }, [
        el('h3', { text: 'Appearance' }),
        el('div', { class: 'set-row' }, [el('span', { text: 'Theme' }), el('span', { class: 'seg', role: 'group', 'aria-label': 'Theme' }, themeButtons)]),
        toggle('setAccent', 'Use the system accent', settings.system_accent, (on, input) => save({ system_accent: on }, input),
          settings.accent ? null : 'The system accent is not available here; the default blue is used.'),
      ]));

      const port = el('input', { type: 'number', id: 'setPort', min: MIN_PORT, max: MAX_PORT, step: 1 });
      port.value = String(settings.gamesense_port);
      const oledNow = settings.oled || {};
      const choice = (id, options, value) => {
        const select = el('select', { id }, options.map(([v, label]) => el('option', { value: v, text: label })));
        select.value = value;
        return select;
      };
      const seconds = (id, value) => {
        const input = el('input', { type: 'number', id, min: 1, max: 3600, step: 1 });
        input.value = String(value);
        return input;
      };
      const oledMode = choice('setOledMode', [['off', 'Off'], ['monitor', 'System monitor (experimental)'], ['image', 'Picture from the OLED page (experimental)']], oledNow.mode || 'off');
      const oledPage = choice('setOledPage', [['auto', 'Each in turn'], ['cpu', 'CPU'], ['gpu', 'GPU'], ['ram', 'RAM'], ['temp', 'Temperature']], oledNow.page || 'auto');
      const oledInterval = seconds('setOledInterval', oledNow.interval_secs || 1);
      const oledSwitch = seconds('setOledSwitch', oledNow.switch_secs || 5);
      const saveDaemon = el('button', { type: 'button', class: 'btn primary', id: 'setDaemonSave', text: 'Save' });
      saveDaemon.addEventListener('click', async () => {
        const value = parsePort(port.value);
        if (value === null) {
          status(`failed: the GameSense port is a whole number from ${MIN_PORT} to ${MAX_PORT}`, 'error');
          return;
        }
        const interval = Number(oledInterval.value);
        const switchSecs = Number(oledSwitch.value);
        if (![interval, switchSecs].every((n) => Number.isInteger(n) && n >= 1 && n <= 3600)) {
          status('failed: OLED intervals are whole seconds from 1 to 3600', 'error');
          return;
        }
        // The mode only when it changed here: the OLED tab's Use as screen sets it on the server meanwhile.
        const oled = { page: oledPage.value, interval_secs: interval, switch_secs: switchSecs };
        if (oledMode.value !== (oledNow.mode || 'off')) oled.mode = oledMode.value;
        await save({ gamesense_port: value, oled });
      });
      cards.push(el('section', { class: 'set-card' }, [
        el('h3', { text: 'Daemon' }),
        el('div', { class: 'set-row' }, [el('label', { for: 'setPort', text: 'GameSense port' }), port]),
        el('div', { class: 'set-row' }, [el('label', { for: 'setOledMode', text: 'OLED' }), oledMode]),
        el('div', { class: 'set-row' }, [el('label', { for: 'setOledPage', text: 'Monitor page' }), oledPage]),
        el('div', { class: 'set-row' }, [el('label', { for: 'setOledInterval', text: 'Seconds between frames' }), oledInterval]),
        el('div', { class: 'set-row' }, [el('label', { for: 'setOledSwitch', text: 'Seconds per page' }), oledSwitch]),
        el('p', { class: 'hint', text: 'A running daemon applies the OLED settings within a few seconds; the GameSense port needs a restart.' }),
        el('div', { class: 'btnrow' }, [saveDaemon]),
      ]));

      if (settings.autostart && settings.autostart.can_autostart) {
        cards.push(el('section', { class: 'set-card' }, [
          el('h3', { text: 'Startup' }),
          toggle('setAutostart', 'Start ssgg at login', Boolean(settings.autostart.enabled), async (on, input) => {
            try {
              const reply = await send(token, '/api/settings/autostart', { on });
              settings.autostart = reply.autostart;
              status(on ? 'ssgg starts at login, in the tray' : 'ssgg no longer starts at login', 'ok');
            } catch (e) {
              status(`failed: ${e.message}`, 'error');
              input.checked = !on;
            }
          }),
        ]));
      }
    }

    cards.push(el('section', { class: 'set-card' }, [
      el('h3', { text: 'Advanced' }),
      toggle('setDev', 'Technical details', dev, (on) => setDev(doc, on), 'Shows hex bytes, offsets and protocol notes.'),
    ]));
    if (settings) {
      cards.push(el('section', { class: 'set-card' }, [
        el('h3', { text: 'About' }),
        el('div', { class: 'set-row' }, [el('span', { text: 'Version' }), el('span', { class: 'set-val', text: settings.version })]),
        el('div', { class: 'set-row' }, [el('span', { text: 'Config file' }), el('span', { class: 'set-val mono', text: settings.config_path })]),
        el('div', { class: 'set-row' }, [el('span', { text: 'Source' }), el('span', { class: 'set-val mono', text: settings.source })]),
      ]));
    }

    root.replaceChildren(el('div', { class: 'settings-page' }, [
      el('div', { class: 'settings-top' }, [
        el('button', { type: 'button', class: 'btn', id: 'settingsBack', text: 'Back' }),
      ]),
      ...cards,
    ]));
    const back = doc.getElementById('settingsBack');
    const tabs = doc.getElementById('viewTabs');
    if (back && tabs) back.addEventListener('click', () => shell.showView(doc, tabs, token ? 'devicesView' : 'boardView'));
    return true;
  }

  globalThis.SsggSettings = { THEMES, accentCss, applyAppearance, mount, parsePort, resolveTheme };

  if (typeof document !== 'undefined') mount(document).catch((e) => console.error('settings page:', e));
})();
