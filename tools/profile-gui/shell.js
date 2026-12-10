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

  // Show one view (keyboardView / headsetView / mouseView) and mark its tab.
  function showView(doc, tabs, id) {
    for (const button of tabs.querySelectorAll('button[data-view]')) {
      const on = button.dataset.view === id;
      button.classList.toggle('active', on);
      button.setAttribute('aria-pressed', String(on));
      const view = doc.getElementById(button.dataset.view);
      if (view) view.hidden = !on;
    }
  }

  // Give every tab button one click handler that switches the view; lighting.js, headset.js and mouse.js all call
  // this, and the first call wins, so a click switches the view once whichever device tab mounted first.
  function wireTabs(doc, tabs) {
    if (tabs.dataset.wired) return;
    tabs.dataset.wired = 'true';
    for (const button of tabs.querySelectorAll('button[data-view]')) {
      button.addEventListener('click', () => showView(doc, tabs, button.dataset.view));
    }
  }

  globalThis.SsggShell = { layout, mount, pagesFor, showView, wireTabs };
})();
