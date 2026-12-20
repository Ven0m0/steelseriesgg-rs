// Engine-style layout of the profile editor, and the device tab bar (Keyboard / Lighting / Headset / Mouse): section tabs over the board, the custom-binding list left of it, and a
// bottom bar with the change count and Save. Layout only: after every app.js render it moves the panels app.js built
// into the section they belong to. Plain script (not a module) for the same reason app.js is.
'use strict';

(function () {
  // Sections that show the key panel and the binding list for one layer of the board.
  const KEY_PAGES = ['bindings', 'meta'];

  // The sections the loaded profile has data for, in tab order. Every valid file has both layers.
  function pagesFor(app, doc) {
    const pages = [...KEY_PAGES];
    if (app.rapidTap(doc)) pages.push('actuation');
    if (doc.oled || app.lighting(doc) || app.macroBlockBytes(doc)) pages.push('settings');
    return pages;
  }

  // Puts the panels of the last render where section `wanted` shows them; returns the section shown. The panel order
  // is `panelPlan`'s `below` list: header, custom bindings, macros, lighting, Rapid Tap, changes.
  function layout(app, els, wanted) {
    const file = app.activeFile();
    const panels = [...els.below.children];
    if (!file || panels.length !== 6) return wanted;
    const [header, bindings, macros, lighting, rapid, changes] = panels;
    const pages = pagesFor(app, file.doc);
    let page = pages.includes(wanted) ? wanted : KEY_PAGES[0];
    // The binding list can jump to the other layer: the key section follows the layer the board shows.
    if (KEY_PAGES.includes(page)) page = app.state.layer === app.LAYER_META ? 'meta' : 'bindings';
    for (const button of els.tabs.querySelectorAll('button[data-page]')) {
      const on = button.dataset.page === page;
      button.hidden = !pages.includes(button.dataset.page);
      button.classList.toggle('active', on);
      button.setAttribute('aria-pressed', String(on));
    }
    els.tabs.hidden = false;
    const keys = KEY_PAGES.includes(page);
    els.left.replaceChildren(bindings);
    els.left.hidden = !keys;
    els.main.classList.toggle('with-left', keys);
    if (page === 'actuation') els.inspector.replaceChildren(rapid);
    if (page === 'settings') els.inspector.replaceChildren(app.renderOledPanel(file));
    els.below.replaceChildren(lighting, macros, header);
    els.below.hidden = page !== 'settings';
    els.changes.replaceChildren(changes);
    return page;
  }

  // Wires the section tabs; returns the function main.js runs after every render.
  function mount(app, els) {
    let page = KEY_PAGES[0];
    for (const button of els.tabs.querySelectorAll('button[data-page]')) {
      button.addEventListener('click', () => {
        page = button.dataset.page;
        if (page === 'bindings') app.state.layer = app.LAYER_BASE;
        if (page === 'meta') app.state.layer = app.LAYER_META;
        app.render();
      });
    }
    return () => { page = layout(app, els, page); };
  }

  // Every page the shell shows, with the title over it. Devices and Settings hide the sidebar, as OpenGG does.
  const PAGES = { devicesView: 'Devices', boardView: 'Keyboard', lightingView: 'Lighting', headsetView: 'Headset', mouseView: 'Mouse', oledView: 'OLED', settingsView: 'Settings' };
  const NO_SIDEBAR = ['devicesView', 'settingsView'];

  // Show one page and mark its sidebar tab. `tabs` is the device nav; pages without a tab (Devices, Settings) clear it.
  function showView(doc, tabs, id) {
    for (const button of tabs.querySelectorAll('button[data-view]')) {
      const on = button.dataset.view === id;
      button.classList.toggle('active', on);
      button.setAttribute('aria-pressed', String(on));
    }
    for (const page of Object.keys(PAGES)) {
      const view = doc.getElementById(page);
      if (view) view.hidden = page !== id;
    }
    if (doc.body && doc.body.classList) doc.body.classList.toggle('no-side', NO_SIDEBAR.includes(id));
    const title = doc.getElementById('pageTitle');
    if (title && PAGES[id]) title.textContent = PAGES[id];
    status('', 'info', doc);
  }

  // Give every tab button, and every `data-goto` button (brand, gear), one click handler that switches the page;
  // every device tab calls this, and the first call wins, so a click switches the page once whichever tab mounted first.
  function wireTabs(doc, tabs) {
    if (tabs.dataset.wired) return;
    tabs.dataset.wired = 'true';
    for (const button of tabs.querySelectorAll('button[data-view]')) {
      button.addEventListener('click', () => showView(doc, tabs, button.dataset.view));
    }
    for (const id of ['homeBtn', 'settingsBtn']) {
      const button = doc.getElementById(id);
      if (button) button.addEventListener('click', () => showView(doc, tabs, button.dataset.goto));
    }
  }

  // The status bar takes every result and error line of every page.
  function status(text, kind = 'info', doc = globalThis.document) {
    const node = doc && doc.getElementById ? doc.getElementById('status') : null;
    if (!node) return;
    node.textContent = String(text);
    node.setAttribute('data-kind', kind);
  }
  const ERROR_TEXT = /\b(failed|not (changed|sent|saved|written)|refused|error)\b/i;
  // A stand-in for the `result` paragraph the tabs used to carry: assigning `textContent` writes the status bar.
  function resultSink(doc) {
    return {
      set textContent(text) { status(text, !text ? 'info' : ERROR_TEXT.test(text) ? 'error' : 'ok', doc); },
    };
  }

  // In-page confirm popup (window.confirm blocks the webview). Resolves true on the confirm button, false on cancel
  // or Escape. `host` is where the backdrop goes; `app.el` builds the nodes.
  function popup(app, host, { title, lines = [], changes = [], confirm = 'OK', cancel = 'Cancel' }) {
    const { el } = app;
    return new Promise((resolve) => {
      const opener = host.ownerDocument && host.ownerDocument.activeElement ? host.ownerDocument.activeElement : null;
      const done = (answer) => {
        backdrop.remove();
        if (opener && opener.focus) opener.focus();
        resolve(answer);
      };
      const yes = el('button', { type: 'button', class: 'btn primary', 'data-popup': 'confirm', text: confirm });
      const no = el('button', { type: 'button', class: 'btn', 'data-popup': 'cancel', text: cancel });
      yes.addEventListener('click', () => done(true));
      no.addEventListener('click', () => done(false));
      const backdrop = el('div', { class: 'popup-backdrop' }, [
        el('div', { class: 'popup', role: 'dialog', 'aria-modal': 'true', 'aria-label': title }, [
          el('h2', { text: title }),
          changes.length ? el('ul', { class: 'changes' }, changes.map((c) => el('li', { text: c }))) : null,
          lines.length ? el('ul', {}, lines.map((l) => el('li', { text: l }))) : null,
          el('div', { class: 'btnrow' }, [no, yes]),
        ]),
      ]);
      // Escape cancels; Tab stays between the two buttons (the page behind is not reachable while the popup is open).
      backdrop.addEventListener('keydown', (event) => {
        if (event.key === 'Escape') done(false);
        if (event.key === 'Tab' && yes.focus && no.focus) {
          event.preventDefault();
          (event.shiftKey ? yes : no).focus();
        }
      });
      host.appendChild(backdrop);
      if (no.focus) no.focus();
    });
  }

  globalThis.SsggShell = { layout, mount, pagesFor, popup, resultSink, showView, status, wireTabs, PAGES };
})();
