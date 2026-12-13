// Devices page (home): one card per device `/api/status` reports; a click opens that device's tab. Also fills the
// sidebar's device chip. Served by `ssgg-gui` only: a page opened from a file has no token, and no Devices page.
// Plain script (not a module) for the same reason app.js is.
'use strict';

(function () {
  // [status key, page the card opens, kind shown on the card]
  const KINDS = [['keyboard', 'boardView', 'Keyboard'], ['headset', 'headsetView', 'Headset'], ['mouse', 'mouseView', 'Mouse']];

  // The cards for a `/api/status` reply, in tab order.
  function cardsFor(status) {
    return KINDS.filter(([key]) => status && status[key]).map(([key, view, kind]) => ({ key, view, kind, name: status[key] }));
  }

  // `request` is SsggLive.call; the selftest passes a stub server.
  async function mount(doc, request) {
    const live = globalThis.SsggLive;
    const app = globalThis.SsggProfileApp;
    const shell = globalThis.SsggShell;
    const root = doc.getElementById('devicesView');
    const tabs = doc.getElementById('viewTabs');
    const token = live && live.tokenFrom(doc);
    if (!app || !shell || !root || !tabs || !token) return false;
    const send = request || live.call;
    let status;
    try {
      status = await send(token, '/api/status');
    } catch (e) {
      shell.status(`failed: ${e.message}`, 'error', doc);
      return false;
    }
    const { el } = app;
    const cards = cardsFor(status);
    const chip = doc.getElementById('deviceChip');
    if (chip) {
      chip.textContent = status.keyboard || 'no keyboard';
      chip.classList.toggle('on', Boolean(status.keyboard));
    }
    const nodes = cards.map((card) => {
      const button = el('button', { type: 'button', class: 'dev-card', 'data-view': card.view }, [
        el('strong', { text: card.name }),
        el('span', { text: card.kind }),
      ]);
      button.addEventListener('click', () => shell.showView(doc, tabs, card.view));
      return button;
    });
    root.replaceChildren(
      cards.length
        ? el('div', { class: 'dev-cards' }, nodes)
        : el('p', { class: 'dev-empty', text: 'No SteelSeries device was opened. Plug one in and restart ssgg-gui; a profile file can still be edited under Keyboard.' }),
    );
    shell.wireTabs(doc, tabs);
    return true;
  }

  globalThis.SsggDevices = { cardsFor, mount };

  if (typeof document !== 'undefined') mount(document).catch((e) => console.error('devices page:', e));
})();
