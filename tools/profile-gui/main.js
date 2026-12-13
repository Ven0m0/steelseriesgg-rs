// Page entry point: mount the board, hand the controls to app.js.
const app = globalThis.SsggProfileApp;
const { buildBoard, handleKeyClick, init, state } = app;

const board = buildBoard(handleKeyClick);
document.getElementById('boardMount').appendChild(board);

const controls = {
  board,
  boardBox: document.getElementById('boardBox'),
  nameBar: document.getElementById('nameBar'),
  inspector: document.getElementById('inspector'),
  below: document.getElementById('belowBox'),
  tabs: document.getElementById('tabs'),
  legend: document.getElementById('legend'),
  status: document.getElementById('status'),
  fileInput: document.getElementById('fileInput'),
  saveBtn: document.getElementById('saveBtn'),
  layerBaseBtn: document.getElementById('layerBaseBtn'),
  layerMetaBtn: document.getElementById('layerMetaBtn'),
  onRender: () => {
    syncLayerButtons();
    placePanels();
  },
};

// shell.js sorts the panels of each render into the section tabs, the binding list and the bottom bar.
const placePanels = globalThis.SsggShell.mount(app, {
  tabs: document.getElementById('pageTabs'),
  main: document.querySelector('main'),
  left: document.getElementById('leftCol'),
  inspector: controls.inspector,
  below: controls.below,
  changes: document.getElementById('changesBox'),
});

// The Base/META layer buttons must match the state every panel reads.
function syncLayerButtons() {
  controls.layerBaseBtn.classList.toggle('active', state.layer === 'base');
  controls.layerMetaBtn.classList.toggle('active', state.layer === 'meta');
}

// The sidebar tabs, the brand and the gear work whether or not a device tab mounts.
globalThis.SsggShell.wireTabs(document, document.getElementById('viewTabs'));

// Served by ssgg-gui (the page carries a token): the Devices page is home. A page opened from a file has no device, so it
// opens on the profile file editor under Keyboard.
if (document.querySelector('meta[name="ssgg-live-token"]')) {
  globalThis.SsggShell.showView(document, document.getElementById('viewTabs'), 'devicesView');
}

init(controls);
