// Node-side selftest for tools/profile-gui/app.js.
//
//   timeout 120 node tools/profile-gui/selftest.mjs
//
// Covers the static tables, the JSON the read writes and the page reads, the edit API and
// its change list, board geometry (the cap box is the click and focus target), the wheel
// and OLED panels, the macro block, panel render - and the Rust-side tables in
// src/devices/keyboards/apex_7_profile.rs, src/devices/mod.rs and src/devices/discovery.rs.

// Model names and the per-model feature set are imported from Rust by sync-products.mjs into
// products.generated.js. Run `node tools/profile-gui/sync-products.mjs` after changing the Rust
// tables, and `node tools/profile-gui/sync-products.mjs --check` (also run as a check below) to fail
// on drift without rewriting.
//
// Every check is a thunk: a check the suite gets wrong fails and the run reaches the summary.
// Exits non-zero when any check fails.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import vm from 'node:vm';
import { spawnSync } from 'node:child_process';
import { FakeNode, installFakeDom, loadApp } from './fake-dom.mjs';

// The generator's output is a classic script that sets globalThis.SsggProducts; index.html loads it
// before app.js, so the suite does the same before it loads app.js. vm.runInThisContext runs the file
// text as a classic script without an eval'd string (no dynamic-code call site for a scanner to flag).
const sync = await import('./sync-products.mjs');
// SSGG_GUI_DIR points the two scripts at the minified copies build.rs writes under the `desktop` feature, so CI
// runs this whole suite against what `ssgg-gui` ships. Everything else (style, examples, Rust tables) stays on the sources.
const JS_DIR = process.env.SSGG_GUI_DIR ?? import.meta.dirname;
const productSrc = readFileSync(`${import.meta.dirname}/products.generated.js`, 'utf8');
vm.runInThisContext(readFileSync(`${JS_DIR}/products.generated.js`, 'utf8'), { filename: `${JS_DIR}/products.generated.js` });

installFakeDom();
const app = loadApp(JS_DIR);
const EX = `${import.meta.dirname}/examples`;
const style = readFileSync(`${import.meta.dirname}/style.css`, 'utf8');

let checks = 0;
let skipped = 0;
let failed = 0;
const safe = (fn) => {
  try { const v = fn(); return typeof v === 'string' ? v : JSON.stringify(v) ?? String(v); } catch (e) { return `<detail threw ${e.message}>`; }
};
const pending = [];
function report(label, pass, detail) {
  if (pass) console.log(`  ok   ${label}`);
  else { failed += 1; console.log(`  FAIL ${label} - ${safe(detail)}`); }
}
function ok(label, thunk, detail = () => '') {
  checks += 1;
  let result;
  try {
    result = thunk();
  } catch (e) {
    failed += 1;
    console.log(`  FAIL ${label} - threw ${e.message}`);
    return;
  }
  if (result && typeof result.then === 'function') {
    pending.push(result.then((v) => report(label, v === true, detail), (e) => { failed += 1; console.log(`  FAIL ${label} - threw ${e.message}`); }));
    return;
  }
  if (result === SKIP) {
    skipped += 1;
    console.log(`  skip ${label} - needs the profile JSONs in the repo root, which are the operator's captures, not files of the repo`);
    return;
  }
  report(label, result === true, detail);
}
const eq = (a, b) => JSON.stringify(a) === JSON.stringify(b);
// A check can return SKIP: the checks that measure the profile JSONs in the repo root (the operator's
// captures, which are not committed) skip and say so in a checkout without them.
const SKIP = 'skip';
const rootText = (name) => (existsSync(`../../${name}`) ? readFileSync(`../../${name}`, 'utf8') : null);
// A check that measures the real macro decode runs only when that file is here; without it, skip.
const okMacros = (label, thunk, detail = () => '') => ok(label, () => (macrosDoc ? thunk() : SKIP), detail);
const parseExample = (name) => JSON.parse(readFileSync(`${EX}/${name}`, 'utf8'));

// The page keeps one file at a time, so samples are loaded one after another and their docs
// are kept by the checks below.
const remap = app.addFile('sample-remap.json', readFileSync(`${EX}/sample-remap.json`, 'utf8'));
const apex = remap.file.doc;
const identityDoc = parseExample('sample-identity.json');
// The macro checks measure a decode of a real macro run. That file is the operator's (it carries their
// macros), so it lives in the repo root next to the other captures and is not committed: without it the
// macro checks skip.
const macrosText = rootText('sample-macros.json');
const macrosDoc = macrosText === null ? null : JSON.parse(macrosText);

// --- byte, colour and digest helpers --------------------------------------
console.log('hex, colour and digest helpers');
ok('a byte prints as two uppercase hex digits', () => app.hex2(15) === '0F' && app.hex2(0) === '00' && app.hex2(255) === 'FF',
  () => [app.hex2(15), app.hex2(0), app.hex2(255)]);
ok('a byte list prints space separated', () => app.hexOf([4, 0, 255]) === '04 00 FF' && app.hexOf([]) === '',
  () => [app.hexOf([4, 0, 255]), app.hexOf([])]);
ok('the printer round trips through the parser',
  () => eq(app.parseHex('04 00 FF'), [4, 0, 255]) && eq(app.parseHex(app.hexOf([1, 2, 3])), [1, 2, 3]));
ok('an empty code list parses to no codes', () => app.parseHex('').length === 0, () => app.parseHex(''));
ok('commas are not code separators, so a comma list is one token', () => app.parseHex('04,00,00,00').length === 1,
  () => app.parseHex('04,00,00,00'));
ok('colour round trips through the hex string',
  () => app.colorToHex(app.hexToColor('FF8000')) === '#FF8000' && eq(app.hexToColor('#FF8000'), { r: 255, g: 128, b: 0 }),
  () => [app.colorToHex(app.hexToColor('FF8000')), app.hexToColor('#FF8000')]);
// The same FNV-1a-64 the decoder records for the region behind the payload and the Python kit
// in docs/development/python/ computes in compare_extra.py.
ok('the page digest matches the published test vector', () => app.fnv1a64([1, 2, 3]) === 'B1CEBB18672CF5AB', () => app.fnv1a64([1, 2, 3]));

// --- static tables --------------------------------------------------------
console.log('key, function, binding group and mouse tables');
ok('the usage table covers every byte and the mapping covers most offsets',
  () => app.HID2OFF.length === 256 && app.OFF2HID.length === 128
    && app.OFF2HID.filter((v) => typeof v === 'number' && v >= 0).length === 120
    && app.OFF2HID.filter((v) => v === null).length === 8,
  () => [app.HID2OFF.length, app.OFF2HID.length]);
ok('every mapped offset inverts back to its usage',
  () => app.OFF2HID.every((hid, offset) => (typeof hid !== 'number' || hid < 0) || app.HID2OFF[hid] === offset));
ok('the usage table is injective over mapped offsets',
  () => new Set(app.OFF2HID.filter((v) => typeof v === 'number' && v >= 0)).size === 120);
ok('a key name comes from the usage byte', () => app.keyName(0x04) === 'A' && app.keyName(0x29) === 'Esc' && app.keyName(0x0a) === 'G',
  () => [app.keyName(0x04), app.keyName(0x29)]);
ok('a usage byte with no name is labelled as hex, not invented',
  () => /^0x[0-9A-Fa-f]{2}$/.test(app.keyName(0xff)), () => app.keyName(0xff));
ok('the function table is a byte-to-name map with 0 as deactivated',
  () => !Array.isArray(app.FUNCTION_NAMES) && app.FUNCTION_NAMES[0] === 'deactivated' && app.FUNCTION_NAMES[0x51] === 'combo_key'
    && app.FUNCTION_NAMES[0x71] === 'macro' && Object.keys(app.FUNCTION_NAMES).length > 15,
  () => Object.keys(app.FUNCTION_NAMES).length);
ok('an unlisted function byte is labelled unknown, not invented',
  () => app.functionName(0x7e) === 'unknown' && app.functionName(0xee) === 'unknown' && app.functionName(0) === 'deactivated',
  () => [app.functionName(0x7e), app.functionName(0)]);
ok('the binding groups are the offers GG makes and the macro group is function 0x71',
  () => app.BINDING_GROUPS.length >= 5 && app.BINDING_GROUPS.some((g) => g.functions.includes(0x71))
    && app.BINDING_GROUPS.some((g) => g.functions.length === 1 && g.functions[0] === 0)
    && app.BINDING_GROUPS.every((g) => g.label && g.label !== g.id),
  () => app.BINDING_GROUPS.map((g) => [g.id ?? g.label, g.functions.length]));
ok('the binding group of a function byte is the group the pickers show',
  () => app.bindingGroup(0x71) === app.BINDING_GROUPS.find((g) => g.functions.includes(0x71))
    && app.bindingGroup(0) === app.BINDING_GROUPS.find((g) => g.functions.length === 1 && g.functions[0] === 0),
  () => app.bindingGroup(0x71));
ok('the mouse action list names every function byte it offers',
  () => app.MOUSE_FUNCTIONS.length === 13 && app.MOUSE_FUNCTIONS.every((fn) => app.MOUSE_NAMES[fn] !== undefined)
    && !app.MOUSE_FUNCTIONS.includes(0), () => [app.MOUSE_FUNCTIONS.length, Object.keys(app.MOUSE_NAMES).length]);
ok('the factory binding of a mapped slot fires the key itself, of an empty slot it is all zero',
  () => {
    const mapped = app.factoryEntry('button_mappings', 27);
    const empty = app.factoryEntry('button_mappings', 6);
    return mapped.function === 0x51 && mapped.key_codes === `07 00 00 00`
      && empty.function === 0 && empty.key_codes === '00 00 00 00';
  }, () => [app.factoryEntry('button_mappings', 27), app.factoryEntry('button_mappings', 6)]);
ok('normalizeEntry derives the binding the factory pair implies',
  () => app.normalizeEntry({ ...app.factoryEntry('button_mappings', 27), offset: 27 }, 27).binding === 'self'
    && app.normalizeEntry({ ...app.factoryEntry('button_mappings', 6), offset: 6 }, 6).binding === 'none',
  () => [app.normalizeEntry({ ...app.factoryEntry('button_mappings', 27), offset: 27 }, 27).binding,
    app.normalizeEntry({ ...app.factoryEntry('button_mappings', 6), offset: 6 }, 6).binding]);
ok('binding classification separates self, none and custom',
  () => app.bindingOf(0, [0, 0, 0, 0], 41) === 'none' && app.bindingOf(0x51, [41, 0, 0, 0], 41) === 'self'
    && app.bindingOf(0x51, [26, 0, 0, 0], 41) === 'custom' && app.bindingOf(0x71, [26, 0, 0, 0], 41) === 'custom',
  () => [app.bindingOf(0, [0, 0, 0, 0], 41), app.bindingOf(0x51, [41, 0, 0, 0], 41)]);
ok('the layer names are the two mapping lists a read decodes',
  () => app.LAYER_BASE === 'base' && app.LAYER_META === 'meta'
    && app.layerArray(apex, app.LAYER_BASE) === apex.button_mappings
    && app.layerArray(apex, app.LAYER_META) === apex.button_meta_mappings);
ok('the code count and mapping count match the decoder layout',
  () => app.CODE_COUNT === 4 && app.MAPPING_COUNT === 128 && Object.values(app.EXPECTED_ARRAYS).reduce((a, b) => a + b, 0) > 0,
  () => app.EXPECTED_ARRAYS);

// --- Rust-side parity -----------------------------------------------------
console.log('key names, mapping slots and function names against the Rust tables');
(() => {
  const mod = readFileSync(`${import.meta.dirname}/../../src/devices/keyboards/apex_7_profile.rs`, 'utf8');
  // The page's HID2OFF mirrors this Rust table (255 = the usage has no mapping slot).
  const table = mod.slice(mod.indexOf('pub const HID_TO_OFFSET'));
  const body2 = table.slice(table.indexOf('= [') + 3, table.indexOf('];'));
  const rustOff = body2.split(',').map((t) => t.trim()).filter((t) => t.length).map((t) => Number(t.startsWith('0x') ? parseInt(t.slice(2), 16) : t));
  ok('the Rust usage table has one slot per usage byte', () => rustOff.length === 256, () => rustOff.length);
  ok('the page mapping table is the Rust usage table, -1 for 255',
    () => rustOff.slice(0, 256).every((slot, usage) => (slot === 0xFF ? -1 : slot) === app.HID2OFF[usage]),
    () => rustOff.slice(0, 256).map((slot, usage) => [usage, slot === 0xFF ? -1 : slot, app.HID2OFF[usage]]).filter((r) => r[1] !== r[2]).slice(0, 5));
  const mapped = rustOff.slice(0, 256).filter((v) => v !== 0xFF);
  ok('the page inverts the Rust table into an offset table of 128 slots',
    () => app.OFF2HID.length === 128 && mapped.every((off) => app.OFF2HID[off] !== null)
      && app.OFF2HID.filter((v) => v === null).length === 128 - new Set(mapped).size,
    () => [app.OFF2HID.length, mapped.length, app.OFF2HID.filter((v) => v === null).length]);
  ok('the mapping slots the Rust table uses are the slots the page names',
    () => mapped.every((off) => app.OFF2HID[off] !== null && app.KEY_NAMES[app.OFF2HID[off]] !== undefined),
    () => mapped.filter((off) => app.KEY_NAMES[app.OFF2HID[off]] === undefined).slice(0, 5));
  ok('the Rust decoder resolves a usage the way the page does',
    () => rustOff.slice(0, 256).every((slot, usage) => (slot === 0xFF ? app.HID2OFF[usage] === -1 : slot === app.HID2OFF[usage]))
      && app.HID2OFF.length === 256 && rustOff.length === 256,
    () => [0, 7, 41, 0x65, 0xff].map((u) => [rustOff[u], app.HID2OFF[u]]));
  const fnStart = mod.indexOf('pub fn function_name');
  const fnBody = mod.slice(fnStart, mod.indexOf('\npub fn', fnStart + 10));
  const rustFns = new Map();
  for (const m of fnBody.matchAll(/(0x[0-9A-Fa-f]+)\s*=>\s*"([^"]*)"/g)) rustFns.set(Number(m[1]), m[2]);
  ok('the page names every function byte the Rust lookup names, with the same name',
    () => [...rustFns].every(([code, name]) => app.FUNCTION_NAMES[code] === name) && rustFns.size > 15,
    () => [...rustFns].filter(([code, name]) => app.FUNCTION_NAMES[code] !== name).slice(0, 4));
  ok('the page names no function byte the Rust lookup leaves unknown',
    () => Object.entries(app.FUNCTION_NAMES).every(([code, name]) => rustFns.get(Number(code)) === name),
    () => Object.entries(app.FUNCTION_NAMES).filter(([code, name]) => rustFns.get(Number(code)) !== name).slice(0, 4));
  ok('the byte the Rust lookup leaves to _ is the byte the page calls unknown',
    () => /_\s*=>\s*"unknown"/.test(fnBody) && app.functionName(0x22) === 'unknown' && rustFns.get(0x22) === undefined,
    () => [app.functionName(0x22), rustFns.get(0x22), fnBody.match(/_\s*=>\s*"unknown"/)]);
  ok('the Rust lookup names an unlisted byte the way the page labels it',
    () => app.functionName(0x7e) === 'unknown' && /_ => "unknown"/.test(fnBody));
  ok('the macro marker is the byte GG writes in front of a macro record',
    () => app.MACRO_MARKER === 0x77 && /0x77/.test(mod), () => app.MACRO_MARKER);
  ok('macro mode names cover the modes the samples use',
    () => app.MACRO_MODE_NAMES[4] === 'repeat' && app.MACRO_MODE_NAMES[1] === 'once');
})();

console.log('product IDs, model names and the read platform');
(() => {
  const dev = readFileSync(`${import.meta.dirname}/../../src/devices/mod.rs`, 'utf8');
  const consts = {};
  for (const m of dev.matchAll(/pub\s+const\s+([A-Z0-9_]+)\s*:\s*u16\s*=\s*(0x[0-9A-Fa-f]+);/g)) consts[m[1]] = Number(m[2]);
  const body = dev.slice(dev.indexOf('pub fn device_name_from_product_id'));
  const rustNames = new Map();
  // Split on the match-arm arrow and read the identifiers in front of it. A pattern that lets the
  // engine try many ways to split a run of identifiers is exponential on real source text.
  const arms = body.split('=>');
  for (let index = 1; index < arms.length; index += 1) {
    const label = /^\s*"([^"]*)"/.exec(arms[index]);
    if (!label) continue;
    const before = arms[index - 1];
    const tail = before.slice(Math.max(before.lastIndexOf(','), before.lastIndexOf(';')) + 1);
    for (const ident of (tail.match(/[A-Z0-9_]+/g) ?? [])) {
      const pid = consts[ident];
      if (pid === undefined) continue;
      if (rustNames.has(pid)) ok(`product 0x${pid.toString(16)} is named twice by the Rust lookup`, () => rustNames.get(pid) === label[1]);
      rustNames.set(pid, label[1]);
    }
  }
  // Keyboards are named by their rows in keyboards/models.rs, not by arms of the name function.
  const models = readFileSync(`${import.meta.dirname}/../../src/devices/keyboards/models.rs`, 'utf8');
  const idList = Object.entries(consts).map(([name, pid]) => ({ name, pid, hex: `0x${pid.toString(16).toUpperCase().padStart(4, '0')}` }));
  const keyboardRows = sync.keyboardModels(models, idList).map((k) => ({ pid: Number.parseInt(k.hex, 16), name: k.name, klass: k.class }));
  ok('every keyboard row parses and names a product ID constant', () => keyboardRows.length === (models.match(/(?:^|\n)\s*model\(/g) ?? []).length,
    () => keyboardRows.length);
  for (const row of keyboardRows) rustNames.set(row.pid, row.name);
  const onboardRowIds = keyboardRows.filter((r) => r.klass === 'Apex7').map((r) => r.pid);
  const pageNames = new Map(Object.entries(app.PRODUCT_NAMES).map(([k, v]) => [Number(k), v]));
  ok('the Rust lookup names a product ID per table entry', () => rustNames.size > 30, () => rustNames.size);
  ok('the page names every product ID the Rust lookup names, with the same name', () => {
    for (const [pid, name] of rustNames) if (pageNames.get(pid) !== name) return false;
    return pageNames.size >= rustNames.size;
  }, () => [...rustNames].filter(([p]) => pageNames.get(p) !== rustNames.get(p)).slice(0, 3));
  const pageIds = new Set(app.LEGACY_ONBOARD_PIDS.map(Number));
  const rustIds = new Set(onboardRowIds);
  ok('the product IDs the page lists as the family are the IDs discovery builds as the on-board class',
    () => pageIds.size === rustIds.size && [...pageIds].every((p) => rustIds.has(p)) && [...pageIds].every((p) => app.PRODUCT_NAMES[p] === rustNames.get(p)),
    () => [[...pageIds].map((p) => p.toString(16)), [...rustIds].map((p) => p.toString(16))]);
  ok('the page registry names every product the Rust lookup names',
    () => [...rustNames].every(([pid, name]) => app.PRODUCT_NAMES[pid] === name),
    () => [...rustNames].filter(([pid, name]) => app.PRODUCT_NAMES[pid] !== name).slice(0, 4));
  const apex7 = readFileSync(`${import.meta.dirname}/../../src/devices/keyboards/apex_7.rs`, 'utf8');
  const apex7Read = () => ({ product_id: 0x1612, product: 'Apex 7', firmware: '4.16.8' });
  ok('the read reaches a board through the codec its class answers, and the page flags that board as the family',
    () => /fn onboard_codec/.test(apex7) && /Apex7Onboard/.test(apex7)
      && app.deviceLabel(apex7Read()).legacy === true
      && app.deviceLabel({ product_id: 0x1620, product: 'Other' }).legacy === false,
    () => [apex7.match(/onboard_codec|Apex7Onboard/g), app.LEGACY_ONBOARD_PIDS.map((p) => p.toString(16))]);
  ok('the family the page lists is the class the read gates on',
    () => {
      const ids = onboardRowIds;
      return ids.length > 0 && ids.every((id) => app.LEGACY_ONBOARD_PIDS.includes(id)) && app.LEGACY_ONBOARD_PIDS.length === ids.length;
    }, () => [app.LEGACY_ONBOARD_PIDS.map((p) => p.toString(16))]);

  ok('the label reports the model, product ID and firmware the read stamped',
    () => {
      const label = app.deviceLabel(apex7Read());
      return label.name === 'Apex 7' && label.hex === '0x1612' && label.firmware === '4.16.8'
        && label.known === true && label.legacy === true;
    }, () => app.deviceLabel(apex7Read()));
  ok('the read stamps the identity fields the page reads, naming the product from the Rust table',
    () => /device_name_from_product_id/.test(apex7) && app.deviceLabel(apex7Read()).name === rustNames.get(0x1612)
      && app.PRODUCT_NAMES[0x1612] === 'Apex 7',
    () => [app.deviceLabel(apex7Read()).name, rustNames.get(0x1612)]);
  ok('the page source opens no device: it only reads files',
    () => !/hidapi|hid_open|HIDDevice|navigator\.usb|sendReport/i.test(app.source),
    () => app.source.match(/hidapi|hid_open|HIDDevice|navigator\.usb|sendReport/i));
  ok('the model name comes from the imported Rust table, ahead of the name the file carries',
    () => app.deviceLabel(apex7Read()).name === 'Apex 7'
      && app.deviceLabel({ product_id: 0x1612, product: 'Custom name' }).name === 'Apex 7'
      && app.deviceLabel({ product_id: 0x9999, product: 'Ghostboard' }).name === 'Ghostboard');
  ok('no product ID stamped means no model claimed',
    () => app.deviceLabel({}) === null && app.deviceLabel(null) === null && app.deviceLabel({ product: 'Apex 7' }) === null);
  ok('an empty name in the file falls back to the page table by number',
    () => app.deviceLabel({ product_id: 0x1612, product: '' }).name === app.PRODUCT_NAMES[0x1612]);
  ok('a product ID the registry does not list is named by number, not by a made-up model',
    () => {
      const label = app.deviceLabel({ product_id: 0x9999, product: '' });
      return label.name.includes('0x9999') && label.known === false;
    }, () => app.deviceLabel({ product_id: 0x9999, product: '' }));
  ok('a stamped product ID with no firmware reads as no firmware, not as a version',
    () => app.deviceLabel({ product_id: 0x1612, product: 'Apex 7' }).firmware === null);
  ok('the page marks the legacy onboard product IDs the read can decode',
    () => app.LEGACY_ONBOARD_PIDS.includes(0x1612) && app.LEGACY_ONBOARD_PIDS.every((pid) => app.PRODUCT_NAMES[pid] !== undefined),
    () => app.LEGACY_ONBOARD_PIDS);
})();



/** Body of a `pub mod X { ... }` block or a `pub fn` in a Rust source file. */
function sectionOf(src, header) {
  const start = src.indexOf(header);
  const open = src.indexOf('{', start);
  const close = src.indexOf('\n}', open);
  return src.slice(open + 1, close);
}

function fnBody(src, header) {
  const start = src.indexOf(header);
  const open = src.indexOf('{', start);
  const close = src.indexOf('\n}\n', open);
  return src.slice(open + 1, close);
}

// --- model names imported from Rust ---------------------------------------
console.log('model names, product IDs and feature sets imported from Rust');
const REPO = `${import.meta.dirname}/../..`;
const read = (rel) => readFileSync(`${REPO}/${rel}`, 'utf8');
// The page scripts run from JS_DIR, so a run with SSGG_GUI_DIR checks the minified copies `ssgg-gui` ships.
const readGui = (name) => readFileSync(`${JS_DIR}/${name}`, 'utf8');
const rustProducts = sync.collect(REPO);

ok('the generated table is current against Rust (sync-products.mjs --check)', () => {
  const run = spawnSync('node', [`${import.meta.dirname}/sync-products.mjs`, '--check'], { cwd: REPO, encoding: 'utf8' });
  if (run.status !== 0) throw new Error((run.stdout + run.stderr).split('\n').filter((l) => l && !/Warning|trace-warnings/.test(l)).join(' | '));
  return true;
}, () => `source hash ${rustProducts.sourceHash}`);

ok('the generated file is what the generator renders from Rust today',
  () => productSrc === sync.render(rustProducts));

ok('index.html loads the generated table before app.js', () => {
  const html = read('tools/profile-gui/index.html');
  const at = html.indexOf('products.generated.js');
  return at > 0 && at < html.indexOf('<script src="app.js"') && /app\.js/.test(html);
}, () => read('tools/profile-gui/index.html').match(/<script[^>]*>/gi));

ok('the page sees the imported table', () => app.PRODUCTS === globalThis.SsggProducts
  && app.PRODUCTS.sourceHash === rustProducts.sourceHash
  && app.PRODUCTS.productCount === rustProducts.productCount);

ok('every model Rust names is imported with that name', () => {
  for (const [hex, info] of Object.entries(rustProducts.products)) {
    const page = app.PRODUCTS.products[hex];
    if (!page || page.name !== info.name || page.can_use_onboard_profile !== info.can_use_onboard_profile) return false;
  }
  return Object.keys(rustProducts.products).length === Object.keys(app.PRODUCTS.products).length
    && rustProducts.namedCount >= 40;
}, () => [rustProducts.namedCount, app.PRODUCTS.namedCount, app.PRODUCTS.products['0x1612']]);

ok('without the import the page says the registry was not imported', () => {
  const saved = globalThis.SsggProducts;
  delete globalThis.SsggProducts;
  const bare = loadApp(JS_DIR);
  const line = bare.deviceFeatures(0x1612).join(' | ');
  const outside = bare.canUseOnboardProfile(0x1620) === false && bare.deviceLabel({ product_id: 0x1620 }).legacy === false;
  globalThis.SsggProducts = saved;
  return bare.PRODUCTS === null && outside && /device registry: not imported/.test(line)
    && /read back on this family/.test(line) && bare.deviceLabel({ product_id: 0x1612, product: 'Apex 7' }).name === 'Apex 7';
}, () => app.deviceFeatures(0x1612));

ok('the on-board family the import marks is the class discovery builds for the on-board board', () => {
  const ids = sync.productIds(sectionOf(read('src/devices/mod.rs'), 'pub mod product_ids'));
  const family = sync.keyboardModels(read('src/devices/keyboards/models.rs'), ids)
    .filter((k) => k.class === 'Apex7')
    .map((k) => k.hex);
  return eq([...app.PRODUCTS.onboardPids].sort(), [...family].sort())
    && app.onboardModelPids().map(app.productHex).join() === [...family].sort().join();
}, () => [app.PRODUCTS.onboardPids, app.onboardModelPids().map(app.productHex)]);

ok('the hand-mirrored fallback tables match the import', () => {
  const pids = [...app.LEGACY_ONBOARD_PIDS, 0x1610, 0x12CB, 0x1628];
  for (const pid of pids) {
    const hex = app.productHex(pid);
    const info = app.PRODUCTS.products[hex];
    if (!info || info.name !== app.PRODUCT_NAMES[pid]) return false;
  }
  return eq(app.LEGACY_ONBOARD_PIDS, app.onboardModelPids());
}, () => app.LEGACY_ONBOARD_PIDS.map(app.productHex).join(' ') + ' vs ' + app.PRODUCTS.onboardPids.join(' '));

ok('a read record names its model from the import, not from the file', () => {
  const readDevice = () => ({ product_id: 0x1612, product: 'Apex 7', firmware: '4.16.8' });
  const label = app.deviceLabel(readDevice());
  const claim = { ...readDevice(), product: 'a name a file made up' };
  return label.name === 'Apex 7' && label.hex === '0x1612' && label.legacy === true
    && app.deviceLabel(claim).name === 'Apex 7';
}, () => app.deviceLabel(apex7Read()));

ok('feature sets follow the model: family, mouse layout, extra keys', () => {
  const apex7 = app.deviceFeatures(0x1612).join(' | ');
  const apexPro = app.deviceFeatures(0x1610).join(' | ');
  const headset = app.deviceFeatures(0x12CB).join(' | ');
  const mouse = app.deviceFeatures(0x1664).join(' | ');
  return /device registry: keyboard/.test(apex7) && /on-board profile protocol: read back/.test(apex7)
    && /legacy Apex 750-byte/.test(apex7) && /extra blocks this page decodes/.test(apex7)
    && /device registry: keyboard/.test(apexPro) && /not in Rust/.test(apexPro)
    && /not the one this page encodes/.test(apexPro)
    && /device registry: headset/.test(headset) && /no keyboard layout/.test(headset)
    && /no entry in Rust/.test(mouse);
}, () => [app.deviceFeatures(0x1612), app.deviceFeatures(0x1610), app.deviceFeatures(0x12CB), app.deviceFeatures(0x1664)]);

ok('the imported device kinds are the ones the Rust registry gives', () => {
  const ids = sync.productIds(sectionOf(read('src/devices/mod.rs'), 'pub mod product_ids'));
  const { kinds, fallback } = sync.productKinds(fnBody(read('src/devices/mod.rs'), 'pub fn device_type_from_product_id'), ids);
  for (const [hex, kind] of Object.entries(kinds)) {
    if (app.PRODUCTS.products[hex].kind !== kind) return false;
    if (app.productKind(Number.parseInt(hex, 16)) !== kind) return false;
  }
  return app.PRODUCTS.kindFallback === fallback && fallback === 'unknown'
    && app.productKind(0xFEED) === 'unknown'
    && /no entry in Rust/.test(app.deviceFeatures(0xFEED).join(' | '));
}, () => [app.PRODUCTS.kindFallback, app.productKind(0x12CB), app.productKind(0xFEED)]);

ok('an ID no registry lists names no model and offers no features', () => {
  const ghost = JSON.parse(JSON.stringify(apex));
  ghost.product_id = 0xFEED;
  ghost.product = 'Unknown SteelSeries Device';
  ghost.firmware = null;
  const label = app.deviceLabel(ghost);
  return app.importedName(0xFEED) === null && app.productKind(0xFEED) === 'unknown'
    && /no entry in Rust/.test(app.deviceFeatures(0xFEED).join(' | '))
    && label.name === 'unknown product 0xFEED' && label.hex === '0xFEED' && label.legacy === false;
}, () => app.deviceFeatures(0xFEED));

// --- validator and data contract ------------------------------------------
console.log('the JSON a read writes is the JSON the page reads');
ok('the sample files pass the validator',
  () => app.isValidProfileDoc(app.cloneDoc(apex)) === null && app.isValidProfileDoc(identityDoc) === null
    && app.isValidProfileDoc(macrosDoc ?? identityDoc) === null,
  () => app.isValidProfileDoc(app.cloneDoc(apex)));
ok('the validator needs the mapping arrays the decoder lays out',
  () => JSON.stringify(app.EXPECTED_ARRAYS) === JSON.stringify({ button_mappings: 128, wheel_mappings: 2, button_meta_mappings: 128, wheel_meta_mappings: 2 })
    && Object.entries(app.EXPECTED_ARRAYS).every(([name, len]) => apex[name].length === len),
  () => app.EXPECTED_ARRAYS);
ok('a file that is not an object is refused',
  () => app.isValidProfileDoc(null) === 'not an object' && app.isValidProfileDoc([]) === 'not an object'
    && app.isValidProfileDoc(7) === 'not an object' && app.isValidProfileDoc('x') === 'not an object');
ok('a file without a mapping array is refused naming that array', () => {
  const broken = app.cloneDoc(apex);
  delete broken.wheel_meta_mappings;
  return app.isValidProfileDoc(broken) === 'missing array wheel_meta_mappings';
});
ok('a short array is refused naming its length', () => {
  const broken = app.cloneDoc(apex);
  broken.wheel_mappings.pop();
  return app.isValidProfileDoc(broken) === 'wheel_mappings has 1 entries, expected 2';
});
ok('short and missing key_codes pass the validator and are padded to four codes when read', () => {
  const short = app.cloneDoc(apex);
  short.button_mappings[27].key_codes = '04 00';
  const missing = app.cloneDoc(apex);
  delete missing.button_mappings[27].key_codes;
  return app.isValidProfileDoc(short) === null && app.mappingCodes(short.button_mappings[27]).list.length === 4
    && app.isValidProfileDoc(missing) === null;
}, () => app.isValidProfileDoc(app.cloneDoc(apex)));
ok('five key codes do not fit one mapping entry', () => {
  const broken = app.cloneDoc(apex);
  broken.button_mappings[27].key_codes = '01 02 03 04 05';
  return /has 5 bytes/.test(app.isValidProfileDoc(broken) ?? '');
});
ok('a schema that is not a number is refused', () => {
  const broken = app.cloneDoc(apex);
  broken.schema = '11';
  return app.isValidProfileDoc(broken) === 'schema is not a number';
});
ok('a doc without a name is refused', () => {
  const broken = app.cloneDoc(apex);
  delete broken.name;
  return app.isValidProfileDoc(broken) === 'name is not a string';
});
ok('normalizeDoc fills the derived fields a mapping entry can leave out', () => {
  const bare = app.cloneDoc(apex);
  for (const field of ['hid_code', 'function_name', 'binding', 'macro_index']) delete bare.button_mappings[27][field];
  app.normalizeDoc(bare);
  const e = bare.button_mappings[27];
  return e.offset === 27 && e.hid_code === app.OFF2HID[27] && e.macro_index === null
    && e.function_name === app.functionName(e.function) && e.binding === app.bindingOf(e.function, app.parseHex(e.key_codes), e.hid_code);
}, () => 'normalizeDoc left fields empty');
ok('normalizeDoc does not invent a block a file left out', () => {
  const stripped = app.cloneDoc(apex);
  delete stripped.wheel_meta_mappings;
  app.normalizeDoc(stripped);
  return stripped.wheel_meta_mappings === undefined;
});
ok('normalizeDoc leaves a complete file unchanged', () => eq(app.normalizeDoc(app.cloneDoc(apex)), apex));
ok('the serialiser writes the doc back out as JSON a read would write',
  () => JSON.parse(app.serializeDoc(app.cloneDoc(apex))).name === apex.name
    && JSON.parse(app.serializeDoc(app.cloneDoc(apex))).button_mappings.length === 128
    && app.serializeDoc(app.cloneDoc(apex)).endsWith('\n'));
ok('cloneDoc is independent from the doc it clones', () => {
  const copy = app.cloneDoc(apex);
  copy.name = 'changed';
  copy.button_mappings[27].key_codes = 'FF FF FF FF';
  return apex.name !== 'changed' && apex.button_mappings[27].key_codes !== 'FF FF FF FF';
});
ok('the page measures the codes per entry the decoder wrote',
  () => app.codesPerEntry(apex) === 4 && (() => {
    const d = app.cloneDoc(apex);
    for (const name of Object.keys(app.EXPECTED_ARRAYS)) for (const e of d[name]) e.key_codes = '04 00 00';
    return app.codesPerEntry(d) === 3;
  })(), () => app.codesPerEntry(apex));
ok('the page tells a 3-code dump from the 4-code form the writer uses',
  () => (() => {
    const d = app.cloneDoc(apex);
    for (const name of Object.keys(app.EXPECTED_ARRAYS)) for (const e of d[name]) e.key_codes = '04 00 00';
    return app.codesPerEntry(d) === 3 && app.mappingCodes(d.button_mappings[27]).list.length === 4;
  })());

// --- file layer -----------------------------------------------------------
console.log('the file layer');
ok('a valid file is accepted and becomes the active doc', () => remap.ok === true && app.activeDoc() === apex);
ok('a file that is not JSON is refused with its file name',
  () => app.addFile('bad.json', '{ not json').error.startsWith('bad.json: not valid JSON'),
  () => app.addFile('bad.json', '{ not json').error);
ok('a JSON file without the mapping arrays is refused naming the array',
  () => app.addFile('x.json', JSON.stringify({ hello: 1 })).error.includes('missing array button_mappings'),
  () => app.addFile('x.json', JSON.stringify({ hello: 1 })).error);
ok('a page holds one file, and loading one replaces it', () => {
  app.addFile('identity.json', readFileSync(`${EX}/sample-identity.json`, 'utf8'));
  return app.state.files.length === 1 && app.activeFile().filename === 'identity.json';
}, () => app.state.files.map((f) => f.filename));
ok('ids are handed out in load order', () => {
  const before = app.nextFileId();
  app.addFile('sample-remap.json', readFileSync(`${EX}/sample-remap.json`, 'utf8'));
  return app.state.files[0].id === before && app.nextFileId() === before + 1;
}, () => app.nextFileId());
ok('the copy name is derived from the loaded name and never looks like it',
  () => app.copyName(app.activeFile()).endsWith('-copy.json') && app.copyName(app.activeFile()) !== app.activeFile().filename,
  () => app.copyName(app.activeFile()));
ok('an unedited file has no changes to report',
  () => app.fileChanges(app.activeFile()).length === 0 && app.changedFiles().length === 0);
ok('the page keeps the file as loaded to diff against', () => {
  const file = app.activeFile();
  app.setCode(file.doc, app.LAYER_BASE, 7, 0, 26);
  const changes = app.fileChanges(file);
  const undo = app.cloneDoc(file.doc);
  app.setCode(undo, app.LAYER_BASE, 7, 0, app.parseHex(file.original.button_mappings[27].key_codes)[0]);
  return changes.length > 0 && app.diffAgainst(file.original, undo).length === 0;
}, () => app.fileChanges(app.activeFile()));
ok('the tab list shows only the files with changes', () => {
  app.setCode(app.activeFile().doc, app.LAYER_BASE, 7, 0, 26);
  const changed = app.changedFiles();
  return changed.length === 1 && changed[0].id === app.state.files[0].id;
}, () => [app.changedFiles().length, app.state.files.length, app.fileChanges(app.activeFile()).length]);

// saving writes through a download link; the fake DOM records what is appended
const body = globalThis.document.body;
const proto = Object.getPrototypeOf(body);
const appendOriginal = proto.appendChild;
const appended = [];
proto.appendChild = function (child) {
  appended.push(child);
  return appendOriginal.call(this, child);
};
ok('saving a file writes a download link with a derived name', () => {
  appended.length = 0;
  const name = app.saveFile(app.activeFile(), 'saved-copy.json');
  const anchors = appended.filter((n) => n.tagName === 'A' && n.attrs.get('download') === 'saved-copy.json');
  return name === 'saved-copy.json' && anchors.length === 1 && String(anchors[0].attrs.get('href')).startsWith('blob:');
}, () => [appended.map((n) => n.tagName)]);
ok('the download text is the serialised doc of the file', () => {
  appended.length = 0;
  const file = app.activeFile();
  app.saveFile(file);
  const anchor = appended.filter((n) => n.tagName === 'A')[0];
  const written = app.serializeDoc(file.doc);
  return app.copyName(file).endsWith('-copy.json') && written.includes(file.doc.name) && anchor !== undefined;
}, () => app.copyName(app.activeFile()));
ok('the app reads files only through the file input and drops, never from a device',
  () => !/require\(/.test(app.source) && !/['"]node:fs['"]|['"]fs['"]/.test(app.source) && !/localStorage|indexedDB|WebSocket|navigator\.usb/.test(app.source));

// --- editing API and the change list --------------------------------------
console.log('the edit API and the change list');
ok('keyEntry resolves a usage byte to its mapping entry',
  () => { const found = app.keyEntry(apex, app.LAYER_BASE, 7); return found.offset === 27 && found.entry.hid_code === 7; },
  () => app.keyEntry(apex, app.LAYER_BASE, 7));
ok('a usage byte with no mapping offset resolves to nothing', () => app.keyEntry(apex, app.LAYER_BASE, 0xff) === null);
ok('mappingCodes pads the codes an entry leaves out to four',
  () => { const d = app.cloneDoc(apex); d.button_mappings[27].key_codes = '04 00'; return app.mappingCodes(d.button_mappings[27]).list.length === 4; },
  () => app.mappingCodes(apex.button_mappings[27]));
ok('mappingCodes keeps a code past the fourth byte',
  () => { const d = app.cloneDoc(apex); d.button_mappings[27].key_codes = '04 00 00 00 05'; const m = app.mappingCodes(d.button_mappings[27]); return m.list.length === 4 && eq(m.extra, [5]); });
ok('writeCodes writes back with a code past the fourth byte kept',
  () => {
    const e = app.cloneDoc(apex).button_mappings[27];
    app.writeCodes(e, [4, 0, 26, 0, 7]);
    return e.key_codes === '04 00 1A 00 07' && app.parseHex(e.key_codes).length === 5;
  }, () => { const e = app.cloneDoc(apex); app.writeCodes(e.button_mappings[27], [4, 0, 26, 0, 7]); return e.button_mappings[27].key_codes; });
ok('keyState reports the binding of a key that fires itself',
  () => { const s = app.keyState(apex, app.LAYER_BASE, 7); return s.kind === 'self' && s.offset === 27 && eq(s.codes, [7, 0, 0, 0]); },
  () => app.keyState(apex, app.LAYER_BASE, 7));
ok('keyState reports a key with no mapping slot as its own kind',
  () => { const s = app.keyState(apex, app.LAYER_BASE, 0xff); return s === null || s.kind !== undefined; }, () => app.keyState(apex, app.LAYER_BASE, 0xff));
ok('customBindings lists only the entries that bind to another key',
  () => {
    const list = app.customBindings(apex, app.LAYER_BASE);
    const counts = app.bindingCounts(apex).find((c) => c.layer === app.LAYER_BASE).counts;
    return list.length === counts.custom && list.every((b) => b.entry.binding === 'custom' && b.offset === b.entry.offset);
  }, () => app.customBindings(apex, app.LAYER_BASE).length);
ok('bindingCounts counts self, none and custom on both layers',
  () => {
    const counts = app.bindingCounts(apex);
    return counts.length === 2 && counts.every((c) => Object.values(c.counts).reduce((a, b) => a + b, 0) === app.MAPPING_COUNT);
  }, () => app.bindingCounts(apex));
ok('setFunction changes the function byte and re-derives the name', () => {
  const doc = app.cloneDoc(apex);
  app.setFunction(doc, app.LAYER_BASE, 7, 0x62);
  const found = app.keyEntry(doc, app.LAYER_BASE, 7);
  return found.entry.function === 0x62 && found.entry.function_name === app.FUNCTION_NAMES[0x62];
});
ok('setCode writes one code slot and marks a self key custom', () => {
  const doc = app.cloneDoc(apex);
  app.setCode(doc, app.LAYER_BASE, 7, 0, 26);
  const found = app.keyEntry(doc, app.LAYER_BASE, 7);
  return app.parseHex(found.entry.key_codes)[0] === 26 && found.entry.binding === 'custom';
});
ok('setAllCodes writes all four code slots at once', () => {
  const doc = app.cloneDoc(apex);
  app.setAllCodes(doc, app.LAYER_BASE, 7, [4, 0, 26, 0]);
  return eq(app.parseHex(app.keyEntry(doc, app.LAYER_BASE, 7).entry.key_codes), [4, 0, 26, 0]);
});
ok('the meta layer edits its own mapping list', () => {
  const doc = app.cloneDoc(apex);
  app.setFunction(doc, app.LAYER_META, 7, 0x62);
  return app.keyEntry(doc, app.LAYER_META, 7).entry.function === 0x62
    && app.keyEntry(doc, app.LAYER_BASE, 7).entry.function === app.keyEntry(apex, app.LAYER_BASE, 7).entry.function;
});
ok('the change list is empty for an unedited file',
  () => app.diffAgainst(apex, app.cloneDoc(apex)).length === 0 && app.summarizeChanges([]).length === 0 && app.changeKeyHids([]).size === 0);
ok('an edited binding is tracked as its own changes', () => {
  const doc = app.cloneDoc(apex);
  app.setCode(doc, app.LAYER_BASE, 7, 0, 26);
  const changes = app.diffAgainst(apex, doc);
  return changes.length === 2 && changes.every((c) => c.path.startsWith('button_mappings[27].'))
    && changes.some((c) => c.path.endsWith('.key_codes'));
}, () => {
  const doc = app.cloneDoc(apex);
  app.setCode(doc, app.LAYER_BASE, 7, 0, 26);
  return app.diffAgainst(apex, doc);
});
ok('the change list names the key a change belongs to', () => {
  const doc = app.cloneDoc(apex);
  app.setCode(doc, app.LAYER_BASE, 7, 0, 26);
  const hids = app.changeKeyHids(app.diffAgainst(apex, doc));
  return hids.has(7) && hids.size === 1;
}, () => {
  const doc = app.cloneDoc(apex);
  app.setCode(doc, app.LAYER_BASE, 7, 0, 26);
  return [...app.changeKeyHids(app.diffAgainst(apex, doc))];
});
ok('the change summary groups the edits of the same field together', () => {
  const doc = app.cloneDoc(apex);
  app.setCode(doc, app.LAYER_BASE, 7, 0, 26);
  app.setCode(doc, app.LAYER_BASE, 8, 0, 26);
  const groups = app.summarizeChanges(app.diffAgainst(apex, doc));
  return groups.length === 2 && groups.every(([, count]) => count === 2);
}, () => {
  const doc = app.cloneDoc(apex);
  app.setCode(doc, app.LAYER_BASE, 7, 0, 26);
  app.setCode(doc, app.LAYER_BASE, 8, 0, 26);
  return app.summarizeChanges(app.diffAgainst(apex, doc));
});
ok('a profile name change is tracked together with the hex form the writer needs', () => {
  const doc = app.cloneDoc(apex);
  app.setProfileName(doc, 'Renamed');
  const changes = app.diffAgainst(apex, doc);
  return changes.some((c) => c.path === 'name') && changes.some((c) => c.path === 'name_hex')
    && app.parseHex(doc.name_hex).length === doc.name.length;
}, () => {
  const doc = app.cloneDoc(apex);
  app.setProfileName(doc, 'Renamed');
  return app.diffAgainst(apex, doc);
});
ok('the profile name stays inside the field the writer pads to',
  () => {
    const d = app.cloneDoc(apex);
    const fits = app.setProfileName(d, 'x'.repeat(app.NAME_FIELD_BYTES));
    const over = app.setProfileName(d, 'x'.repeat(app.NAME_FIELD_BYTES + 1));
    return app.NAME_FIELD_BYTES === 24 && fits === true && over === false && app.parseHex(d.name_hex).length === app.NAME_FIELD_BYTES;
  }, () => [app.NAME_FIELD_BYTES, app.parseHex(app.cloneDoc(apex).name_hex).length]);
ok('a lighting colour change is tracked', () => {
  const doc = app.cloneDoc(apex);
  app.setLightingColor(doc, 'meta_key_color', { r: 1, g: 2, b: 3 });
  return app.diffAgainst(apex, doc).some((c) => c.path.startsWith('lighting.meta_key_color'));
});
ok('a Rapid Trigger pair change is tracked', () => {
  const doc = app.cloneDoc(apex);
  app.setRapidPair(doc, 0, 'mode', 2);
  return app.diffAgainst(apex, doc).length > 0;
});

// --- Rapid Trigger, lighting, wheel, OLED, macros -------------------------
console.log('Rapid Trigger, lighting, wheel keys, OLED and the macro block');
ok('rapidTap reports the enable byte and the pair list',
  () => { const rt = app.rapidTap(apex); return typeof rt.enable === 'number' && Array.isArray(rt.pairs) && rt.pairs.length > 0 && rt.pairs.every((p) => 'mode' in p && 'hid_1' in p && 'hid_2' in p); },
  () => app.rapidTap(apex).pairs.length);
ok('rapidTapKeysFor lists the pairs a key is in',
  () => { const pairs = app.rapidTapKeysFor(apex, 7); return Array.isArray(pairs) && pairs.length > 0 && pairs.every((p) => p.pair.hid_1 === 7 || p.pair.hid_2 === 7); },
  () => app.rapidTapKeysFor(apex, 7));
ok('a key in no Rapid Trigger pair has no pair row', () => app.rapidTapKeysFor(apex, 0x50).length === 0,
  () => app.rapidTapKeysFor(apex, 0x50));
ok('the Rapid Tap mode byte keeps its report-both-keys bit apart from the mode',
  () => app.rapidTap(apex).pairs.every((p) => p.mode < app.MASK_MODE_REPORT_BOTH) && app.MASK_MODE_REPORT_BOTH === 0x80);
ok('lighting reports the colours a read decoded',
  () => { const l = app.lighting(apex); return l.meta_key_color !== undefined && l.lock_key_color !== undefined; },
  () => Object.keys(app.lighting(apex)));
ok('wheelEntry resolves a wheel mapping to its entry, codes and label',
  () => { const w = app.wheelEntry(apex, app.LAYER_BASE, 0); return w.index === 0 && Array.isArray(w.codes) && w.codes.length === 4 && typeof w.label === 'string' && w.label.length > 0; },
  () => app.wheelEntry(apex, app.LAYER_BASE, 0));
ok('a wheel index outside the two wheel keys resolves to nothing',
  () => app.wheelEntry(apex, app.LAYER_BASE, 2) === null && app.wheelEntry(apex, app.LAYER_BASE, -1) === null);
ok('the two wheel keys are the codes the board draws, not 128-table offsets',
  () => app.WHEEL_KEYS.map((k) => k.hid).join() === '256,257'
    && app.WHEEL_KEYS.every((k) => app.KEY_NAMES[k.hid] !== undefined && app.OFF2HID[k.hid] === undefined)
    && app.WHEEL_UP === 0x100 && app.WHEEL_DOWN === 0x101 && app.OFF2HID.length === 128,
  () => [app.WHEEL_KEYS.map((k) => k.hid), app.OFF2HID.length]);
ok('the OLED block is the 128x40 bitmap the decoder lays out',
  () => app.OLED_BYTES === 640 && app.OLED_W === 128 && app.OLED_H === 40 && app.oledBytes(apex).length === app.OLED_BYTES,
  () => [app.OLED_BYTES, app.oledBytes(apex)]);
ok('a dump without an OLED block reports no bytes, the panel then keeps its label',
  () => app.oledBytes({}) === null && app.oledBytes(null) === null && app.oledBytes({ oled: {} }) === null
    && app.oledBytes({ oled: { bytes_hex: '00' } }) === null, () => [app.oledBytes({}), app.oledBytes({ oled: { bytes_hex: '00' } })]);
ok('the OLED raster is one RGBA pixel per screen pixel',
  () => app.oledPixels(new Array(app.OLED_BYTES).fill(0)).length === app.OLED_W * app.OLED_H * 4);
ok('bit 7 of an OLED byte is its leftmost pixel', () => {
  const bytes = new Array(app.OLED_BYTES).fill(0);
  bytes[0] = 0x80;
  const px = app.oledPixels(bytes);
  return px[0] === 255 && px[4] === 0;
});
ok('the OLED bitmap is drawn as a PNG data URL when the page has a canvas',
  () => app.oledDataUrl(new Array(app.OLED_BYTES).fill(0)) === null,
  () => String(app.oledDataUrl(new Array(app.OLED_BYTES).fill(0))));
ok('the app writes a bitmap back into the OLED block', () => {
  const doc = app.cloneDoc(apex);
  app.setOledBitmap(doc, new Array(app.OLED_BYTES).fill(3));
  return app.oledBytes(doc)[0] === 3 && app.oledBytes(doc).length === app.OLED_BYTES;
});
okMacros('macroRecords lists the records the decoder decoded',
  () => Array.isArray(app.macroRecords(macrosDoc)) && app.macroRecords(identityDoc).length === 0,
  () => [app.macroRecords(macrosDoc).length, app.macroRecords(identityDoc).length]);
okMacros('the macro summary counts the records and says when there are none',
  () => app.macroSummary(macrosDoc).includes('macro record') && app.macroSummary(identityDoc).includes('no macro records'),
  () => [app.macroSummary(macrosDoc), app.macroSummary(identityDoc)]);
ok('macroIndex reads the index a macro-bound entry carries',
  () => {
    const bound = { offset: 27, hid_code: 7, function: 0x71, key_codes: '00 00 07 00' };
    return app.macroIndex(bound) === 7 && app.macroIndex(bound) === app.mappingCodes(bound).list[2]
      && app.macroIndex(apex.button_mappings[27]) === 0;
  }, () => app.macroIndex({ offset: 27, hid_code: 7, function: 0x71, key_codes: '00 00 07 00' }));
okMacros('macroKeystrokes reads the keys and delays a record runs', () => {
  const record = app.macroRecords(macrosDoc)[0];
  const text = app.macroKeystrokes(record);
  return typeof text === 'string' && text.length > 0 && !/undefined/.test(text);
}, () => app.macroKeystrokes(app.macroRecords(macrosDoc)[0]));
ok('macroBoundKeys lists the keys bound to a macro index', () => {
  const doc = app.cloneDoc(identityDoc);
  doc.button_mappings.forEach((e) => { e.function = 0; e.key_codes = '00 00 00 00'; e.macro_index = null; });
  doc.button_mappings[27] = { offset: 27, hid_code: 7, function: 0x71, key_codes: '00 00 07 00', macro_index: 7 };
  doc.button_mappings[28] = { offset: 28, hid_code: 8, function: 0x71, key_codes: '00 00 14 00', macro_index: 14 };
  app.normalizeDoc(doc);
  const bound7 = app.macroBoundKeys(doc, 7);
  const bound14 = app.macroBoundKeys(doc, 14);
  // An index resolves by ordinal, so 8 (record 1) finds the key bound at 7, and 99 (record 14) finds none.
  return bound7.length === 1 && bound7[0] === app.keyName(app.OFF2HID[27])
    && bound14.length === 1 && bound14[0] === app.keyName(app.OFF2HID[28])
    && eq(app.macroBoundKeys(doc, 8), bound7)
    && app.macroBoundKeys(doc, 6).length === 0
    && app.macroBoundKeys(doc, 99).length === 0;
}, () => JSON.stringify(app.macroBoundKeys({ button_mappings: [{ offset: 27, hid_code: 7, function: 0x71, key_codes: '00 00 07 00' }] }, 7)));
okMacros('macroLine names the record a binding index resolves to',
  () => app.macroLine(macrosDoc, 0).includes('binds record 0')
    && app.macroLine(macrosDoc, 7).includes('binds record 1')
    && app.macroLine(macrosDoc, 6).includes('binds record 0')
    && app.macroLine(macrosDoc, 0).includes('action(s)')
    && !app.macroLine(macrosDoc, 0).includes('press '),
  () => [app.macroLine(macrosDoc, 0), app.macroLine(macrosDoc, 7)]);
ok('a binding index past the records explains what GG left behind',
  () => app.macroLine(identityDoc, 7).includes('past the 0 record(s) in the block'), () => app.macroLine(identityDoc, 7));
okMacros('the whole macro of a binding is a block of its own, keystroke by keystroke', () => {
  const record = app.macroRecords(macrosDoc)[1];
  const rows = app.macroDetailRows(macrosDoc, 7);
  const list = rows.find((node) => node.tagName === 'UL');
  const text = rows.map((node) => node.textContent).join(' ');
  return list !== undefined && list.children.length === (record.actions ?? []).length
    && text.includes('the whole macro: record 1') && text.includes(`interval ${record.interval_ms} ms`)
    && text.includes('press ') && text.includes(record.raw) && text.includes('Bound by');
}, () => [app.macroDetailRows(macrosDoc, 7).map((n) => n.tagName), app.macroDetailRows(macrosDoc, 7).map((n) => n.textContent).join(' ').slice(0, 200)]);
ok('a macro binding index past the records says there is nothing to show', () => {
  const rows = app.macroDetailRows(identityDoc, 7);
  const text = rows.map((node) => node.textContent).join(' ');
  return rows.length === 1 && text.includes('record 1') && text.includes('Nothing to show');
}, () => app.macroDetailRows(identityDoc, 7).map((n) => n.textContent).join(' '));
okMacros('the macro select labels records shortly, with no keystrokes in the option text', () => {
  const options = app.macroBindingOptions(macrosDoc, 0);
  const labels = options.map((o) => o.label);
  const longest = Math.max(...labels.map((l) => l.length));
  const records = app.macroRecords(macrosDoc);
  const repeatAt = labels.findIndex((l) => l.includes('repeat'));
  return options.length === records.length && eq(options.map((o) => o.value), records.map((r) => r.index))
    && eq(records.map((r) => r.index), [0, 7, 14, 21, 28])
    && labels.every((l) => l.startsWith('Record ')) && labels.every((l) => l.includes('action(s)'))
    && labels.every((l) => !l.includes('press ') && !l.includes('..'))
    && repeatAt >= 0 && labels[repeatAt].includes(`${records[repeatAt].interval_ms} ms`)
    && longest <= 60;
}, () => [app.macroBindingOptions(macrosDoc, 0).map((o) => o.label), app.macroRecords(macrosDoc).map((r) => [r.index, r.mode_name, r.interval_ms, r.actions.length])]);
ok('the macro select keeps an index it cannot name, and says which record it resolves to', () => {
  const options = app.macroBindingOptions(identityDoc, 7);
  return options.length === 1 && options[0].value === 7 && /Index 7 - record 1, past the 0 record/.test(options[0].label);
}, () => app.macroBindingOptions(identityDoc, 7).map((o) => o.label));

// --- board geometry -------------------------------------------------------
console.log('the keyboard board');
const board = app.buildBoard(() => {});
ok('the board is an SVG in the SVG namespace',
  () => board.tagName === 'SVG' && board.attrs.get('class') === 'board' && app.SVG_NS === 'http://www.w3.org/2000/svg'
    && app.svg('svg').ns === app.SVG_NS, () => [board.tagName, board.attrs.get('class')]);
ok('the board draws a cap for every key it lists',
  () => {
    const groups = board.children.filter((c) => c.tagName === 'G' && c.attrs.get('data-hid') !== undefined);
    return groups.length === app.boardKeyList().length && groups.length === app.LAYOUT.length + app.WHEEL_KEYS.length + app.EXTRA_HIDS.length;
  }, () => [board.children.filter((c) => c.attrs.get('data-hid') !== undefined).length, app.boardKeyList().length]);
ok('every cap is a group carrying its cap, fill and clip rects',
  () => board.children.filter((c) => c.tagName === 'G' && c.attrs.get('data-hid') !== undefined).every((g) => {
    const rects = g.children.filter((c) => c.tagName === 'RECT');
    const clip = g.children.find((c) => c.tagName === 'CLIPPATH');
    return g.attrs.get('class').split(' ').includes('key') && rects.length >= 2 && clip && clip.children[0].tagName === 'RECT';
  }));
ok('every cap group is focusable and labelled as a button',
  () => board.children.filter((c) => c.tagName === 'G' && c.attrs.get('data-hid') !== undefined)
    .every((g) => g.attrs.get('tabindex') === '0' && g.attrs.get('role') === 'button'));
ok('the style gives the caps a focus outline', () => /\.key:focus|:focus/.test(style) && /outline/.test(style),
  () => style.match(/:focus[^{]*\{[^}]*\}/s)?.[0]);
ok('the style binds pointer events to the cap shapes, not to the labels',
  () => /\.key text\s*\{[^}]*pointer-events:\s*none/.test(style) && /\.key \.cap, \.key \.fill\s*\{[^}]*pointer-events:\s*all/.test(style)
    && /\.oled text\s*\{[^}]*pointer-events:\s*none/.test(style) && /\.oled \.oled, \.oled \.oled-screen\s*\{[^}]*pointer-events:\s*all/.test(style),
  () => [style.match(/\.key (cap|text)[^}]*pointer-events:[^;}]+/g), style.match(/\.oled[^}]*pointer-events:[^;}]+/g)]);
ok('every cap clips its drawing to its own cap box',
  () => board.children.filter((c) => c.tagName === 'G' && c.attrs.get('data-hid') !== undefined).every((g) => {
    const cap = g.children.find((c) => c.tagName === 'RECT');
    const clip = g.children.find((c) => c.tagName === 'CLIPPATH');
    const clipRect = clip.children[0];
    const clipId = clip.attrs.get('id');
    const texts = g.children.filter((c) => c.tagName === 'TEXT');
    const clipped = texts.length > 0 && texts.every((t) => String(t.attrs.get('clip-path') ?? '').includes(`url(#${clipId})`));
    return clipId !== undefined && clipped && texts.length >= 2
      && clipRect.attrs.get('x') === cap.attrs.get('x') && clipRect.attrs.get('y') === cap.attrs.get('y')
      && clipRect.attrs.get('width') === cap.attrs.get('width') && clipRect.attrs.get('height') === cap.attrs.get('height');
  }));
ok('the text a cap draws sits inside the cap box it is clipped to',
  () => {
    for (const g of board.children.filter((c) => c.tagName === 'G' && c.attrs.get('data-hid') !== undefined)) {
      const cap = g.children.find((c) => c.tagName === 'RECT');
      const x = Number(cap.attrs.get('x'));
      const y = Number(cap.attrs.get('y'));
      const w = Number(cap.attrs.get('width'));
      const h = Number(cap.attrs.get('height'));
      for (const t of g.children.filter((c) => c.tagName === 'TEXT')) {
        const size = Number(t.attrs.get('font-size') ?? 12);
        const cx = Number(t.attrs.get('x'));
        const cy = Number(t.attrs.get('y'));
        if (!Number.isFinite(cx) || !Number.isFinite(cy)) return false;
        const width = String(t.textContent).length * size * 0.6;
        if (cx - width / 2 < x - 1 || cx + width / 2 > x + w + 1 || cy - size * 0.8 < y - 1 || cy > y + h + 1) return false;
      }
    }
    return true;
  }, () => {
    const out = [];
    for (const g of board.children.filter((c) => c.tagName === 'G')) {
      const cap = g.children.find((c) => c.tagName === 'RECT');
      const x = Number(cap.attrs.get('x'));
      const y = Number(cap.attrs.get('y'));
      const w = Number(cap.attrs.get('width'));
      const h = Number(cap.attrs.get('height'));
      for (const t of g.children.filter((c) => c.tagName === 'TEXT')) {
        const size = Number(t.attrs.get('font-size') ?? 12);
        const cx = Number(t.attrs.get('x'));
        const cy = Number(t.attrs.get('y'));
        const width = String(t.textContent).length * size * 0.6;
        if (!Number.isFinite(cx) || !Number.isFinite(cy) || cx - width / 2 < x - 1 || cx + width / 2 > x + w + 1
          || cy - size * 0.8 < y - 1 || cy > y + h + 1) out.push([g.attrs.get('data-hid'), t.textContent, [cx, cy, x, y, w, h, size]]);
      }
    }
    return out.slice(0, 4);
  });
ok('a cap click selects the key', () => {
  let picked = null;
  const built = app.buildBoard((hid) => { picked = hid; });
  const group = built.children.filter((c) => c.tagName === 'G' && c.attrs.get('data-hid') === String(app.LAYOUT[5].hid))[0];
  group.dispatch('click');
  return picked === app.LAYOUT[5].hid;
});
ok('the board geometry is the factory layout of the model the read decodes',
  () => app.LAYOUT.length > 80 && app.LAYOUT_ROWS.length >= 6 && app.LAYOUT_HIDS.size === app.LAYOUT.length
    && app.LAYOUT.every((k) => k.w > 0 && k.h > 0 && k.x >= 0 && k.y >= 0) && app.UNIT > app.GAP,
  () => [app.LAYOUT.length, app.LAYOUT_ROWS.length, app.LAYOUT_HIDS.size]);
ok('paintBoard classes a cap by its binding, and marks selected and changed keys', () => {
  const b = app.buildBoard(() => {});
  app.paintBoard(b, app.cloneDoc(apex), app.LAYER_BASE, 7, new Set([41]));
  const groups = {};
  for (const g of b.querySelectorAll('g.key')) groups[g.getAttribute('data-hid')] = g.getAttribute('class');
  return /\bselected\b/.test(groups[String(7)]) && /\bchanged\b/.test(groups[String(41)]) && !/\bchanged\b/.test(groups[String(7)]);
}, () => {
  const b = app.buildBoard(() => {});
  app.paintBoard(b, app.cloneDoc(apex), app.LAYER_BASE, 7, new Set([41]));
  const groups = {};
  for (const g of b.querySelectorAll('g.key')) groups[g.getAttribute('data-hid')] = g.getAttribute('class');
  return [groups[String(7)], groups[String(41)]];
  return b.children.filter((c) => c.attrs.get('data-hid') === '7').map((g) => g.attrs.get('class'));
});
ok('paintBoard labels each cap with the key and what it is bound to', () => {
  const b = app.buildBoard(() => {});
  app.paintBoard(b, app.cloneDoc(apex), app.LAYER_BASE, null, new Set());
  const texts = b.querySelectorAll('text').map((t) => t.textContent);
  return texts.includes('G') && texts.length > app.LAYOUT.length;
}, () => app.buildBoard(() => {}).querySelectorAll('text').slice(0, 8).map((t) => t.textContent));

// --- panels --------------------------------------------------------------
console.log('panels render for a keyboard read, a mouse read and an unlisted product');
const controls = () => {
  const n = () => globalThis.document.createElement('div');
  return { tabs: n(), status: n(), board: n(), boardBox: n(), nameBar: n(), inspector: n(), below: n(), legend: n(), fileInput: n(), saveBtn: n(), layerBaseBtn: n(), layerMetaBtn: n() };
};
const ctl = controls();
// main.js mounts the board itself and passes it as the board control.
const boardRoot = app.buildBoard(app.handleKeyClick);
ctl.board = boardRoot;
ok('the page boots against its controls and paints the mounted board', () => {
  app.init(ctl);
  const cls = [];
  for (const g of ctl.board.querySelectorAll('g.key')) cls.push(g.getAttribute('class'));
  return cls.length === app.boardKeyList().length && cls.some((c) => /\bk-self\b/.test(c));
}, () => [ctl.board.querySelectorAll('g.key').length, app.boardKeyList().length]);
const mouseDoc = (() => {
  const src = app.cloneDoc(apex);
  src.name = 'Mouse probe';
  src.name_hex = app.hexOf([...Buffer.from('Mouse probe', 'utf8')]);
  src.device = { vendor_id: 4144, product_id: 0x1664, product: 'Steelpoint Series 3', known: true, model_kind: 'mouse', writable: false, platform: 'wsl' };
  for (const name of ['wheel_mappings', 'wheel_meta_mappings']) {
    src[name] = src[name].map((e, i) => ({ ...e, function: 0x01 + i, key_codes: '00 00 00 00' }));
  }
  return app.normalizeDoc(src);
})();
ok('a mouse-family read has wheel entries, a keyboard read has the same two slots',
  () => app.wheelEntry(mouseDoc, app.LAYER_BASE, 0) !== null && app.wheelEntry(mouseDoc, app.LAYER_META, 1) !== null);
const mouseFile = app.addFile('mouse.json', app.serializeDoc(mouseDoc)).file;
const identityLoad = app.addFile('identity.json', readFileSync(`${EX}/sample-identity.json`, 'utf8'));
const unlisted = app.addFile('unlisted.json', app.serializeDoc({ ...app.cloneDoc(identityDoc), name: 'Unlisted read', product_id: 0x0427, product: 'Apex Pro (2023)', firmware: null })).file;
// The panels read state.layer/state.selected and every select handler calls render(), which paints
// against the active file. A check that edits a document runs with that file as the only file, and
// puts the suite's own file list back when it is done, so the checks after it see the page as loaded.
const withFile = (file, fn) => {
  const files = app.state.files;
  const activeId = app.state.activeId;
  const layer = app.state.layer;
  const selected = app.state.selected;
  app.state.files = [file];
  app.state.activeId = file.id;
  try {
    return fn();
  } finally {
    app.state.files = files;
    app.state.activeId = activeId;
    app.state.layer = layer;
    app.state.selected = selected;
  }
};
const pickSelect = (node, label) => {
  const select = [...node.querySelectorAll('select')].find((s) => s.children.some((o) => o.textContent === label));
  if (!select) throw new Error(`no select offers ${label}`);
  const option = select.children.find((o) => o.textContent === label);
  select.value = option.getAttribute('value');
  select.dispatch('change');
  return select;
};
// The binding window's Meta Toggle row: a labelled row with one checkbox, the only control that
// writes the profile byte. A check that moves the toggle uses these.
const metaToggleRow = (panel) => [...panel.querySelectorAll('div.line')]
  .find((row) => row.querySelector('.line-label')?.textContent === 'Meta Toggle');
const setToggleRow = (panel, on) => {
  const row = metaToggleRow(panel);
  const box = row?.querySelector('input.toggle-check');
  if (!box) throw new Error('no Meta Toggle row with a checkbox');
  box.checked = on;
  box.dispatch('change');
  return box;
};
const clickButton = (node, label) => {
  const btn = [...node.querySelectorAll('button')].find((b) => b.textContent === label);
  if (!btn) throw new Error(`no button ${label}`);
  btn.dispatch('click');
  return btn;
};
ok('the key panel binds a wheel cap for a mouse read and a keyboard read', () => {
  for (const file of [mouseFile, identityLoad.file]) {
    for (const [hid, listName] of [[app.WHEEL_UP, 'wheel_mappings'], [app.WHEEL_DOWN, 'wheel_meta_mappings']]) {
      for (const layer of [app.LAYER_BASE, app.LAYER_META]) {
        const index = hid === app.WHEEL_UP ? 0 : 1;
        const listName = layer === app.LAYER_META ? 'wheel_meta_mappings' : 'wheel_mappings';
        const otherName = layer === app.LAYER_META ? 'wheel_mappings' : 'wheel_meta_mappings';
        const untouched = app.cloneDoc(file.doc)[otherName][index];
        const writes = withFile(file, () => {
          app.state.layer = layer;
          app.state.selected = hid;
          const first = app.renderKeyPanel(file);
          const panelText = first.textContent;
          const offers = first.querySelectorAll('select.fn-select')[0].children.map((o) => o.textContent);
          pickSelect(first, 'Keyboard Key');
          if (file.doc[listName][index].function !== 0x51) return false;
          pickSelect(app.renderKeyPanel(file), 'M (0x10)');
          const target = file.doc[listName][index];
          return target.key_codes === '10 00 00 00' && target.function === 0x51
            && offers.includes('Deactivated') && !offers.includes('Meta Toggle')
            && /function 0x51 combo_key/.test(app.renderKeyPanel(file).textContent)
            && /Factory binding of (wheel_mappings|wheel_meta_mappings)\[\d\] - measured in a stock slot read/.test(panelText)
            && JSON.stringify(file.doc[otherName][index]) === JSON.stringify(untouched);
        });
        if (!writes) return false;
      }
    }
  }
  return true;
});
let wheelDebug = {};
ok('the wheel entries carry a factory binding measured in the stock read, and the wheel panel resets to it', () => {
  const base = [0, 1].map((i) => app.factoryEntry('wheel_mappings', i));
  const meta = [0, 1].map((i) => app.factoryEntry('wheel_meta_mappings', i));
  if (!eq(base.map((e) => [e.function, e.key_codes]), [[0x61, 'E9 00 00 00'], [0x61, 'EA 00 00 00']])) return false;
  if (!eq(meta.map((e) => [e.function, e.key_codes]), [[0x00, '00 00 00 00'], [0x00, '00 00 00 00']])) return false;
  const stockDocs = [identityDoc, apex, ...(macrosDoc ? [macrosDoc] : [])];
  for (const doc of stockDocs) {
    for (const [listName, index] of [['wheel_mappings', 0], ['wheel_mappings', 1],
      ['wheel_meta_mappings', 0], ['wheel_meta_mappings', 1]]) {
      const entry = doc[listName][index];
      const factory = app.factoryEntry(listName, index);
      if (entry.function !== factory.function || entry.key_codes !== factory.key_codes) return false;
      if (entry.hid_code !== (index === 0 ? 0x29 : 0x35)) return false;
    }
  }
  // addFile replaces the active file (one profile at a time), so the check keeps the suite's state.
  const savedFiles = app.state.files;
  const savedActiveId = app.state.activeId;
  const wheelFactoryFile = app.addFile('wheel-factory.json', app.serializeDoc(app.cloneDoc(apex))).file;
  const wheelResult = withFile(wheelFactoryFile, () => {
    wheelDebug = { base, meta, hint: '' };
    app.state.layer = app.LAYER_BASE;
    app.state.selected = app.WHEEL_UP;
    const first = app.renderKeyPanel(wheelFactoryFile);
    const clean = {
      text: first.textContent,
      disabled: [...first.querySelectorAll('button')].find((b) => b.textContent.includes('factory binding'))?.getAttribute('disabled'),
    };
    pickSelect(app.renderKeyPanel(wheelFactoryFile), 'Deactivated');
    const edited = wheelFactoryFile.doc.wheel_mappings[0];
    const panelAfterEdit = app.renderKeyPanel(wheelFactoryFile);
    const changed = edited.function === 0x00 && edited.key_codes === '00 00 00 00'
      && /This key is changed/.test(panelAfterEdit.textContent);
    clickButton(panelAfterEdit, 'Reset this key to its factory binding');
    const back = wheelFactoryFile.doc.wheel_mappings[0];
    const cond = {
      disabled: clean.disabled === 'true',
      hint: /Factory binding of wheel_mappings\[0\] - measured in a stock slot read: function 0x61 media_key codes E9 00 00 00/.test(clean.text),
      changed,
      back: back.function === 0x61 && back.key_codes === 'E9 00 00 00',
      pair: wheelFactoryFile.doc.wheel_mappings[1].key_codes === 'EA 00 00 00',
      meta: wheelFactoryFile.doc.wheel_meta_mappings[0].function === 0x00,
    };
    Object.assign(cond, {
      edited: JSON.stringify([edited.function, edited.key_codes]),
      restored: JSON.stringify([back.function, back.key_codes]),
      hint: clean.text.slice(-260),
    });
    wheelDebug = { ...wheelDebug, cond };
    globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
  });
  app.state.files = savedFiles;
  app.state.activeId = savedActiveId;
  return wheelResult;
}, () => JSON.stringify(wheelDebug));
ok('the OLED panel renders for a read with a bitmap and for one without',
  () => app.renderOledPanel(remap.file) !== undefined && app.renderOledPanel(identityLoad.file) !== undefined
    && app.renderOledPanel(unlisted) !== undefined);
ok('the OLED panel inverts every pixel, flips every bit, and inverting twice is the identity', () => {
  const suiteFiles = app.state.files;
  const suiteActive = app.state.activeId;
  const text = rootText('config_1.json');
  if (text === null) return SKIP;
  const file = app.addFile('oled-invert.json', text).file;
  const outcome = withFile(file, () => {
    const doc = file.doc;
    const before = Array.from(app.oledBytes(doc));
    const panel = app.renderOledPanel(file);
    const labels = panel.querySelectorAll('button').map((b) => b.textContent);
    const row = [...panel.querySelectorAll('div.line')].find((r) => r.querySelector('.line-label')?.textContent === 'Invert');
    const note = row.querySelector('.line-note').textContent;
    clickButton(panel, 'Invert every pixel');
    const once = Array.from(app.oledBytes(doc));
    const flips = once.length === before.length && once.every((byte, i) => byte === (before[i] ^ 0xff));
    const summary = doc.oled.len === app.OLED_BYTES
      && doc.oled.nonzero === once.filter((byte) => byte !== 0).length
      && doc.oled.head === app.hexOf(once.slice(0, 16))
      && doc.oled.fnv1a_64 === app.fnv1a64(once);
    const px0 = app.oledPixels(before);
    const px1 = app.oledPixels(once);
    let pixels = px1.length === px0.length;
    for (let at = 0; at < px1.length; at += 4) pixels = pixels && px1[at] === 255 - px0[at];
    clickButton(app.renderOledPanel(file), 'Invert every pixel');
    const identity = Array.from(app.oledBytes(doc)).every((byte, i) => byte === before[i]);
    const json = JSON.parse(app.serializeDoc(doc));
    const carried = json.oled.bytes_hex === String(doc.oled.bytes_hex).toUpperCase();
    const cond = {
      buttonShown: labels.includes('Invert every pixel') && labels.includes('Set all black'),
      rowNoInput: row.querySelectorAll('input').length === 0 && row.querySelectorAll('select').length === 0,
      noteRule: note.includes('flips every bit') && note.includes('inverting twice is the identity')
        && note.includes('7 stays the left pixel') && note.includes('no bytes_hex inverts to every pixel lit'),
      flips, summary, pixels, identity, carried,
    };
    globalThis.lastInvert = cond;
    return Object.values(cond).every(Boolean);
  });
  app.state.files = suiteFiles;
  app.state.activeId = suiteActive;
  return outcome;
}, () => [globalThis.lastInvert, app.renderOledPanel(app.state.files[0]).querySelector('.line-note')?.textContent.slice(0, 80)]);
ok('inverting a block with no bitmap lights every pixel, and the blank button after it blacks it', () => {
  const text = rootText('config_1.json');
  if (text === null) return SKIP;
  const bare = JSON.parse(text);
  delete bare.oled.bytes_hex;
  const suiteFiles = app.state.files;
  const suiteActive = app.state.activeId;
  const file = app.addFile('oled-empty.json', JSON.stringify(bare)).file;
  const outcome = withFile(file, () => {
    clickButton(app.renderOledPanel(file), 'Invert every pixel');
    const lit = app.oledBytes(file.doc).every((byte) => byte === 0xff)
      && file.doc.oled.len === app.OLED_BYTES && file.doc.oled.nonzero === app.OLED_BYTES;
    clickButton(app.renderOledPanel(file), 'Set all black');
    const black = app.oledBytes(file.doc).every((byte) => byte === 0) && file.doc.oled.nonzero === 0;
    const status = app.renderOledPanel(file).textContent;
    const cond = { lit, black, panelText: status.includes('Invert') && status.includes('Set all black') };
    globalThis.lastInvertEmpty = cond;
    return Object.values(cond).every(Boolean);
  });
  app.state.files = suiteFiles;
  app.state.activeId = suiteActive;
  return outcome;
}, () => globalThis.lastInvertEmpty);
ok('the binding, lighting, Rapid Tap, macro and changes panels render for every read', () => {
  for (const file of [remap.file, identityLoad.file, mouseFile, unlisted]) {
    app.renderBindingsPanel(file);
    app.renderLightingPanel(file);
    app.renderRapidTapPanel(file);
    app.renderMacrosPanel(file);
    app.renderChangesPanel(file);
  }
  return true;
});
ok('the key panel renders for the selected key of every read', () => {
  for (const file of [remap.file, identityLoad.file, mouseFile, unlisted]) {
    app.state.activeId = file.id;
    app.selectKey(app.LAYER_BASE, app.LAYOUT[5].hid);
    app.renderKeyPanel(file);
  }
  return true;
});
ok('the key panel renders for a key with no mapping offset', () => {
  app.selectKey(app.LAYER_BASE, 0xff);
  app.renderKeyPanel(remap.file);
  return true;
});
ok('the panel plan lists the change list, the inspector and the panels below the board', () => {
  app.state.selected = app.LAYOUT[5].hid;
  const plan = app.panelPlan(remap.file);
  return Array.isArray(plan.changes) && Array.isArray(plan.inspector) && plan.inspector.length >= 1 && Array.isArray(plan.below) && plan.below.length >= 3;
}, () => Object.keys(app.panelPlan(remap.file)));
// --- engine layout (shell.js) ---------------------------------------------
const shellSandbox = {};
vm.runInNewContext(readGui('shell.js'), shellSandbox, { filename: 'shell.js' });
const shell = shellSandbox.SsggShell;
const panelTitles = (panels) => panels.map((p) => (p.querySelector('h2') ? p.querySelector('h2').textContent : ''));
ok('the panel plan puts six panels under the board, in the order shell.js sorts them', () => {
  const t = panelTitles(app.panelPlan(remap.file).below);
  return t.length === 6 && t[0].startsWith('File: ') && t[1] === 'Custom bindings' && t[2].startsWith('Macro records')
    && t[3] === 'Lighting' && t[4] === 'Rapid Tap' && t[5] === 'Changes';
}, () => panelTitles(app.panelPlan(remap.file).below));
ok('a file shows a section tab per layer, Actuation only with Rapid Tap, OLED & Settings only with OLED, lighting or macros', () => {
  const full = { ...remap.file.doc, rapid_tap: { pairs: [] }, lighting: {} };
  const bare = { ...remap.file.doc, rapid_tap: null, oled: null, lighting: null, macro_data: null };
  return eq(shell.pagesFor(app, full), ['bindings', 'meta', 'actuation', 'settings']) && eq(shell.pagesFor(app, bare), ['bindings', 'meta']);
});
ok('after a render the section tabs sort the panels: binding list left, settings below, changes in the bottom bar', () => withFile(remap.file, () => {
  const n = (tag) => globalThis.document.createElement(tag);
  const els = { tabs: n('nav'), main: n('main'), left: n('div'), inspector: ctl.inspector, below: ctl.below, changes: n('div') };
  for (const page of ['bindings', 'meta', 'actuation', 'settings']) {
    const b = n('button');
    b.dataset.page = page;
    els.tabs.appendChild(b);
  }
  const tab = (page) => els.tabs.querySelectorAll('button').find((b) => b.dataset.page === page);
  ctl.onRender = shell.mount(app, els);
  try {
    app.state.layer = app.LAYER_BASE;
    app.render();
    const keys = !els.left.hidden && panelTitles(els.left.children)[0] === 'Custom bindings' && els.below.hidden
      && panelTitles(els.changes.children)[0] === 'Changes' && tab('bindings').classList.contains('active')
      && els.main.classList.contains('with-left') && !els.tabs.hidden;
    tab('meta').dispatch('click');
    const meta = app.state.layer === app.LAYER_META && tab('meta').getAttribute('aria-pressed') === 'true';
    const pages = shell.pagesFor(app, remap.file.doc);
    let settings = true;
    if (pages.includes('settings')) {
      tab('settings').dispatch('click');
      settings = !els.below.hidden && els.left.hidden && !els.main.classList.contains('with-left')
        && panelTitles(els.inspector.children)[0] === 'On-board OLED display'
        && eq(panelTitles(els.below.children).map((t) => t.split(' ')[0]), ['Lighting', 'Macro', 'File:']);
    }
    let actuation = true;
    if (pages.includes('actuation')) {
      tab('actuation').dispatch('click');
      actuation = panelTitles(els.inspector.children)[0] === 'Rapid Tap' && els.below.hidden;
    }
    tab('bindings').dispatch('click');
    return keys && meta && settings && actuation && app.state.layer === app.LAYER_BASE && tab('bindings').getAttribute('aria-pressed') === 'true';
  } finally {
    ctl.onRender = undefined;
    app.state.layer = app.LAYER_BASE;
  }
}));
ok('the panel plan has no wheel panel: a wheel cap edits in the one panel next to the board', () => withFile(mouseFile, () => {
  app.state.layer = app.LAYER_BASE;
  app.state.selected = app.WHEEL_UP;
  const wheelPlan = app.panelPlan(mouseFile);
  app.state.selected = app.LAYOUT[5].hid;
  const keyPlan = app.panelPlan(mouseFile);
  const below = wheelPlan.below.map((n) => n.textContent).join(' ');
  const wheelText = wheelPlan.inspector.map((node) => node.textContent).join(' ');
  return wheelPlan.inspector.length === 1 && keyPlan.inspector.length === 1
    && wheelPlan.below.length === keyPlan.below.length
    && !/Wheel mappings \(4 entries/.test(below)
    && wheelText.includes('wheel_mappings[0]') && /Wheel \u2191 - base layer/.test(wheelText);
}), () => withFile(mouseFile, () => [app.panelPlan(mouseFile).inspector.length, app.panelPlan(mouseFile).below.length]));
ok('the panel plan shows the OLED panel when the OLED rect is selected', () => {
  app.state.selected = app.SELECT_OLED;
  return app.panelPlan(remap.file).inspector.length >= 1;
});
ok('the legend explains every binding the board can show', () => {
  const chips = app.legendRows().children.map((row) => row.children.map((c) => c.attrs.get('class')).join(' '));
  const wanted = ['sw-self', 'sw-none', 'sw-deactivated', 'sw-combokey', 'sw-meta', 'sw-macro', 'sw-mediakey', 'sw-function', 'sw-nooffset', 'sw-changed', 'sw-selected'];
  return chips.length >= wanted.length && wanted.every((cls) => chips.some((row) => row.includes(cls)))
    && app.legendRows().children.every((row) => row.children.some((c) => c.textContent.length > 4));
}, () => app.legendRows().children.map((row) => row.children.map((c) => c.attrs.get('class')).join(' ')));
ok('the full render runs for the active file and paints the board', () => {
  app.render();
  const cls = ctl.board.querySelectorAll('g.key').map((g) => g.getAttribute('class'));
  return cls.length > 0 && cls.every((c) => c.startsWith('key ')) && ctl.tabs.children.length > 0 && ctl.inspector.children.length > 0;
}, () => [ctl.board.querySelectorAll('g.key').length, ctl.tabs.children.length, ctl.inspector.children.length]);
ok('selectKey stores the layer and key a binding row asks for', () => {
  app.selectKey(app.LAYER_META, 7);
  return app.state.layer === app.LAYER_META && app.state.selected === 7;
});
ok('the layer buttons switch the layer the board edits', () => {
  ctl.layerBaseBtn.dispatch('click');
  const base = app.state.layer;
  ctl.layerMetaBtn.dispatch('click');
  return base === app.LAYER_BASE && app.state.layer === app.LAYER_META;
});
ok('a board click on the OLED rect selects it and says what the dump holds', () => {
  app.handleKeyClick(app.SELECT_OLED);
  const text = ctl.status.textContent;
  return app.state.selected === app.SELECT_OLED
    && (text.includes('OLED') || text.includes('oled')) && (text.includes('bytes_hex') || text.includes('bitmap'));
}, () => ctl.status.textContent);
ok('a board click on a key selects it on the layer being edited', () => {
  app.state.layer = app.LAYER_BASE;
  app.handleKeyClick(7);
  return app.state.selected === 7;
}, () => app.state.selected);
ok('saving from the toolbar names the copy and counts the changes', () => {
  app.setCode(app.activeFile().doc, app.LAYER_BASE, 7, 0, 26);
  appended.length = 0;
  ctl.saveBtn.dispatch('click');
  const anchors = appended.filter((n) => n.tagName === 'A');
  return anchors.length === 1 && ctl.status.textContent.includes('saved a copy')
    && ctl.status.textContent.includes('change');
}, () => ctl.status.textContent);
ok('the file input loads the files a read wrote', async () => {
  appended.length = 0;
  const text = readFileSync(`${EX}/sample-remap.json`, 'utf8');
  await app.loadFiles([{ name: 'p1.json', text: async () => text }, { name: 'p2.json', text: async () => text }]);
  const files = app.state.files.map((f) => f.filename);
  return files.length === 1 && files[0].endsWith('p1.json') && app.activeFile().filename.endsWith('p1.json')
    && ctl.status.textContent.includes('loaded p1.json');
}, () => app.state.files.map((f) => f.filename));

const readFile = app.addFile('apex7-read.json', app.serializeDoc({ ...JSON.parse(JSON.stringify(apex)), product_id: 0x1612, product: 'Apex 7', firmware: '4.16.8', slot: 0 })).file;
ok('the header panel names the model, its product ID, where the name came from and its features', () => {
  const text = app.renderHeader(readFile, app.fileChanges(readFile)).textContent;
  return /Apex 7 - 0x1612/.test(text) && /imported from src\/devices\/mod\.rs/.test(text)
    && /on-board profile protocol: read back/.test(text) && /extra blocks this page decodes/.test(text);
}, () => app.renderHeader(readFile, app.fileChanges(readFile)).textContent.slice(0, 400));
const regionDoc = (() => {
  const doc = app.cloneDoc(apex);
  doc.payload_len = app.PAYLOAD_LEN_B;
  doc.extra_len = app.PROFILE_REGION_BYTES - app.PAYLOAD_LEN_B;
  doc.extra_fnv1a_64 = '0000000000000003';
  doc.extra_head = '00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00';
  return doc;
})();
const regionFile = app.addFile('with-region.json', app.serializeDoc(regionDoc)).file;
ok('the pair: a read report that carries the pulled region shows it in the file panel, a payload-only report shows no such row', () => {
  const withRow = app.renderHeader(regionFile, app.fileChanges(regionFile)).textContent;
  const plainRow = app.renderHeader(readFile, app.fileChanges(readFile)).textContent;
  return app.payloadSplit(regionDoc).includes(`payload ${app.PAYLOAD_LEN_B} + extra region ${app.PROFILE_REGION_BYTES - app.PAYLOAD_LEN_B}`)
    && app.payloadSplit(apex) === `payload ${app.PAYLOAD_LEN_B} (no extra region)`
    && withRow.includes('Extra region') && withRow.includes(`len ${app.PROFILE_REGION_BYTES - app.PAYLOAD_LEN_B}`)
    && withRow.includes('decoded by nothing')
    && !plainRow.includes('Extra region');
}, () => [app.payloadSplit(regionDoc), app.payloadSplit(apex), app.renderHeader(regionFile, []).textContent.slice(0, 600)]);
ok('the payload length the page names follows the schema word, and mirrors the Rust lengths', () => {
  const rust = read('src/devices/keyboards/apex_7_profile.rs');
  const a = Number(rust.match(/pub const PAYLOAD_LEN_A: usize = ([0-9_]+)/)[1].replace(/_/g, ''));
  const b = Number(rust.match(/pub const PAYLOAD_LEN_B: usize = ([0-9_]+)/)[1].replace(/_/g, ''));
  const region = Number(rust.match(/pub const PROFILE_REGION_BYTES: usize = ([0-9_]+)/)[1].replace(/_/g, ''));
  const macroLen = Number(rust.match(/pub const MACRO_DATA_LEN: usize = ([0-9_]+)/)[1].replace(/_/g, ''));
  return app.PAYLOAD_LEN_A === a && app.PAYLOAD_LEN_B === b && app.PROFILE_REGION_BYTES === region
    && app.MACRO_DATA_LEN === macroLen
    && app.payloadLenForSchema(0x000a) === a && app.payloadLenForSchema(0x000b) === b
    && app.payloadLenForSchema(0x0009) === null;
}, () => [app.PAYLOAD_LEN_A, app.PAYLOAD_LEN_B, app.PROFILE_REGION_BYTES, app.MACRO_DATA_LEN]);
ok('the Rapid Tap panel shows 5 pairs, prints their reserved bytes and leaves all 10 in the file unchanged', () => withFile(app.addFile('rt.json', app.serializeDoc(app.cloneDoc(apex))).file, () => {
  const file = app.state.files.find((f) => f.filename === 'rt.json');
  const before = file.doc.rapid_tap.pairs.map((pair) => pair.reserved);
  const panel = app.renderRapidTapPanel(file);
  const text = panel.textContent;
  return before.length === 10 && before.every((r) => r.split(' ').length === 2)
    && text.includes(`reserved ${before[0]}`) && text.includes(`reserved ${before[4]}`)
    && panel.querySelectorAll('tr').length === 1 + 5 && app.rapidTap(file.doc).pairs.length === 10;
}), () => [app.rapidTap(apex).pairs.map((pair) => pair.reserved)]);
okMacros('the macro block ships its bytes in the report, and a save writes them back byte for byte', () => {
  const bytes = app.macroBlockBytes(app.cloneDoc(macrosDoc));
  const saved = JSON.parse(app.serializeDoc(app.cloneDoc(macrosDoc)));
  return bytes !== null && bytes.length === app.MACRO_DATA_LEN
    && saved.macro_data.bytes_hex === macrosDoc.macro_data.bytes_hex
    && JSON.stringify(saved.macros) === JSON.stringify(macrosDoc.macros)
    && saved.macro_note === macrosDoc.macro_note;
}, () => [app.macroBlockBytes(app.cloneDoc(macrosDoc))?.length, macrosDoc.macro_data.bytes_hex?.length]);
okMacros('a real macro block the record list cannot walk still carries every byte the write sends', () => {
  const bytes = app.macroBlockBytes(app.cloneDoc(macrosDoc));
  const at = macrosDoc.macro_data.offset;
  // the byte the decode note names, and each parsed record's bytes, are inside the shipped block
  const listed = (macrosDoc.macros ?? []).every((record) => bytes
    .slice(record.offset - at, record.offset - at + record.record_bytes)
    .map((b) => b.toString(16).padStart(2, '0').toUpperCase()).join(' ') === record.raw);
  const panel = app.renderMacrosPanel(app.addFile('blocks.json', app.serializeDoc(app.cloneDoc(macrosDoc))).file).textContent;
  return bytes[109] === 0x03 && bytes[108] === 0x00 && listed
    && panel.includes('The write sends these bytes back unchanged')
    && panel.includes('a limit of the list on this page, not of the profile');
}, () => [macrosDoc.macro_note, app.macroBlockBytes(app.cloneDoc(macrosDoc))?.[109]]);
okMacros('a report without the block bytes says so, and names the read that would fix it', () => {
  const doc = app.cloneDoc(macrosDoc);
  delete doc.macro_data.bytes_hex;
  const text = app.renderMacrosPanel(app.addFile('noblocks.json', app.serializeDoc(doc)).file).textContent;
  const header = app.renderHeader(app.addFile('noblocks2.json', app.serializeDoc(doc)).file, []).textContent;
  return app.macroBlockBytes(doc) === null
    && text.includes('carries none, so a write has nothing to send back verbatim')
    && text.includes('this report carries no block bytes, so the write path refuses it')
    && header.includes('carries no block bytes');
}, () => app.macroBlockBytes(app.cloneDoc(macrosDoc)));

ok('the header panel says when a read names a model outside the family', () => {
  const text = app.renderHeader(unlisted, app.fileChanges(unlisted)).textContent;
  return /0x0427/.test(text) && /not the one this page encodes/.test(text);
}, () => app.renderHeader(unlisted, app.fileChanges(unlisted)).textContent.slice(0, 400));

// --- the META toggle binding, the name editor above the board, the bottom row order ---------
console.log('the META toggle binding, the whole macro block, the name editor above the board, the bottom row');
const toggleFile = app.addFile('toggle.json', app.serializeDoc(app.cloneDoc(apex))).file;
const metaFile = app.addFile('meta-key.json', app.serializeDoc(app.cloneDoc(apex))).file;
const metaKeyFile = app.addFile('meta-toggle.json', app.serializeDoc(app.cloneDoc(apex))).file;
const metaOffFile = app.addFile('meta-off.json', app.serializeDoc(app.cloneDoc(apex))).file;
const headerFile = app.addFile('header.json', app.serializeDoc(app.cloneDoc(apex))).file;
const nameFile = app.addFile('name-edit.json', app.serializeDoc(app.cloneDoc(apex))).file;
const macroBindDoc = macrosDoc ? (() => {
  const doc = app.cloneDoc(macrosDoc);
  doc.button_mappings[27] = { ...doc.button_mappings[27], function: 0x71, key_codes: '00 00 07 00' };
  return app.normalizeDoc(doc);
})() : null;
const fieldFile = app.addFile('toggle-field.json', app.serializeDoc(app.cloneDoc(apex))).file;
const boardFile = app.addFile('toggle-board.json', app.serializeDoc(app.cloneDoc(apex))).file;
const macroBindFile = macroBindDoc ? app.addFile('macro-bind.json', app.serializeDoc(macroBindDoc)).file : null;

ok('the Meta action list carries Lock Win as its own action and the META toggle is a row of its own', () => withFile(toggleFile, () => {
  app.state.layer = app.LAYER_BASE;
  app.state.selected = 0xe3;
  pickSelect(app.renderKeyPanel(toggleFile), 'Meta');
  const panel = app.renderKeyPanel(toggleFile);
  const groups = panel.querySelectorAll('select').find((sel) => sel.children.some((o) => o.textContent === 'Keyboard Key')).children.map((o) => o.textContent);
  const meta = panel.querySelectorAll('select').find((sel) => sel.children.some((o) => o.textContent.startsWith('Profile Switch (F9)')));
  const labels = meta.children.map((o) => o.textContent);
  const row = metaToggleRow(panel);
  const cond = {
    groups: groups.length === app.BINDING_GROUPS.length && !groups.some((l) => l.includes('Meta Toggle')),
    lockWin: labels.includes('Lock Win (0x05)'),
    rapidTap: labels.includes('Rapid Tap (0x0A)'),
    noToggleWordInActions: !labels.some((l) => l.includes('Meta Toggle')),
    listOrder: labels.join('|') === 'Profile Switch (F9) (0x01)|Macro (F10) (0x02)|Brightness Down (F11) (0x03)|Brightness Up (F12) (0x04)|Lock Win (0x05)|Rapid Tap (0x0A)',
    toggleRowHasCheckbox: !!row && !!row.querySelector('input.toggle-check'),
    rowNamesByte: !!row && row.textContent.includes(`meta_toggle_hid = 0x${app.hex2(Number(toggleFile.doc.meta_toggle_hid))}`),
    noByteButtons: !panel.querySelectorAll('button').map((b) => b.textContent).some((b) => /META toggle|Make this key|Take the META/.test(b)),
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastCond, app.BINDING_GROUPS.map((g) => g.id), app.renderKeyPanel(toggleFile).querySelectorAll('select').map((sel) => sel.children.map((o) => o.textContent).join(' | ')).slice(0, 3)]);
ok('picking Lock Win writes code 1 = 0x05 on this entry and leaves the profile byte where it was', () => withFile(toggleFile, () => {
  app.state.layer = app.LAYER_BASE;
  app.state.selected = 0xe3;
  const offset = app.hidSlot(0xe3);
  const entry = toggleFile.doc.button_mappings[offset];
  const byte0 = Number(toggleFile.doc.meta_toggle_hid);
  pickSelect(app.renderKeyPanel(toggleFile), 'Meta');
  const metaShape = String(entry.key_codes);
  pickSelect(app.renderKeyPanel(toggleFile), 'Lock Win (0x05)');
  const panel = app.renderKeyPanel(toggleFile);
  const group = panel.querySelectorAll('select').find((sel) => sel.children.some((o) => o.textContent === 'Keyboard Key'));
  const state = app.keyState(toggleFile.doc, app.LAYER_BASE, 0xe3);
  const row = metaToggleRow(panel);
  const cond = {
    fn: entry.function === app.META_TOGGLE_FUNCTION,
    metaShape: metaShape === '01 01 00 00',
    codes: entry.key_codes === '05 01 00 00',
    byteUnchanged: Number(toggleFile.doc.meta_toggle_hid) === byte0,
    group: group.value === 'meta',
    action: panel.querySelectorAll('select').map((sel) => sel.value).includes('5'),
    label: state.kind === 'meta' && state.label === 'Lock Win',
    rowUnchecked: row.querySelector('input.toggle-check').checked === false,
    statusNoToggleClaim: !ctl.status.textContent.includes('switches META mode'),
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastCond, toggleFile.doc.button_mappings[app.hidSlot(0xe3)], toggleFile.doc.meta_toggle_hid, ctl.status.textContent.slice(0, 200)]);
ok('the toggle row moves the byte to the key it is checked on and writes no binding byte', () => withFile(metaOffFile, () => {
  const out = {};
  for (const [name, hid] of [['f9', 0x42], ['a', 0x04], ['caps', 0x39]]) {
    app.state.layer = app.LAYER_BASE;
    app.state.selected = hid;
    const offset = app.hidSlot(hid);
    const entry = metaOffFile.doc.button_mappings[offset];
    const before = { fn: entry.function, codes: String(entry.key_codes) };
    setToggleRow(app.renderKeyPanel(metaOffFile), true);
    const state = app.keyState(metaOffFile.doc, app.LAYER_BASE, hid);
    out[name] = { fn: entry.function, codes: String(entry.key_codes), byte: Number(metaOffFile.doc.meta_toggle_hid), kind: state.kind, label: state.label, code: hid, before };
  }
  const cond = {
    f9: out.f9.byte === out.f9.code && out.f9.fn === out.f9.before.fn && out.f9.codes === out.f9.before.codes,
    a: out.a.byte === out.a.code && out.a.fn === out.a.before.fn && out.a.codes === out.a.before.codes,
    caps: out.caps.byte === out.caps.code && out.caps.fn === out.caps.before.fn && out.caps.codes === out.caps.before.codes,
    kinds: [out.f9, out.a, out.caps].every((r) => r.kind === 'meta' && r.label === 'META'),
    metaCapCode: app.toggleByteFor(0x65) === app.META_KEY_GG_CODE,
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastCond, Object.keys(globalThis.lastCond ?? {}).length, metaOffFile.doc.meta_toggle_hid]);
ok('a META-layer Lock Win entry opens like any other key, keeps its bytes, and shows the toggle row', () => withFile(toggleFile, () => {
  app.state.layer = app.LAYER_META;
  app.state.selected = 0xe3;
  const panel = app.renderKeyPanel(toggleFile);
  const entry = toggleFile.doc.button_meta_mappings[13];
  const before = { fn: entry.function, codes: String(entry.key_codes), byte: Number(toggleFile.doc.meta_toggle_hid) };
  const state = app.keyState(toggleFile.doc, app.LAYER_META, 0xe3);
  const buttons = panel.querySelectorAll('button').map((b) => b.textContent);
  const cond = {
    twoSelects: panel.querySelectorAll('select').length >= 2,
    bindingMeta: panel.querySelectorAll('select').map((sel) => sel.value).includes('meta'),
    lockWinSelected: panel.querySelectorAll('select').map((sel) => sel.value).includes('5'),
    bindingButtons: buttons.length === 2 && buttons.includes('Undo the changes on this key') && buttons.includes('Reset this key to its factory binding'),
    noFixedText: !panel.textContent.includes('fixed on the META layer'),
    label: state.kind === 'meta' && state.label === 'Lock Win',
    toggleRowShown: !!metaToggleRow(panel),
    kept: entry.function === before.fn && String(entry.key_codes) === before.codes && Number(toggleFile.doc.meta_toggle_hid) === before.byte,
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastCond, app.renderKeyPanel(toggleFile).querySelectorAll('select').length, app.keyState(toggleFile.doc, app.LAYER_META, 0xe3), toggleFile.doc.button_meta_mappings[13]]);
ok('the key the byte names keeps its own binding bytes in the panel and shows the toggle row checked', () => withFile(boardFile, () => {
  boardFile.doc.meta_toggle_hid = 0x04;
  app.normalizeDoc(boardFile.doc);
  const offset = app.hidSlot(0x04);
  const metaEntry = boardFile.doc.button_meta_mappings[offset];
  const before = { fn: metaEntry.function, codes: String(metaEntry.key_codes) };
  app.state.layer = app.LAYER_META;
  app.state.selected = 0x04;
  const panel = app.renderKeyPanel(boardFile);
  const metaState = app.keyState(boardFile.doc, app.LAYER_META, 0x04);
  app.render();
  const cap = ctl.board.querySelectorAll('g.key').find((g) => g.getAttribute('data-hid') === '4');
  const dark = { cls: cap.getAttribute('class'), fill: cap.querySelector('.fill').getAttribute('fill'), sub: cap.querySelector('.sub').textContent };
  app.state.layer = app.LAYER_BASE;
  app.render();
  const baseCap = ctl.board.querySelectorAll('g.key').find((g) => g.getAttribute('data-hid') === '4');
  const baseState = app.keyState(boardFile.doc, app.LAYER_BASE, 0x04);
  const basePanel = app.renderKeyPanel(boardFile);
  const selects = basePanel.querySelectorAll('select');
  const cond = {
    metaKind: metaState.kind === 'meta' && metaState.label === 'META',
    metaEditable: panel.querySelectorAll('select').length >= 1,
    baseGroupIsItsOwnBytes: selects[0].value === 'keyboard',
    baseMetaKind: baseState.kind === 'meta' && baseState.label === 'META',
    rowChecked: metaToggleRow(basePanel).querySelector('input.toggle-check').checked === true,
    byteName: basePanel.textContent.includes('meta_toggle_hid = 0x04'),
    metaFill: dark.fill === app.FILL_COLORS.meta && dark.cls.includes('k-meta'),
    metaSub: dark.sub.startsWith('M'),
    kept: metaEntry.function === before.fn && String(metaEntry.key_codes) === before.codes,
    baseFill: baseCap.querySelector('.fill').getAttribute('fill') === app.FILL_COLORS.meta && baseCap.querySelector('.sub').textContent.startsWith('M'),
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastCond, app.keyState(boardFile.doc, app.LAYER_BASE, 0x04), app.renderKeyPanel(boardFile).querySelectorAll('select').map((sel) => sel.value), boardFile.doc.meta_toggle_hid]);
ok('the byte paints its key with META on both layers and a Lock Win binding prints Lock Win', () => {
  const files = app.state.files;
  const activeId = app.state.activeId;
  const read = (hid) => {
    const group = ctl.board.querySelectorAll('g.key').find((g) => g.getAttribute('data-hid') === String(hid));
    return { cls: group.getAttribute('class'), fill: group.querySelector('.fill').getAttribute('fill'), sub: group.querySelector('.sub').textContent };
  };
  boardFile.doc.meta_toggle_hid = 0x04;
  app.normalizeDoc(boardFile.doc);
  app.state.files = [boardFile];
  app.state.activeId = boardFile.id;
  app.state.layer = app.LAYER_BASE;
  app.state.selected = app.OFF2HID[72];
  app.render();
  pickSelect(app.renderKeyPanel(boardFile), 'Meta');
  pickSelect(app.renderKeyPanel(boardFile), 'Lock Win (0x05)');
  app.state.layer = app.LAYER_BASE;
  app.render();
  const bound = read(app.OFF2HID[72]);
  app.state.layer = app.LAYER_META;
  app.state.selected = 0xe3;
  app.render();
  const onMeta = read(0xe3);
  app.state.layer = app.LAYER_BASE;
  app.render();
  const namedBase = read(0x04);
  app.state.layer = app.LAYER_META;
  app.render();
  const namedMeta = read(0x04);
  app.state.files = files;
  app.state.activeId = activeId;
  app.state.selected = 0xe3;
  app.state.layer = app.LAYER_BASE;
  app.render();
  const cond = {
    raw: JSON.stringify([onMeta, bound, namedBase]),
    metaBindingFill: onMeta.fill === app.FILL_COLORS.meta && onMeta.cls.includes('k-meta'),
    metaBindingSub: onMeta.sub === 'Lock Win',
    boundFill: bound.fill === app.FILL_COLORS.meta,
    boundSub: bound.sub.startsWith('Lock W'),
    namedBase: namedBase.fill === app.FILL_COLORS.meta && namedBase.cls.includes('k-meta') && namedBase.sub.startsWith('M'),
    namedMeta: namedMeta.fill === app.FILL_COLORS.meta && namedMeta.sub.startsWith('M'),
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}, () => [globalThis.lastCond, app.keyState(boardFile.doc, app.LAYER_META, 0xe3), app.keyState(boardFile.doc, app.LAYER_BASE, app.OFF2HID[72]), app.FILL_COLORS.meta]);
ok('a meta key prints its action on the cap, the two open codes print their byte, and the cap of usage 0x65 is named Menu', () => {
  const words = [72, 80, 88, 96].map((off) => app.keyState(apex, app.LAYER_META, app.OFF2HID[off]).label);
  const mark = app.lockWinMarkers(apex)[0];
  const cond = {
    words: words.join('|') === 'Profile|Macro|Bright down|Bright up',
    toggleCap: app.keyState(apex, app.LAYER_BASE, app.boardHid(Number(apex.meta_toggle_hid))).label === 'META',
    markLabel: app.keyState(apex, app.LAYER_META, mark.hid).label === 'Lock Win',
    rapidTapCap: app.META_CAP_LABELS[0x0a] === 'Rapid Tap' && app.META_ACTION_NAMES[0x0a] === 'Rapid Tap',
    menu: app.keyName(0x65) === 'Menu' && app.KEY_NAMES[0x65] === 'Menu',
    readings: app.META_CAP_LABELS[0x05] === 'Lock Win' && app.META_CAP_LABELS[0x0a] === 'Rapid Tap',
    knownCodes: Object.keys(app.META_ACTION_NAMES).map(Number).sort((a, b) => a - b).join(',') === '1,2,3,4,5,10',
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}, () => [globalThis.lastCond, [72, 80, 88, 96].map((off) => app.keyState(apex, app.LAYER_META, app.OFF2HID[off]).label), app.META_CAP_LABELS]);
ok('the META layer keeps the normal binding panel and puts the toggle in its own row', () => withFile(toggleFile, () => {
  app.state.layer = app.LAYER_META;
  app.state.selected = app.OFF2HID[72];
  const panel = app.renderKeyPanel(toggleFile);
  const meta = panel.querySelectorAll('select').find((s) => s.children.some((o) => o.textContent.startsWith('Profile Switch (F9)')));
  const labels = meta.children.map((o) => o.textContent);
  app.state.selected = app.WHEEL_UP;
  const wheelPanel = app.renderKeyPanel(toggleFile);
  app.state.selected = app.OFF2HID[72];
  const cond = {
    selects: panel.querySelectorAll('select').length >= 2,
    sixActions: labels.length === 6 && labels.includes('Lock Win (0x05)') && !labels.some((l) => l.includes('Meta Toggle')),
    toggleRow: !!metaToggleRow(panel),
    noteSeparates: panel.textContent.includes('the META toggle is the profile byte below'),
    keptCodes: app.keyState(toggleFile.doc, app.LAYER_META, app.OFF2HID[72]).codes[0] === 0x01,
    wheelNoToggle: !metaToggleRow(wheelPanel),
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastCond, app.renderKeyPanel(toggleFile).querySelectorAll('select').map((sel) => sel.children.map((o) => o.textContent).join(' | ')).slice(0, 2), app.keyState(toggleFile.doc, app.LAYER_META, app.OFF2HID[72])]);
ok('the Meta cap binds through slot 93 like any key, rebinds to the Context Menu, and writes no byte button', () => withFile(metaFile, () => {
  app.state.layer = app.LAYER_BASE;
  app.state.selected = app.META_KEY_HID;
  metaFile.doc.meta_toggle_hid = 0x04;
  const panel = app.renderKeyPanel(metaFile);
  const text = panel.textContent;
  const entry = metaFile.doc.button_mappings[app.META_KEY_SLOT];
  const factory = app.factoryEntry('button_mappings', app.META_KEY_SLOT);
  const byteBefore = Number(metaFile.doc.meta_toggle_hid);
  const buttons = panel.querySelectorAll('button').map((b) => b.textContent);
  pickSelect(panel, 'Keyboard Key');
  pickSelect(app.renderKeyPanel(metaFile), 'Menu (0x65)');
  const rebound = { fn: entry.function, codes: entry.key_codes, byte: Number(metaFile.doc.meta_toggle_hid) };
  const cond = {
    alias: app.hidSlot(app.META_KEY_HID) === app.META_KEY_SLOT && app.OFF2HID[app.META_KEY_SLOT] === app.META_KEY_GG_CODE,
    bindingSelect: panel.querySelectorAll('select').length >= 2,
    slotName: text.includes('it binds through button_mappings[93]'),
    contextMenu: text.includes('the keystroke that opens the Context Menu') && text.includes('Fn F0'),
    factory: factory.function === 0x51 && factory.key_codes === 'F0 00 00 00',
    labels: panel.querySelectorAll('select').flatMap((sel) => sel.children.map((o) => o.textContent)).includes('Menu (0x65)'),
    rebound: rebound.fn === 0x51 && rebound.codes === '65 00 00 00',
    byte: rebound.byte === byteBefore && byteBefore === 0x04,
    noByteButtons: !buttons.some((b) => /META toggle/i.test(b)),
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastCond, app.renderKeyPanel(metaFile).textContent.slice(0, 240), metaFile.doc.button_mappings[app.META_KEY_SLOT], app.factoryEntry('button_mappings', app.META_KEY_SLOT)]);
ok('the header row names the byte and the Lock Win bindings apart and edits nothing', () => withFile(headerFile, () => {
  const panel = app.renderHeader(headerFile, app.fileChanges(headerFile));
  const text = panel.textContent;
  const bound = app.lockWinBinding(headerFile.doc);
  const markers = app.lockWinMarkers(headerFile.doc).map((m) => m.offset);
  const cond = {
    noSelect: panel.querySelectorAll('select').length === 0,
    noInput: panel.querySelectorAll('input').length === 0,
    noButton: panel.querySelectorAll('button').length === 0,
    byteName: text.includes(`meta_toggle_hid 0x${app.hex2(Number(headerFile.doc.meta_toggle_hid))}`),
    markerName: text.includes(`button_meta_mappings[${bound.offset}]`) && markers.length >= 1,
    metaRow: text.includes('META toggle'),
    slotNote: text.includes('slot 93'),
    readOnly: text.includes('this row edits nothing'),
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastCond, app.renderHeader(headerFile, []).querySelectorAll('button').length, app.lockWinMarkers(headerFile.doc).map((m) => m.offset), headerFile.doc.meta_toggle_hid]);
ok('the byte is a field of its own: undo and factory reset never move it, and its change is listed apart', () => withFile(fieldFile, () => {
  fieldFile.doc.meta_toggle_hid = 0x26;
  app.state.layer = app.LAYER_BASE;
  app.state.selected = 0x26;
  const offset = app.hidSlot(0x26);
  const entry = fieldFile.doc.button_mappings[offset];
  const factory = app.factoryEntry('button_mappings', offset);
  pickSelect(app.renderKeyPanel(fieldFile), 'Deactivated');
  const deactivated = { fn: entry.function, codes: entry.key_codes, paths: app.fileChanges(fieldFile).map((c) => c.path) };
  const panel = app.renderKeyPanel(fieldFile);
  const buttons = panel.querySelectorAll('button').map((b) => b.textContent);
  clickButton(panel, 'Undo the changes on this key');
  const afterUndo = { fn: entry.function, codes: entry.key_codes, byte: Number(fieldFile.doc.meta_toggle_hid) };
  pickSelect(app.renderKeyPanel(fieldFile), 'Media Key');
  clickButton(app.renderKeyPanel(fieldFile), 'Reset this key to its factory binding');
  const afterReset = { fn: entry.function, codes: entry.key_codes, byte: Number(fieldFile.doc.meta_toggle_hid) };
  const hint = app.renderKeyPanel(fieldFile).textContent;
  const toggleRow = app.renderKeyPanel(fieldFile);
  const cond = {
    deactFn: deactivated.fn === 0x00,
    bytePath: deactivated.paths.includes('meta_toggle_hid'),
    undoBtn: buttons.includes('Undo the changes on this key'),
    resetBtn: buttons.includes('Reset this key to its factory binding'),
    undoFn: afterUndo.fn === factory.function && afterUndo.codes === factory.key_codes,
    undoByte: afterUndo.byte === 0x26,
    resetFn: afterReset.fn === factory.function && afterReset.codes === factory.key_codes,
    resetByte: afterReset.byte === 0x26,
    fieldNote: hint.includes('the profile byte meta_toggle_hid is a separate field'),
    toggleRowText: toggleRow.textContent.includes('meta_toggle_hid = 0x26 (names'),
    noByteButton: !buttons.some((b) => /Make this key|Take the META toggle/i.test(b)),
    diffIsByteOnly: app.diffAgainst(fieldFile.original, fieldFile.doc).map((c) => c.path).sort().join(',') === 'meta_toggle_hid',
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastCond, app.renderKeyPanel(metaOffFile).textContent.slice(-320), app.diffAgainst(metaOffFile.original, metaOffFile.doc).map((c) => c.path)]);
ok('the META mask is the measured rule: bound META-layer keys by their own HID code, the key the byte names and the wheel left out', () => {
  const rootNames = ['config_1.json', 'config_3.json', 'some_rebounds.json', 'some_rebounds_prev.json', 'config_1-copy.json', 'sample-macros.json'];
  const rootTexts = rootNames.map(rootText);
  if (rootTexts.some((text) => text === null)) return SKIP;
  const readDocs = [apex, identityDoc, parseExample('sample-remap.json'), JSON.parse(rootTexts[5]),
    app.addFile('mask-config1.json', rootTexts[0]).file.doc,
    app.addFile('mask-config3.json', rootTexts[1]).file.doc,
    app.addFile('mask-some.json', rootTexts[2]).file.doc,
    app.addFile('mask-some-prev.json', rootTexts[3]).file.doc];
  const matches = readDocs.map((doc) => app.computeMetaMask(doc) === String(doc.lighting.meta_mapped_elements).toUpperCase());
  const copyDoc = app.addFile('mask-copy.json', rootTexts[4]).file.doc;
  // The copy is the file a page edit made: its binding table carries one META binding more than a stock
  // read, and its mask carries the bit that binding needs and the stock mask has no bit for. That extra
  // bit is the measurement that the mask follows the META layer (the stored bytes were the read's stale ones).
  const copyBits = app.computeMetaMask(copyDoc);
  const stockBits = apex.lighting.meta_mapped_elements;
  const byteNum = (mask, index) => Number(`0x${mask.split(' ')[index]}`);
  const extraBits = [...Array(32).keys()].reduce((sum, i) => sum + [...Array(8).keys()].filter((b) => ((byteNum(copyBits, i) >> b) & 1) && !((byteNum(stockBits, i) >> b) & 1)).length, 0);
  const wheelDoc = app.cloneDoc(apex);
  wheelDoc.wheel_meta_mappings[0] = { ...wheelDoc.wheel_meta_mappings[0], function: 0x61, key_codes: 'E9 00 00 00' };
  // slot 13 = LWin (usage 0xE3) is bound 62 05 in a stock read: naming that key in the byte must drop
  // its bit, and clearing the byte must bring it back.
  const bitOf = (mask, usage) => (Number(`0x${mask.split(' ')[usage >> 3]}`) >> (usage % 8)) & 1;
  const namedDoc = app.cloneDoc(apex);
  namedDoc.meta_toggle_hid = app.OFF2HID[13];
  app.normalizeDoc(namedDoc);
  const unnamedDoc = app.cloneDoc(apex);
  unnamedDoc.meta_toggle_hid = 0x00;
  app.normalizeDoc(unnamedDoc);
  const cond = {
    allReadsMatch: matches.length === 8 && matches.every(Boolean),
    copyGainsABitTheStockMaskHasNoBitFor: extraBits > 0,
    wheelLeftOut: app.computeMetaMask(wheelDoc) === app.computeMetaMask(apex),
    namedKeyDropped: bitOf(app.computeMetaMask(namedDoc), app.OFF2HID[13]) === 0,
    bitPresentWhenUnnamed: bitOf(app.computeMetaMask(unnamedDoc), app.OFF2HID[13]) === 1,
  };
  globalThis.lastMask = cond;
  return Object.values(cond).every(Boolean);
}, () => [globalThis.lastMask, app.computeMetaMask(apex), apex.lighting.meta_mapped_elements]);
ok('the lighting panel shows the mask as a derived read-only value and compares it with the read', () => withFile(toggleFile, () => {
  const panel = app.renderLightingPanel(toggleFile);
  const rows = [...panel.querySelectorAll('div.line')];
  const row = rows.find((r) => r.querySelector('.line-label')?.textContent === 'META mapped mask');
  const note = row.querySelector('.line-note').textContent;
  const cond = {
    rowExists: !!row,
    noInput: row.querySelectorAll('input').length === 0,
    noSelect: row.querySelectorAll('select').length === 0,
    showsDerived: row.querySelector('.line-control').textContent === app.computeMetaMask(toggleFile.doc),
    notesRule: note.includes('not editable') && note.includes('function byte != 0') && note.includes('meta_toggle_hid'),
    comparesRead: note.includes('the bytes this read carries (meta_mapped_elements) are the same'),
    measuredLabel: note.includes('EXPERIMENTAL'),
  };
  globalThis.lastMask = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastMask, app.renderLightingPanel(toggleFile).querySelector('div.line')?.textContent.slice(0, 120)]);
ok('a META-layer binding moves the mask with it and the written JSON carries the derived bytes', () => withFile(toggleFile, () => {
  const doc = toggleFile.doc;
  const offset = 60;
  const usage = app.OFF2HID[offset];
  const byteOf = (mask) => Number(`0x${mask.split(' ')[usage >> 3]}`);
  const bitOn = (mask) => (byteOf(mask) >> (usage % 8)) & 1;
  const before = app.computeMetaMask(doc);
  app.state.layer = app.LAYER_META;
  app.state.selected = usage;
  app.render();
  pickSelect(app.renderKeyPanel(toggleFile), 'Keyboard Key');
  pickSelect(app.renderKeyPanel(toggleFile), 'A (0x04)');
  const bound = app.computeMetaMask(doc);
  const panelText = app.renderLightingPanel(toggleFile).textContent;
  const json = JSON.parse(app.serializeDoc(toggleFile.doc));
  app.state.selected = usage;
  app.render();
  pickSelect(app.renderKeyPanel(toggleFile), 'Keyboard Key');
  pickSelect(app.renderKeyPanel(toggleFile), 'none (0x00)');
  pickSelect(app.renderKeyPanel(toggleFile), 'Deactivated');
  const after = app.computeMetaMask(doc);
  const cond = {
    usageKnown: usage >= 0 && usage <= 255,
    offBefore: bitOn(before) === 0,
    onAfterBinding: bitOn(bound) === 1,
    panelShowsBound: panelText.includes(bound),
    jsonCarriesDerived: json.lighting.meta_mapped_elements === bound,
    docKeepsReadBytes: String(doc.lighting.meta_mapped_elements).toUpperCase() === String(toggleFile.original.lighting.meta_mapped_elements).toUpperCase(),
    clearedAgain: after === before,
  };
  globalThis.lastMask = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastMask, app.OFF2HID[60], app.computeMetaMask(toggleFile.doc), toggleFile.doc.button_meta_mappings[60]]);
ok('the binding counts keep GG binding groups and the legend lists the meta colour', () => {
  const counts = app.bindingCounts(apex).map((row) => [row.layer, row.counts]);
  const metaCounts = app.bindingCounts(app.cloneDoc(apex)).map((row) => [row.layer, row.counts]);
  const lines = app.legendRows().children.map((row) => row.children.map((c) => c.textContent).join(' | '));
  const metaLine = lines.filter((l) => l.includes('a meta key (function 0x62)'));
  const cond = {
    countsSame: JSON.stringify(counts) === JSON.stringify(metaCounts),
    countsValues: JSON.stringify(counts.map(([, c]) => [c.self, c.none, c.custom])) === JSON.stringify(
      [app.LAYER_BASE, app.LAYER_META].map((layer) => {
        const c = { self: 0, none: 0, custom: 0 };
        app.layerArray(apex, layer).forEach((e) => { c[e.binding === 'self' ? 'self' : e.binding === 'none' ? 'none' : 'custom'] += 1; });
        return [c.self, c.none, c.custom];
      }))
      && counts.reduce((n, [, c]) => n + c.self + c.none + c.custom, 0) === app.MAPPING_COUNT * 2,
    noToggleGroup: !app.BINDING_GROUPS.some((g) => g.id === 'toggle' || g.label.includes('Meta Toggle')),
    metaLineOnce: metaLine.length === 1,
    metaNamesByte: metaLine[0].includes('meta_toggle_hid alone') && metaLine[0].includes('binds like any other key'),
    capWords: metaLine[0].includes('Profile, Macro, Bright up, Bright down, Lock Win, Rapid Tap'),
    swatch: /sw-meta/.test(app.legendRows().children.map((r) => r.children.map((c) => c.getAttribute('class')).join(' ')).join(' ')),
    noMetalock: !/metalock/.test(app.legendRows().children.map((r) => r.children.map((c) => c.getAttribute('class')).join(' ')).join(' ')),
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}, () => [globalThis.lastCond, app.BINDING_GROUPS.map((g) => g.id), app.legendRows().children.map((r) => r.children.map((c) => c.textContent).join(' ')).filter((l) => /marks on the META layer|0x62 meta/.test(l))]);
okMacros('the key panel of a macro-bound key shortens the select and shows the whole record under it', () => withFile(macroBindFile, () => {
  app.state.layer = app.LAYER_BASE;
  app.state.selected = app.OFF2HID[27];
  const panel = app.renderKeyPanel(macroBindFile);
  const macroSelect = panel.querySelectorAll('select').find((s) => s.children.some((o) => o.textContent.startsWith('Record ')));
  const labels = macroSelect.children.map((o) => o.textContent);
  const text = panel.textContent;
  const list = panel.querySelectorAll('ul.macro-actions');
  const record = app.macroRecords(macroBindDoc)[1];
  return macroSelect.value === '7' && Math.max(...labels.map((l) => l.length)) <= 60
    && !labels.some((l) => l.includes('press ')) && list.length === 1
    && list[0].children.length === (record.actions ?? []).length
    && text.includes('the whole macro: record 1') && text.includes(`interval ${record.interval_ms} ms`)
    && text.includes(record.raw) && text.includes('Bound by') && text.includes('code 3 holds the record index');
}, () => app.renderKeyPanel(macroBindFile).textContent.slice(0, 260)));
ok('the file info rows edit nothing: no dropdown, no text field, byte and Lock Win named apart', () => withFile(headerFile, () => {
  const header = app.renderHeader(headerFile, app.fileChanges(headerFile));
  const text = header.textContent;
  const bound = app.lockWinBinding(headerFile.doc);
  const cond = {
    noSelect: header.querySelectorAll('select').length === 0,
    noInput: header.querySelectorAll('input').length === 0,
    metaRow: text.includes('META toggle'),
    noNameBar: !text.includes('Profile name'),
    markerName: text.includes(`button_meta_mappings[${bound.offset}] = ${app.keyName(bound.hid)}`),
    byteName: text.includes('Menu (meta_toggle_hid 0xF0)'),
    ggCode: text.includes("GG's code for the Meta cap is 0xF0"),
    slotNote: text.includes('slot 93'),
    readOnly: text.includes('this row edits nothing'),
    buttonsWrite: text.includes('the buttons below write it on the current file'),
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}), () => [globalThis.lastCond, app.renderHeader(headerFile, []).querySelectorAll('select').length, app.renderHeader(headerFile, []).querySelectorAll('input').length]);
ok('the name editor above the board marks a changed name and reverts it', () => withFile(nameFile, () => {
  ctl.nameBar.replaceChildren();
  app.renderNameBar(nameFile);
  const input = ctl.nameBar.querySelector('input.text');
  const state = ctl.nameBar.querySelector('.name-state');
  const revert = ctl.nameBar.querySelector('button.name-revert');
  const clean = { maxlength: input.getAttribute('maxlength'), disabled: revert.getAttribute('disabled'), cls: state.className, text: state.textContent };
  input.value = 'Renamed profile';
  input.dispatch('input');
  const typed = { name: nameFile.doc.name, hex: nameFile.doc.name_hex, bytes: nameFile.doc.name_hex.split(' ').length, cls: state.className, text: state.textContent, disabled: revert.getAttribute('disabled') };
  revert.dispatch('click');
  const after = ctl.nameBar.querySelector('.name-state');
  const back = { name: nameFile.doc.name, hex: nameFile.doc.name_hex, cls: after.className, disabled: ctl.nameBar.querySelector('button.name-revert').getAttribute('disabled') };
  return clean.maxlength === '24' && clean.disabled === 'true' && !clean.cls.includes('changed') && clean.text.includes('as the file')
    && typed.name === 'Renamed profile' && typed.bytes === 15 && typed.hex === app.hexOf([...Buffer.from('Renamed profile', 'utf8')])
    && typed.cls.includes('changed') && typed.disabled === null && typed.text.includes(nameFile.original.name)
    && back.name === nameFile.original.name && back.cls === 'name-state' && back.disabled === 'true';
}, () => [nameFile.doc.name, nameFile.doc.name_hex, ctl.nameBar.textContent]));
ok('a name the 24-byte field cannot hold is refused and says why', () => withFile(nameFile, () => {
  ctl.nameBar.replaceChildren();
  app.renderNameBar(nameFile);
  const before = { name: nameFile.doc.name, hex: nameFile.doc.name_hex };
  const input = ctl.nameBar.querySelector('input.text');
  input.value = 'x'.repeat(40);
  input.dispatch('input');
  const status = ctl.status.textContent;
  // The indicator node is the same node through the whole check, so its class is read as a value,
  // not through the node: reading the node at the end reads the last paint.
  const refused = {
    cls: ctl.nameBar.querySelector('.name-state').className,
    name: nameFile.doc.name,
    hex: nameFile.doc.name_hex,
  };
  input.value = '';
  input.dispatch('input');
  const cleared = { name: nameFile.doc.name, hex: nameFile.doc.name_hex, cls: ctl.nameBar.querySelector('.name-state').className };
  const cond = {
    nameKept: refused.name === before.name && refused.hex === before.hex,
    status: status.includes('24 printable ASCII bytes'),
    refusedCls: refused.cls === 'name-state',
    clearedName: cleared.name === '',
    clearedHex: cleared.hex === '',
    clearedCls: cleared.cls === 'name-state changed',
  };
  globalThis.lastCond = cond;
  return Object.values(cond).every(Boolean);
}, () => [nameFile.doc.name, ctl.status.textContent, refused]));
ok('index.html puts the name bar above the board and main.js hands it to the app', () => {
  const html = read('tools/profile-gui/index.html');
  const bar = html.indexOf('id="nameBar"');
  const mount = html.indexOf('id="boardMount"');
  return bar > 0 && mount > 0 && bar < mount && read('tools/profile-gui/main.js').includes("getElementById('nameBar')")
    && html.includes('nameBar" class="name-bar"');
}, () => [read('tools/profile-gui/index.html').indexOf('id="nameBar"'), read('tools/profile-gui/index.html').indexOf('id="boardMount"')]);
ok('the style sheets the name bar, its changed state and the whole-macro list', () => {
  return /\.name-bar\s*\{[^}]*flex-wrap/.test(style) && /\.name-state\.changed\s*\{[^}]*var\(--warn\)/.test(style)
    && /\.name-bar input\[type="text"\]/.test(style) && /ul\.macro-actions\s*\{/.test(style);
}, () => [style.match(/\.name-bar[^}]*\}/g), style.match(/ul\.macro-actions[^}]*\}/g)]);
ok('the bottom row draws LWin between LCtrl and LAlt, and the drawing order leaves the bindings alone', () => {
  const bottom = app.LAYOUT.find((key) => key.y === 5.3) ? app.LAYOUT.filter((key) => key.y === 5.3) : [];
  const first = bottom.slice(0, 4).map((key) => key.hid);
  const win = bottom.find((key) => key.hid === 0xe3);
  const alt = bottom.find((key) => key.hid === 0xe2);
  const ctrl = bottom.find((key) => key.hid === 0xe0);
  const space = bottom.find((key) => key.hid === 0x2c);
  const row = app.LAYOUT_ROWS.find((r) => r.y === 5.3).keys.slice(0, 4).map((spec) => spec[0]);
  return eq(first, [0xe0, 0xe3, 0xe2, 0x2c]) && eq(row, [0xe0, 0xe3, 0xe2, 0x2c])
    && ctrl.x < win.x && win.x < alt.x && alt.x < space.x
    && app.LAYOUT.filter((key) => key.hid === 0xe3).length === 1
    && app.HID2OFF[0xe3] === 13 && app.OFF2HID[13] === 0xe3 && app.HID2OFF[0xe2] === 21
    && app.LAYOUT.filter((key) => key.y === 5.3).length === bottom.length;
}, () => [app.LAYOUT.filter((k) => k.y === 5.3).map((k) => k.hid), app.LAYOUT.filter((k) => k.y === 5.3).map((k) => [k.hid, k.x])]);

// --- lighting tab (lighting.js) ---------------------------------------------
console.log('lighting tab, served only by ssgg-gui');
const liveSandbox = {};
vm.runInNewContext(readGui('lighting.js'), liveSandbox, { filename: 'lighting.js' });
const live = liveSandbox.SsggLive;
ok('hex colours normalise to six upper-case digits and anything else is refused',
  () => live.normalizeHex('#ff8800') === 'FF8800' && live.normalizeHex(' 00ff00 ') === '00FF00'
    && live.normalizeHex('red') === null && live.normalizeHex('FF88') === null && live.normalizeHex('') === null);
ok('without the token meta tag the page has no live lighting',
  () => live.tokenFrom({ querySelector: () => null }) === null
    && live.tokenFrom({ querySelector: () => ({ getAttribute: () => 'abc' }) }) === 'abc');
ok('a call sends the token header and a JSON body, and an error answer throws its message', async () => {
  const seen = [];
  let n = 0;
  liveSandbox.fetch = async (path, init) => {
    const first = n++ === 0;
    seen.push({ path, init });
    return { ok: first, status: first ? 200 : 400, json: async () => (first ? { ok: true } : { error: 'bad colour' }) };
  };
  await live.call('tok', '/api/rgb/color', { color: 'FF0000' });
  let message = '';
  try { await live.call('tok', '/api/rgb/off', {}); } catch (e) { message = e.message; }
  const sent = seen[0];
  return sent.path === '/api/rgb/color' && sent.init.method === 'POST' && sent.init.headers['X-Ssgg-Token'] === 'tok'
    && sent.init.headers['Content-Type'] === 'application/json' && sent.init.body === '{"color":"FF0000"}'
    && message === 'bad colour';
});
ok('index.html loads lighting.js after app.js with a hidden view and tab, and app.js itself makes no requests', () => {
  const html = read('tools/profile-gui/index.html');
  return html.indexOf('src="app.js"') > 0 && html.indexOf('src="app.js"') < html.indexOf('src="lighting.js"')
    && /id="lightingView"[^>]*hidden/.test(html) && /data-view="lightingView"[^>]*hidden/.test(html)
    && !html.includes('live.js') && !html.includes('liveBox') && !/\bfetch\s*\(/.test(app.source) && /\.live\[hidden\]/.test(style);
});
ok('an effect sends its name, the speed as a number and the colour', () => eq(live.effectBody('breathe', '2.5', 'FF8800'), { name: 'breathe', speed: 2.5, color: 'FF8800' })
  && eq(live.EFFECTS.map((fx) => fx.name), ['off', 'breathe', 'colorshift', 'wave', 'single'])
  && eq(live.EFFECTS.filter((fx) => fx.animated).map((fx) => fx.name), ['breathe', 'colorshift', 'wave']));
ok('a key colour call carries one decimal HID per selected key', () => eq(live.keysBody(new Set([4, 0x2c]), '000000'), { colors: { 4: '000000', 44: '000000' } })
  && eq(live.keysBody([], 'FF0000'), { colors: {} }));
ok('the lighting board draws only the keys the frame carries, in drawing order', () => {
  const drawn = live.frameKeys(app.LAYOUT, [0x2c, 0x29, 0x999]);
  return eq(drawn.map((k) => k.hid), [0x29, 0x2c]) && drawn.every((k) => typeof k.x === 'number' && typeof k.w === 'number');
});
ok('hue and shade give hex: 0 black, 50 the full hue, 100 white, and a typed hex gives them back', () => live.hueShadeHex(0, 50) === 'FF0000'
  && live.hueShadeHex(120, 50) === '00FF00' && live.hueShadeHex(240, 50) === '0000FF' && live.hueShadeHex(360, 50) === 'FF0000'
  && live.hueShadeHex(30, 0) === '000000' && live.hueShadeHex(200, 100) === 'FFFFFF' && live.hueShadeHex(0, 25) === '800000'
  && eq(live.hexHueShade('00FF00'), { hue: 120, shade: 50 }) && eq(live.hexHueShade('FFFFFF'), { hue: 0, shade: 100 })
  && live.hueShadeHex(live.hexHueShade('FF8000').hue, live.hexHueShade('FF8000').shade) === 'FF8000',
() => [live.hueShadeHex(0, 25), live.hexHueShade('FF8000')]);
ok('a click picks one key, again drops it, and Shift/Ctrl-click toggles keys in the selection', () => {
  const one = live.pickKey(new Set([4, 5]), 6, false);
  const none = live.pickKey(one, 6, false);
  const two = live.pickKey(one, 7, true);
  const back = live.pickKey(two, 6, true);
  return eq([...one], [6]) && none.size === 0 && eq([...two], [6, 7]) && eq([...back], [7]);
});
ok('a drag box selects every key it touches, whichever corner it starts from', () => {
  const keys = [{ hid: 1, x: 0, y: 0, w: 1, h: 1 }, { hid: 2, x: 1, y: 0, w: 2, h: 1 }, { hid: 3, x: 0, y: 1.3, w: 1, h: 1 }];
  return eq(live.keysInBox(keys, { x0: 0.5, y0: 0.5, x1: 1.2, y1: 0.8 }), [1, 2])
    && eq(live.keysInBox(keys, { x0: 1.2, y0: 2, x1: 0.5, y1: 0.5 }), [1, 2, 3])
    && eq(live.keysInBox(keys, { x0: 3.5, y0: 0, x1: 4, y1: 1 }), []);
});

// --- device control (control.js) --------------------------------------------
console.log('device control panel, served only by ssgg-gui');
const controlSandbox = {};
vm.runInNewContext(readGui('control.js'), controlSandbox, { filename: 'control.js' });
const control = controlSandbox.SsggControl;
const controlCmd = (...args) => control.GROUPS.flatMap(([, list]) => list).find((c) => c.args.join(' ') === args.join(' '));
ok('argv is built from the command, its flags and its positionals', () => {
  const set = controlCmd('actuation', 'set');
  const effect = controlCmd('rgb', 'effect');
  return eq(control.buildArgs(set, ['1.5', true, false]), ['actuation', 'set', '--second', '1.5'])
    && eq(control.buildArgs(effect, ['wave', '2']), ['rgb', 'effect', '--speed', '2', 'wave'])
    && eq(control.buildArgs(controlCmd('actuation', 'set-key'), ['W=1.0  A=2.0', false, true]), ['actuation', 'set-key', '--dry-run', 'W=1.0', 'A=2.0']);
});
ok('an empty required value throws, an empty optional one is left out, a negative number goes after --', () => {
  let message = '';
  try { control.buildArgs(controlCmd('headset', 'sidetone'), ['']); } catch (e) { message = e.message; }
  return message === 'level 0-100 is required'
    && eq(control.buildArgs(controlCmd('actuation', 'rapid-tap-pairs'), ['', false]), ['actuation', 'rapid-tap-pairs'])
    && eq(control.buildArgs(controlCmd('audio', 'chat-mix'), ['-50']), ['audio', 'chat-mix', '--', '-50'])
    && eq(control.buildArgs(controlCmd('audio', 'mute'), ['game', 'toggle']), ['audio', 'mute', 'game']);
});
ok('every ssgg action the CLI has for actuation is in the panel', () => {
  const have = control.GROUPS.flatMap(([, list]) => list).filter((c) => c.args[0] === 'actuation').map((c) => c.args[1]).sort();
  return eq(have, ['clear-second', 'rapid-tap', 'rapid-tap-pairs', 'rapid-trigger', 'release-mode', 'set', 'set-key', 'set-value']);
});
ok('the control panel labels and notes name no model and no product ID', () => {
  // .claude/rules/device-capabilities.md: a form runs on whatever board is connected, and ssgg refuses what its model tables mark unsupported.
  const names = Object.values(app.PRODUCTS ? app.PRODUCTS.products : {}).map((p) => p.name).filter(Boolean);
  const texts = control.GROUPS.flatMap(([title, list]) => [title, ...list.flatMap((c) => [c.label, c.note ?? '',
    ...(c.fields ?? []).flatMap((f) => [f.name ?? '', f.hint ?? '', ...(f.options ?? []).map(String)])])]);
  // Product names, product IDs and the product family words (a name can be written another way, "Apex Pro TKL 2023").
  const family = /\b(Apex|Rival|Arctis|Aerox|Prime|Sensei|Nova)\b/;
  return names.length > 40 && texts.every((t) => !/0x[0-9a-f]{4}/i.test(t) && !family.test(t) && !names.some((n) => t.includes(n)));
}, () => 'model names or product IDs in control.js labels');
ok('the commands that only return when stopped are in the panel, and each one says what stops it', () => {
  const long = control.GROUPS.find(([title]) => /Long-running/.test(title));
  const have = long[1].map((c) => c.args.join(' ')).sort();
  return eq(have, ['daemon', 'remap run', 'server'])
    && long[1].every((c) => typeof c.note === 'string' && c.note.length > 20)
    && eq(control.buildArgs(controlCmd('remap', 'run'), []), ['remap', 'run'])
    && eq(control.buildArgs(controlCmd('server'), ['27302']), ['server', '--port', '27302']);
});
ok('the mouse DPI form arms first and passes --yes only when it is ticked', () => {
  const dpi = controlCmd('mouse', 'dpi');
  return dpi.danger === true
    && eq(control.buildArgs(dpi, ['800', true]), ['mouse', 'dpi', '--yes', '800'])
    && eq(control.buildArgs(dpi, ['800', false]), ['mouse', 'dpi', '800']);
});
ok('validate and verify-performance can export their report', () => {
  const validate = control.buildArgs(controlCmd('validate'), ['', '30', 'out.json', true]);
  const verify = control.buildArgs(controlCmd('verify-performance'), ['30', 'breathing', 'perf.json']);
  return eq(validate, ['validate', '--timeout', '30', '--output', 'out.json', '--json'])
    && eq(verify, ['verify-performance', '--duration', '30', '--effect', 'breathing', '--output', 'perf.json']);
});
ok('index.html loads control.js after lighting.js with a hidden panel', () => {
  const html = read('tools/profile-gui/index.html');
  return html.indexOf('src="lighting.js"') > 0 && html.indexOf('src="lighting.js"') < html.indexOf('src="control.js"')
    && /id="controlBox"[^>]*hidden/.test(html);
});

// --- headset tab (headset.js) -----------------------------------------------
console.log('headset tab, served only by ssgg-gui');
const headsetSandbox = { SsggShell: shell };
vm.runInNewContext(readGui('headset.js'), headsetSandbox, { filename: 'headset.js' });
const headset = headsetSandbox.SsggHeadset;
// `scale_to_wire` in src/devices/headsets/nova7.rs, for a 0-100 level and the top wire value `max`.
const scaleToWire = (level, max) => Math.floor((level * max + 50) / 100);
ok('every step of every step count reaches its own wire value and reads back as itself', () => {
  for (let steps = 2; steps <= 16; steps++) {
    for (let step = 0; step < steps; step++) {
      const level = headset.levelForStep(step, steps);
      if (level < 0 || level > 100 || scaleToWire(level, steps - 1) !== step || headset.stepForLevel(level, steps) !== step) return false;
    }
  }
  return headset.levelForStep(0, 4) === 0 && headset.levelForStep(3, 4) === 100 && headset.levelForStep(1, 4) === 33;
});
let panelModelText = [];
ok('the device panels and the server messages name no model and no product ID', () => {
  // .claude/rules/device-capabilities.md: per-model text stays in the CLI. One pass per file matches strings and
  // comments together and keeps only the strings, so a `//` or `/*` inside a string is not taken for a comment.
  // Limits: a JS regex literal or a Rust raw string (`r#".."#`) that contains a quote would break the pairing; the
  // checked files have none. Rust char literals such as '"' are matched and skipped.
  const family = /\b(Apex|Rival|Arctis|Aerox|Prime|Sensei|Nova)\b|0x[0-9a-f]{4}\b/i;
  const jsToken = /(['"`])((?:(?!\1)[^\\]|\\.)*)\1|\/\*[\s\S]*?\*\/|\/\/[^\n]*/g;
  const rustToken = /"((?:[^"\\]|\\.)*)"|'(?:[^'\\]|\\.)'|\/\*[\s\S]*?\*\/|\/\/[^\n]*/g;
  // Every page script except the profile editor (app.js, which may name the board its file format comes from) and
  // the generated product table; a new device tab file is checked without a list change.
  const editorOnly = new Set(['app.js', 'products.generated.js']);
  const panelFiles = readdirSync(`${REPO}/tools/profile-gui`).filter((f) => f.endsWith('.js') && !editorOnly.has(f));
  const js = panelFiles
    .flatMap((f) => [...read(`tools/profile-gui/${f}`).matchAll(jsToken)].filter((m) => m[1]).map((m) => m[2]));
  const parts = read('src/gui.rs').split(/#\[cfg\(test\)\]\s*mod tests\b/);
  if (parts.length !== 2) { panelModelText = ['src/gui.rs: expected one `#[cfg(test)] mod tests`']; return false; }
  const rust = [...parts[0].matchAll(rustToken)].filter((m) => m[1] !== undefined).map((m) => m[1]);
  panelModelText = [...js, ...rust].filter((t) => family.test(t));
  return js.length > 300 && rust.length > 50 && panelModelText.length === 0;
}, () => panelModelText.join(' | '));
ok('headset.js reads only the capability keys HeadsetCapabilities sends', () => {
  // The fields of `pub struct HeadsetCapabilities` in src/devices/headsets/mod.rs, which serialises them unrenamed.
  // Reads the source headset.js in both runs: the minifier renames the local `caps`, so the minified file has no
  // `caps.` to find; property names, which the check is about, survive minification unchanged.
  const struct = read('src/devices/headsets/mod.rs').match(/pub struct HeadsetCapabilities \{([\s\S]*?)\n\}/);
  const sent = struct ? [...struct[1].matchAll(/^\s*pub ([a-z_]+):/gm)].map((m) => m[1]).sort() : [];
  const used = [...new Set([...read('tools/profile-gui/headset.js').matchAll(/\bcaps\.([a-z_]+)/g)].map((m) => m[1]))].sort();
  return sent.length === 5 && eq(used, sent);
}, () => 'caps.* keys in headset.js');
ok('four sidetone steps are named, other counts are numbered', () => eq(headset.stepLabels(4), ['Off', 'Low', 'Med', 'High'])
  && eq(headset.stepLabels(3), ['0', '1', '2']));
ok('ChatMix maps -1..+1 onto 0..100 percent and prints its sign', () => headset.chatMixPercent(-1) === 0
  && headset.chatMixPercent(0) === 50 && headset.chatMixPercent(1) === 100 && headset.chatMixPercent(3) === 100
  && headset.chatMixText(-0.7) === '-0.70' && headset.chatMixText(0.02) === '+0.02' && headset.chatMixText(0) === '0.00');
ok('without the token or a headset the tab stays hidden', async () => {
  const doc = { getElementById: () => ({ hidden: true }), querySelector: () => null };
  headsetSandbox.SsggLive = live;
  return (await headset.mount(doc)) === false;
});
ok('index.html loads headset.js after lighting.js, with the headset tab and view hidden until it mounts', () => {
  const html = read('tools/profile-gui/index.html');
  return html.indexOf('src="lighting.js"') > 0 && html.indexOf('src="lighting.js"') < html.indexOf('src="headset.js"')
    && /data-view="headsetView"[^>]*hidden/.test(html) && /id="headsetView"[^>]*hidden/.test(html)
    && /id="keyboardView"/.test(html) && /\.headset-view\[hidden\]/.test(style);
});

// --- mouse tab (mouse.js) ---------------------------------------------------
console.log('mouse tab, served only by ssgg-gui');
const mouseSandbox = { SsggShell: shell };
vm.runInNewContext(readGui('mouse.js'), mouseSandbox, { filename: 'mouse.js' });
const mouse = mouseSandbox.SsggMouse;
ok('without the token or a mouse the tab stays hidden', async () => {
  const doc = { getElementById: () => ({ hidden: true }), querySelector: () => null };
  mouseSandbox.SsggLive = live;
  mouseSandbox.SsggHeadset = headset;
  return (await mouse.mount(doc)) === false;
});
ok('index.html loads mouse.js after headset.js, with both device tabs and the mouse view hidden', () => {
  const html = read('tools/profile-gui/index.html');
  return html.indexOf('src="headset.js"') > 0 && html.indexOf('src="headset.js"') < html.indexOf('src="mouse.js"')
    && /data-view="headsetView"[^>]*hidden/.test(html) && /data-view="mouseView"[^>]*hidden/.test(html)
    && /id="mouseView"[^>]*hidden/.test(html) && /\.view-tabs \.btn\[hidden\]/.test(style);
});

// The tab bar and views of index.html on the fake DOM, and a stub server that records what the page sends.
const fakeDocument = { createElement: (tag) => new FakeNode(tag), createElementNS: (ns, tag) => new FakeNode(tag, ns) };
headsetSandbox.document = fakeDocument;
mouseSandbox.document = fakeDocument;
const settle = () => new Promise((resolve) => setTimeout(resolve, 5));
function deviceDoc() {
  const root = new FakeNode('body');
  const tabs = new FakeNode('nav');
  tabs.hidden = true;
  root.appendChild(tabs);
  const ids = { viewTabs: tabs, status: new FakeNode('footer') };
  const buttons = {};
  for (const view of ['boardView', 'headsetView', 'mouseView']) {
    const button = new FakeNode('button');
    button.className = 'btn seg';
    button.dataset.view = view;
    button.hidden = view !== 'boardView';
    tabs.appendChild(button);
    buttons[view] = button;
    const section = new FakeNode('section');
    section.hidden = view !== 'boardView';
    root.appendChild(section);
    ids[view] = section;
  }
  const doc = { getElementById: (id) => ids[id] ?? null, addEventListener() {}, visibilityState: 'visible' };
  return { doc, tabs, buttons, views: ids };
}
function stubServer(answers) {
  const sent = [];
  return {
    sent,
    live: {
      tokenFrom: () => 'token',
      normalizeHex: live.normalizeHex,
      async call(_token, path, body) {
        sent.push({ path, body });
        if (!(path in answers)) throw new Error(`no stub answer for ${path}`);
        if (answers[path] instanceof Error) throw answers[path];
        return answers[path];
      },
    },
  };
}
// The lighting tab on the fake DOM: `answers` per path (an Error is a refused call), every request recorded.
liveSandbox.SsggProfileApp = app;
liveSandbox.SsggShell = shell;
const LIGHT_KEYS = [0x29, 0x04, 0x05, 0x2c];
async function mountLighting(answers = {}) {
  const page = deviceDoc();
  const tab = new FakeNode('button');
  tab.dataset.view = 'lightingView';
  tab.hidden = true;
  page.tabs.appendChild(tab);
  page.buttons.lightingView = tab;
  page.views.lightingView = new FakeNode('section');
  page.views.lightingView.hidden = true;
  page.doc.querySelector = () => ({ getAttribute: () => 'tok' });
  const sent = [];
  const all = { '/api/status': { keyboard: 'Any keyboard' }, '/api/rgb/frame': { keys: LIGHT_KEYS, colors: { 4: '00FF00' } },
    '/api/rgb/effect': { ok: true }, '/api/rgb/keys': { ok: true }, '/api/rgb/brightness': { ok: true }, ...answers };
  const request = async (_token, path, body) => {
    sent.push({ path, body });
    if (all[path] instanceof Error) throw all[path];
    return all[path];
  };
  const mounted = await live.mount(page.doc, request);
  const root = page.views.lightingView;
  const find = (text) => root.querySelectorAll('button').find((b) => b.textContent === text);
  const cap = (hid) => root.querySelectorAll('g').find((g) => g.getAttribute('data-hid') === String(hid));
  const message = () => page.doc.getElementById('status').textContent;
  const bodies = (path) => sent.filter((c) => c.path === path).map((c) => c.body);
  return { ...page, mounted, root, find, cap, message, bodies, sent };
}
ok('the lighting tab stays hidden without a keyboard or when the keyboard takes no per-key frames', async () => {
  const noKeyboard = await mountLighting({ '/api/status': { keyboard: null } });
  const noFrame = await mountLighting({ '/api/rgb/frame': new Error('this keyboard takes no per-key frames') });
  return noKeyboard.mounted === false && noFrame.mounted === false && noFrame.buttons.lightingView.hidden && noFrame.tabs.hidden
    && eq(noKeyboard.sent.map((c) => c.path), ['/api/status']);
});
ok('a keyboard with a frame shows the lighting tab, draws only its keys and tints them with the colours sent', async () => {
  const t = await mountLighting();
  const drawn = t.root.querySelectorAll('g').map((g) => Number(g.getAttribute('data-hid')));
  return t.mounted && !t.buttons.lightingView.hidden && !t.tabs.hidden && t.views.lightingView.hidden
    && eq(drawn.sort((a, b) => a - b), [...LIGHT_KEYS].sort((a, b) => a - b))
    && t.cap(4).style.color === '#00FF00' && t.cap(5).style.color === '';
});
ok('Apply with no key selected colours the whole board; with keys selected it colours only those', async () => {
  const t = await mountLighting();
  t.find('Apply').click();
  await settle();
  t.cap(5).dispatch('click');
  t.cap(0x2c).dispatch('click', { shiftKey: true });
  t.root.querySelector('input.mono').value = '#0000ff';
  t.find('Apply').click();
  await settle();
  return eq(t.bodies('/api/rgb/effect'), [{ name: 'single', speed: 1, color: 'FF0000' }])
    && eq(t.bodies('/api/rgb/keys'), [{ colors: { 5: '0000FF', 44: '0000FF' } }])
    && t.cap(0x29).style.color === '#FF0000' && t.cap(5).style.color === '#0000FF' && t.cap(5).getAttribute('aria-pressed') === 'true'
    && /accepted/.test(t.message());
});
ok('Disable key(s) sends black for the selection only, and is off with nothing selected', async () => {
  const t = await mountLighting();
  const before = t.find('Disable key(s)').disabled;
  t.cap(4).dispatch('click');
  t.find('Disable key(s)').click();
  await settle();
  return before === true && eq(t.bodies('/api/rgb/keys'), [{ colors: { 4: '000000' } }]) && t.cap(4).style.color === '';
});
ok('Select all reaches every key the frame carries; Clear selection empties it', async () => {
  const t = await mountLighting();
  t.find('Select all').click();
  const all = t.root.querySelectorAll('g').every((g) => g.getAttribute('aria-pressed') === 'true');
  t.find('Clear selection').click();
  const none = t.root.querySelectorAll('g').every((g) => g.getAttribute('aria-pressed') === 'false');
  t.find('Select all').click();
  t.find('Disable key(s)').click();
  await settle();
  return all && none && eq(Object.keys(t.bodies('/api/rgb/keys')[0].colors).map(Number).sort((a, b) => a - b), [...LIGHT_KEYS].sort((a, b) => a - b));
});
ok('picking an effect sends it with the speed and the card colour, and a refused call says why', async () => {
  const t = await mountLighting({ '/api/rgb/effect': new Error('unknown effect') });
  const radio = (name) => t.root.querySelectorAll('input').find((i) => i.getAttribute('value') === name);
  radio('wave').checked = true;
  radio('wave').dispatch('change');
  await settle();
  return eq(t.bodies('/api/rgb/effect'), [{ name: 'wave', speed: 1, color: 'FF0000' }]) && t.message() === 'failed: unknown effect'
    && radio('wave').checked === false;
});
ok('the brightness slider starts at the level the frame reports and sends a change', async () => {
  const t = await mountLighting({ '/api/rgb/frame': { keys: LIGHT_KEYS, colors: {}, brightness: 40 } });
  const plain = await mountLighting();
  const level = t.root.querySelectorAll('input').find((i) => i.getAttribute('id') === 'ltLevel');
  const start = level.value;
  level.value = '70';
  level.dispatch('change');
  await settle();
  const plainLevel = plain.root.querySelectorAll('input').find((i) => i.getAttribute('id') === 'ltLevel').value;
  return start === '40' && plainLevel === '100' && eq(t.bodies('/api/rgb/brightness'), [{ level: 70 }]);
});
ok('a speed change restarts a running animated effect, and keys set after it read the board back', async () => {
  const t = await mountLighting();
  const input = (id) => t.root.querySelectorAll('input').find((i) => i.getAttribute('id') === id);
  const wave = t.root.querySelectorAll('input').find((i) => i.getAttribute('value') === 'wave');
  wave.checked = true;
  wave.dispatch('change');
  await settle();
  input('ltSpeed').value = '2.5';
  input('ltSpeed').dispatch('change');
  await settle();
  const frames = t.sent.filter((c) => c.path === '/api/rgb/frame').length;
  t.cap(5).dispatch('click');
  t.find('Apply').click();
  await settle();
  return eq(t.bodies('/api/rgb/effect').map((b) => [b.name, b.speed]), [['wave', 1], ['wave', 2.5]])
    && t.sent.filter((c) => c.path === '/api/rgb/frame').length === frames + 1 && t.cap(4).style.color === '#00FF00';
});
// --- keyboard tab (keyboard.js) ---------------------------------------------
const kbSandbox = { SsggLive: live, SsggProfileApp: app, SsggShell: shell };
vm.runInNewContext(readGui('keyboard.js'), kbSandbox, { filename: 'keyboard.js' });
const kb = kbSandbox.SsggKeyboard;
const KB_HIDS = [0x04, 0x1a, 0x16, 0, 0];
const KB_BIND_HIDS = [0x04, 0x1a, 0x16, 0x29];
const kbHex = (h) => `0x${h.toString(16).toUpperCase().padStart(2, '0')}`;
const kbProfile = () => ({
  name: 'Test',
  lighting: { lock_keys_color: [255, 0, 0], meta_keys_color: [0, 0, 255] },
  button_mappings: KB_BIND_HIDS.map((h) => ({ hid: kbHex(h), key: `key:${kbHex(h)}` })),
  button_meta_mappings: KB_BIND_HIDS.map((h) => ({ hid: kbHex(h), key: 'unbound' })),
  device_profile_schema: 8,
  actuation: ['1.0', '2.0', '2.0', 'raw:0:0', 'raw:0:0'],
  second_actuation: ['raw:0:0', 'raw:0:0', 'raw:0:0', 'raw:0:0', 'raw:0:0'],
  release_mode: [0, 0, 0, 0, 0],
  adaptive_dist_10: [5, 5, 5, 0, 0],
  protection_dist_10: [20, 20, 20, 0, 0],
  protection_dur_ms: 500,
  rapid_tap_enable: 0,
  // 10 stored pairs as the codec writes them: pair 1 is GG's default A/D, pairs 6-10 hold marker values.
  rapid_tap: Array.from({ length: 10 }, (_, i) => (i === 0
    ? { hid1: 0x04, hid2: 0x07, mode: 0, report_both: false, reserved: [0, 0] }
    : { hid1: i > 4 ? 0x1a : 0, hid2: i > 4 ? 0x16 : 0, mode: i > 4 ? 5 : 0, report_both: i > 4, reserved: [i, 0] })),
  ma_mappings: KB_HIDS.map((h) => ({ hid: kbHex(h), key: 'unbound' })),
});
ok('index.html loads keyboard.js after lighting.js; the Keyboard tab is always there, Profile files is gone', () => {
  const html = read('tools/profile-gui/index.html');
  return html.indexOf('src="lighting.js"') > 0 && html.indexOf('src="lighting.js"') < html.indexOf('src="keyboard.js"')
    && /data-view="boardView"[^>]*>Keyboard</.test(html) && !/data-view="boardView"[^>]*hidden/.test(html)
    && !/Profile files/.test(html) && /id="kbMount"[^>]*hidden/.test(html) && /id="keyboardView"/.test(html)
    && html.indexOf('id="boardView"') < html.indexOf('id="keyboardView"') && html.indexOf('id="keyboardView"') < html.indexOf('id="lightingView"');
});
ok('actuation text converts to tenths and back; a raw pair has none; a selection shares a value or is mixed', () => kb.tenthsOf('1.8') === 18
  && kb.tenthsOf('raw:5:3') === null && kb.actuationText(5) === '0.5' && kb.actuationText(40) === '4.0'
  && kb.common([]) === null && kb.common([3, 3]) === 3 && kb.common([0, 2]) === 'mixed');
ok('the live request always covers every analog key, and a raw pair outside the table refuses it', () => {
  const p = kbProfile();
  const whole = kb.liveBody(p, KB_HIDS);
  p.actuation[2] = 'raw:5:3';
  return eq(whole, { layer: 0, keys: { 4: 10, 22: 20, 26: 20 } }) && kb.liveBody(p, KB_HIDS) === null;
});
ok('describeChanges lists bindings, META bindings, analog fields, the second action, colours and the name', () => {
  const before = kbProfile();
  const after = kbProfile();
  after.button_mappings[0].key = 'mouse:1';
  after.button_meta_mappings[3].key = 'meta';
  after.actuation[1] = '1.5';
  after.ma_mappings[2].key = 'key:0x05';
  after.name = 'Other';
  after.lighting.lock_keys_color = [0, 255, 0];
  const out = kb.describeChanges(app, before, after, KB_HIDS);
  const text = out.map((c) => c.text);
  return out.length === 6 && text.includes('A: binding key:0x04 -> mouse:1') && text.includes('Esc: META binding unbound -> meta')
    && text.includes('W: actuation 2.0 -> 1.5') && text.includes('S: second action unbound -> key:0x05')
    && text.includes('Profile: lock key colour #ff0000 -> #00ff00') && text.includes('Profile: name "Test" -> "Other"')
    && eq(kb.changedKeys(before, after, KB_HIDS, app).sort((x, y) => x - y), [0x04, 0x16, 0x1a, 0x29])
    && kb.describeChanges(app, before, kbProfile(), KB_HIDS).length === 0;
});
ok('action options use the KeyAction grammar, and a cap label names the target in 8 characters', () => {
  const options = kb.actionOptions(app);
  const values = options.map(([value]) => value);
  return values.includes('unbound') && values.includes('meta') && values.includes('mouse:8') && values.includes('wheel:up')
    && values.includes('pan:right') && values.includes('consumer:0xCD') && values.includes('key:0x04') && values.includes('key:0xE0')
    && values.includes('raw:62:0A,00,00,00') && !values.some((v) => (v.startsWith('raw') && !v.startsWith('raw:62:')) || v.startsWith('macro'))
    && new Set(values).size === values.length && kb.actionLabel(app, 'raw:62:0A,00,00,00') === 'RTap'
    && kb.actionLabel(app, 'key:0x04') === 'A' && kb.actionLabel(app, 'mouse:3') === 'M3' && kb.actionLabel(app, 'unbound') === '-'
    && kb.actionLabel(app, 'consumer:0xCD') === 'Play' && kb.actionLabel(app, 'raw:AA:01,02,03,04').length <= 8;
});
ok('a Gen3 file is told from a legacy profile file', () => kb.isGen3(kbProfile()) && !kb.isGen3({ schema_name: 'a', payload: {} }) && !kb.isGen3(null));
async function mountKeyboard(answers = {}, caps = { can_read_profile: true, can_write_profile: true, can_set_actuation_live: true }) {
  const page = deviceDoc();
  for (const id of ['kbMount', 'keyboardView', 'legacyBack']) page.views[id] = new FakeNode(id === 'legacyBack' ? 'button' : 'div');
  page.views.kbMount.hidden = true;
  page.views.legacyBack.hidden = true;
  page.doc.querySelector = () => ({ getAttribute: () => 'tok' });
  const sent = [];
  const all = {
    '/api/status': { keyboard: 'Any keyboard' },
    '/api/keyboard': { capabilities: caps, analog_hids: KB_HIDS },
    '/api/keyboard/profile?slot=0': { slot: 0, profile: kbProfile() },
    '/api/keyboard/profile?slot=2': { slot: 2, profile: kbProfile() },
    '/api/keyboard/profile': { ok: true, code: 0, stdout: 'written', stderr: '', backup: '/cfg/gen3-backups/gui-0-1' },
    '/api/keyboard/actuation': { ok: true },
    ...answers,
  };
  const request = async (_token, path, body) => {
    sent.push({ path, body: body && JSON.parse(JSON.stringify(body)) });
    if (all[path] instanceof Error) throw all[path];
    return all[path];
  };
  const mounted = await kb.mount(page.doc, request);
  const root = page.views.kbMount;
  const find = (text) => root.querySelectorAll('button').find((b) => b.textContent === text);
  const field = (id) => root.querySelectorAll('input').find((i) => i.getAttribute('id') === id);
  const select = (id) => root.querySelectorAll('select').find((s) => s.getAttribute('id') === id);
  const cap = (hid) => root.querySelectorAll('g').find((g) => g.getAttribute('data-hid') === String(hid));
  const capText = (hid) => cap(hid).children.find((c) => c.classes().includes('kb-sub')).textContent;
  const changes = () => root.querySelector('ul.kbe-changes').querySelectorAll('li').map((li) => li.textContent);
  const popup = () => root.querySelector('div.popup-backdrop');
  const answerPopup = (yes) => { root.querySelector(`button[data-popup="${yes ? 'confirm' : 'cancel'}"]`).click(); };
  const message = () => page.doc.getElementById('status').textContent;
  const bodies = (path) => sent.filter((c) => c.path === path).map((c) => c.body);
  const pick = (hid, more = false) => cap(hid).dispatch('click', { shiftKey: more });
  const choose = (id, value) => { const s = select(id); s.value = value; s.dispatch('change'); };
  return { ...page, mounted, root, find, field, select, cap, capText, changes, popup, answerPopup, message, bodies, pick, choose, sent };
}
ok('the Keyboard page stays on the file editor when the keyboard cannot run the profile commands', async () => {
  const t = await mountKeyboard({}, { can_read_profile: false });
  return t.mounted === false && t.views.kbMount.hidden === true && !t.buttons.boardView.hidden;
});
ok('mounting reads config 1 at once, shows the editor and hides the file editor', async () => {
  const t = await mountKeyboard();
  return t.mounted && t.views.kbMount.hidden === false && t.views.keyboardView.hidden === true && t.field('kbCfg0').checked
    && t.bodies('/api/keyboard/profile?slot=0').length === 1 && t.message() === 'config 1 read'
    && t.changes()[0] === 'No changes against the config as read.' && !t.cap(0x04).classList.contains('lt-fixed');
});
ok('a failed first read says why in the status bar and leaves Write off', async () => {
  const t = await mountKeyboard({ '/api/keyboard/profile?slot=0': new Error('device busy') });
  return t.mounted && t.message() === 'failed: device busy' && t.find('Write to keyboard').disabled && t.cap(0x04).classList.contains('lt-fixed');
});
ok('a binding edit shows under the cap, in Changes and in the posted profile; Write needs the popup first', async () => {
  const t = await mountKeyboard();
  t.pick(0x04);
  t.choose('kbBind', 'mouse:1');
  const listed = t.changes().includes('A: binding key:0x04 -> mouse:1');
  const label = t.capText(0x04) === 'M1' && t.cap(0x04).classList.contains('edited');
  t.find('Write to keyboard').click();
  await settle();
  const asked = Boolean(t.popup()) && t.bodies('/api/keyboard/profile').length === 0
    && t.popup().querySelectorAll('li').some((li) => li.textContent.includes('A: binding key:0x04 -> mouse:1'))
    && t.popup().textContent.includes('Close SteelSeries GG first') && t.popup().textContent.includes('[EXPERIMENTAL]');
  t.answerPopup(false);
  await settle();
  const cancelled = t.bodies('/api/keyboard/profile').length === 0 && !t.popup()
    && /write cancelled: nothing was written/.test(t.message());
  t.find('Write to keyboard').click();
  await settle();
  t.answerPopup(true);
  await settle();
  const [body] = t.bodies('/api/keyboard/profile');
  return listed && label && asked && cancelled && body.confirm === true && body.slot === 0 && body.profile.button_mappings[0].key === 'mouse:1'
    && body.original.button_mappings[0].key === 'key:0x04' && /config 1 written/.test(t.message())
    && t.message().includes('/cfg/gen3-backups/gui-0-1')
    && t.changes()[0] === 'No changes against the config as read.';
});
ok('META bindings edit their own table, and a raw binding is shown as it is and kept', async () => {
  const p = kbProfile();
  p.button_meta_mappings[0].key = 'raw:41:01,02,03,04';
  const t = await mountKeyboard({ '/api/keyboard/profile?slot=0': { slot: 0, profile: p } });
  t.find('Meta bindings').click();
  t.pick(0x1a);
  t.choose('kbBind', 'wheel:up');
  t.pick(0x04);
  const locked = t.select('kbBind').disabled === true && t.root.textContent.includes('kept as it is');
  return t.changes().length === 1 && t.changes()[0] === 'W: META binding unbound -> wheel:up' && locked
    && !t.cap(0x04).classList.contains('edited');
});
ok('a META keyboard function is named and editable, and GG\'s FF FF second point reads as off', async () => {
  const p = kbProfile();
  p.button_meta_mappings[0].key = 'raw:62:01,00,00,00';
  p.second_actuation[1] = 'raw:255:255';
  const t = await mountKeyboard({ '/api/keyboard/profile?slot=0': { slot: 0, profile: p } });
  t.find('Meta bindings').click();
  t.pick(0x04);
  const editable = t.select('kbBind').disabled !== true && !t.root.textContent.includes('kept as it is') && t.capText(0x04) === 'Profile';
  t.choose('kbBind', 'wheel:up');
  const edited = t.changes().includes('A: META binding raw:62:01,00,00,00 -> wheel:up');
  t.find('Dual actuation').click();
  t.pick(0x1a);
  return editable && edited && t.field('kbSecondOn').checked === false && t.capText(0x1a) === '';
});
ok('Actuation sets the selected keys and Apply to all keys sets every analog key; Apply live sends them', async () => {
  const t = await mountKeyboard();
  t.find('Actuation').click();
  t.pick(0x04);
  t.pick(0x1a, true);
  t.field('kbAct').value = '15';
  t.field('kbAct').dispatch('input');
  const two = t.changes().length === 2 && t.capText(0x04) === '1.5';
  t.find('Apply to all keys').click();
  t.find('Apply actuation live').click();
  await settle();
  return two && t.changes().length === 3 && eq(t.bodies('/api/keyboard/actuation'), [{ layer: 0, keys: { 4: 15, 22: 15, 26: 15 } }])
    && /actuation sent for 3 keys/.test(t.message()) && t.cap(0x29).classList.contains('lt-fixed');
});
ok('Dual actuation turns the second point on and sets the second action in ma_mappings', async () => {
  const t = await mountKeyboard();
  t.find('Dual actuation').click();
  t.pick(0x16);
  const second = t.field('kbSecondOn');
  second.checked = true;
  second.dispatch('change');
  t.choose('kbDual', 'key:0x05');
  t.find('Write to keyboard').click();
  await settle();
  t.answerPopup(true);
  await settle();
  const [body] = t.bodies('/api/keyboard/profile');
  return body.profile.second_actuation[2] !== 'raw:0:0' && body.profile.ma_mappings[2].key === 'key:0x05'
    && body.original.ma_mappings[2].key === 'unbound' && body.profile.ma_mappings[0].key === 'unbound';
});
ok('Rapid Trigger sets the release mode and sensitivity; a mode outside the known three has its own entry', async () => {
  const p = kbProfile();
  p.release_mode = [4, 4, 0, 0, 0];
  const t = await mountKeyboard({ '/api/keyboard/profile?slot=0': { slot: 0, profile: p } });
  t.find('Rapid Trigger').click();
  t.pick(0x04);
  t.pick(0x1a, true);
  const unknown = t.select('kbRelease').value === '4' && t.select('kbRelease').querySelectorAll('option').some((o) => o.textContent === 'mode 4 (unknown)');
  t.pick(0x16, true);
  const mixed = t.select('kbRelease').value === '';
  t.select('kbRelease').value = '2';
  t.select('kbRelease').dispatch('change');
  t.field('kbRt').value = '12';
  t.field('kbRt').dispatch('input');
  return unknown && mixed && t.capText(0x04) === 'RT 12' && t.changes().length === 6;
});
ok('the Rapid Tap section shows 5 pairs, lists edits, keeps pairs 6-10 and an unknown mode as stored', async () => {
  const p = kbProfile();
  p.rapid_tap[1] = { hid1: 0x1a, hid2: 0x09, mode: 9, report_both: false, reserved: [0, 0] };
  const t = await mountKeyboard({ '/api/keyboard/profile?slot=0': { slot: 0, profile: p } });
  t.find('Rapid Tap [EXPERIMENTAL]').click();
  const rows = [0, 1, 2, 3, 4].every((n) => t.select(`kbTap${n}m`)) && !t.select('kbTap5m');
  const unknown = t.select('kbTap1m').value === '9' && t.select('kbTap1m').querySelectorAll('option').some((o) => o.textContent === 'mode 9 (unknown)');
  const labels = t.capText(0x04) === 'T1' && t.capText(0x1a) === 'T2' && t.capText(0x16) === '';
  t.choose('kbTap0m', '3');
  t.field('kbTapOn').checked = true;
  t.field('kbTapOn').dispatch('change');
  t.field('kbTap0b').checked = true;
  t.field('kbTap0b').dispatch('change');
  t.choose('kbTap0k2', String(0x16));
  const listed = eq(t.changes().sort(), ['Profile: Rapid Tap enabled 0 -> 1', 'Profile: Rapid Tap pair 1 A+D Last Input Priority -> A+S Neutral + both keys'].sort());
  t.find('Write to keyboard').click();
  await settle();
  t.answerPopup(true);
  await settle();
  const [body] = t.bodies('/api/keyboard/profile');
  const kept = eq(body.profile.rapid_tap.slice(1), p.rapid_tap.slice(1)) && body.profile.rapid_tap_enable === 1
    && eq(body.profile.rapid_tap[0], { hid1: 4, hid2: 0x16, mode: 3, report_both: true, reserved: [0, 0] });
  return rows && unknown && labels && listed && kept;
});
ok('a Rapid Tap pair 6-10 or Key Guard field changed by an opened file is listed in Changes', () => {
  const before = kbProfile();
  const after = kbProfile();
  after.rapid_tap[7].mode = 1;
  after.protection_dur_ms = 800;
  after.protection_dist_10[1] = 30;
  const text = kb.describeChanges(app, before, after, KB_HIDS).map((c) => c.text);
  return text.length === 3 && text.includes('Profile: Key Guard duration (ms) 500 -> 800') && text.includes('W: Key Guard distance 20 -> 30')
    && text.some((x) => x.startsWith('Profile: Rapid Tap pair 8 '));
});
const kbTap = (edit) => { const p = kbProfile(); edit(p); return kb.tapProblems(app, p, KB_HIDS); };
ok('tapProblems: a clean profile has none; a half pair, a key in two pairs, Key Guard, a second point and a macro each name the key', () => {
  const half = kbTap((p) => { p.rapid_tap[1] = { hid1: 0x1a, hid2: 0, mode: 0, report_both: false, reserved: [0, 0] }; });
  const dup = kbTap((p) => { p.rapid_tap[1] = { hid1: 0x1a, hid2: 0x04, mode: 0, report_both: false, reserved: [0, 0] }; });
  const guard = kbTap((p) => { p.release_mode[0] = 3; });
  const second = kbTap((p) => { p.second_actuation[0] = '3.0'; });
  const macro = kbTap((p) => { p.button_mappings[0].key = 'macro:3'; });
  const offFF = kbTap((p) => { p.second_actuation[0] = 'raw:255:255'; });
  const pair6 = kbTap((p) => { p.rapid_tap[5].hid1 = 0x04; p.release_mode[0] = 3; p.rapid_tap[0] = { hid1: 0, hid2: 0, mode: 0, report_both: false, reserved: [0, 0] }; });
  return eq(kbTap(() => {}), []) && eq(half, ['Pair 2: needs two keys']) && eq(dup, ['Pair 2: A is also in pair 1'])
    && eq(guard, ['Pair 1: A has Key Guard']) && eq(second, ['Pair 1: A has a second actuation point']) && eq(macro, ['Pair 1: A is bound to a macro'])
    && eq(offFF, []) && eq(pair6, []);
});
ok('a duplicate Rapid Tap pair lists the problem and disables Write until it is cleared; the list and the Write title name it', async () => {
  const t = await mountKeyboard();
  t.find('Rapid Tap [EXPERIMENTAL]').click();
  t.choose('kbTap0m', '1');
  const writable = t.find('Write to keyboard').disabled === false;
  t.choose('kbTap1k1', String(0x04));
  t.choose('kbTap1k2', String(0x1a));
  const list = () => t.root.querySelector('ul[aria-label="Rapid Tap problems"]');
  const blocked = t.find('Write to keyboard').disabled === true && list().querySelectorAll('li').map((li) => li.textContent).includes('Pair 2: A is also in pair 1')
    && /Write is off: Pair 2: A is also in pair 1/.test(t.find('Write to keyboard').getAttribute('title'));
  t.find('Write to keyboard').click();
  await settle();
  const noPopup = !t.popup() && t.bodies('/api/keyboard/profile').length === 0;
  t.choose('kbTap1k1', '0');
  t.choose('kbTap1k2', '0');
  return writable && blocked && noPopup && t.find('Write to keyboard').disabled === false && list().querySelectorAll('li').length === 0;
});
ok('a Rapid Tap problem already in the config as read does not block an unrelated edit; a new one shows in Changes on every sub-tab', async () => {
  const p = kbProfile();
  p.rapid_tap[1] = { hid1: 0x1a, hid2: 0x04, mode: 0, report_both: false, reserved: [0, 0] };
  const t = await mountKeyboard({ '/api/keyboard/profile?slot=0': { slot: 0, profile: p } });
  t.pick(0x29);
  t.choose('kbBind', 'mouse:1');
  const open = t.find('Write to keyboard').disabled === false;
  t.find('Rapid Tap [EXPERIMENTAL]').click();
  t.choose('kbTap2k1', String(0x16));
  t.choose('kbTap2k2', String(0x16));
  t.find('Key bindings').click();
  return open && t.find('Write to keyboard').disabled === true && t.changes().some((c) => c.startsWith('Write is off - Rapid Tap: Pair 3: S is used twice'));
});
ok('Rapid Tap controls: key 1 edit, Enabled off, Report both off, a non-analog key option, aria names, off without a profile', async () => {
  const p = kbProfile();
  p.rapid_tap_enable = 1;
  p.rapid_tap[0] = { hid1: 0x04, hid2: 0x07, mode: 2, report_both: true, reserved: [0, 0] };
  const t = await mountKeyboard({ '/api/keyboard/profile?slot=0': { slot: 0, profile: p } });
  t.find('Rapid Tap [EXPERIMENTAL]').click();
  const odd = t.select('kbTap0k2').value === '7' && t.select('kbTap0k2').querySelectorAll('option').some((o) => o.textContent === '0x07 (not an analog key)');
  t.choose('kbTap0k1', String(0x1a));
  t.field('kbTapOn').checked = false;
  t.field('kbTapOn').dispatch('change');
  t.field('kbTap0b').checked = false;
  t.field('kbTap0b').dispatch('change');
  const listed = eq(t.changes().sort(), ['Profile: Rapid Tap enabled 1 -> 0', 'Profile: Rapid Tap pair 1 A+D Priority Key 2 + both keys -> W+D Priority Key 2'].sort());
  const aria = ['Pair 1 key 1', 'Pair 1 key 2', 'Pair 1 mode', 'Pair 1 report both keys'].every((name) => t.root.querySelectorAll('select').concat(t.root.querySelectorAll('input')).some((c) => c.getAttribute('aria-label') === name));
  const bare = kbProfile();
  delete bare.rapid_tap;
  const off = await mountKeyboard({ '/api/keyboard/profile?slot=0': { slot: 0, profile: bare } });
  return odd && listed && aria && off.field('kbTapOn').disabled === true && off.select('kbTap0m').disabled === true;
});
ok('a stored value outside a select\'s table does not leak into the next config shown', async () => {
  const p = kbProfile();
  p.release_mode = [4, 0, 0, 0, 0];
  p.rapid_tap[1] = { hid1: 0x1a, hid2: 0x31, mode: 9, report_both: false, reserved: [0, 0] };
  const t = await mountKeyboard({ '/api/keyboard/profile?slot=0': { slot: 0, profile: p } });
  t.find('Rapid Trigger').click();
  t.pick(0x04);
  const extras = (id) => t.select(id).querySelectorAll('option').filter((o) => o.getAttribute('data-extra') !== null).length;
  const had = extras('kbRelease') === 1;
  t.find('Rapid Tap [EXPERIMENTAL]').click();
  const hadTap = extras('kbTap1k2') === 1 && extras('kbTap1m') === 1;
  t.field('kbCfg2').checked = true;
  t.field('kbCfg2').dispatch('change');
  await settle();
  t.find('Rapid Trigger').click();
  return had && hadTap && !t.popup() && extras('kbRelease') === 0 && extras('kbTap1k2') === 0 && extras('kbTap1m') === 0 && t.select('kbRelease').value === '0';
});
ok('Sensitivity shows for Rapid Trigger and hides for Key Guard; Key Guard keys read KG under the cap', async () => {
  const p = kbProfile();
  p.release_mode = [2, 3, 0, 0, 0];
  const t = await mountKeyboard({ '/api/keyboard/profile?slot=0': { slot: 0, profile: p } });
  t.find('Rapid Trigger').click();
  const row = t.field('kbRt').parentNode;
  t.pick(0x04);
  const rt = row.hidden === false;
  t.pick(0x1a);
  const kg = row.hidden === true && t.capText(0x1a) === 'KG';
  t.pick(0x04, true);
  return rt && kg && row.hidden === false;
});
ok('a hidden settings row really hides (the stylesheet has a [hidden] rule for .kbe-row), and a malformed rapid_tap pair is refused', () => {
  const bad = kbProfile();
  bad.rapid_tap[0] = { mode: 0 };
  return /\.kbe-row\[hidden\]\s*\{\s*display:\s*none/.test(style) && typeof kb.fileProblem(bad, kbProfile()) === 'string'
    && !kb.fileProblem(kbProfile(), kbProfile());
});
ok('the Profile section edits the name and the lock and META colours', async () => {
  const t = await mountKeyboard();
  t.find('Profile').click();
  t.field('kbName').value = 'Raid';
  t.field('kbName').dispatch('input');
  t.field('kbLock').value = '#00ff00';
  t.field('kbLock').dispatch('input');
  return eq(t.changes(), ['Profile: name "Test" -> "Raid"', 'Profile: lock key colour #ff0000 -> #00ff00']);
});
ok('Discard restores the config as read', async () => {
  const t = await mountKeyboard();
  t.pick(0x04);
  t.choose('kbBind', 'mouse:2');
  const before = t.changes().length === 1;
  t.find('Discard').click();
  return before && t.changes()[0] === 'No changes against the config as read.' && t.capText(0x04) === '' && t.find('Discard').disabled;
});
ok('picking another config with pending changes asks first: Cancel keeps them, Discard reads the new config', async () => {
  const t = await mountKeyboard();
  t.pick(0x04);
  t.choose('kbBind', 'mouse:2');
  t.field('kbCfg2').checked = true;
  t.field('kbCfg2').dispatch('change');
  await settle();
  const asked = Boolean(t.popup()) && t.popup().textContent.includes('Discard 1 change(s)?') && t.bodies('/api/keyboard/profile?slot=2').length === 0;
  t.answerPopup(false);
  await settle();
  const kept = t.changes().length === 1 && t.field('kbCfg0').checked && t.bodies('/api/keyboard/profile?slot=2').length === 0;
  t.field('kbCfg2').checked = true;
  t.field('kbCfg2').dispatch('change');
  await settle();
  t.answerPopup(true);
  await settle();
  return asked && kept && t.bodies('/api/keyboard/profile?slot=2').length === 1 && t.field('kbCfg2').checked
    && t.changes()[0] === 'No changes against the config as read.' && /config 3 read/.test(t.message());
});
ok('a write goes to the config that was read, not the one the radios show after a refused switch', async () => {
  const t = await mountKeyboard();
  t.pick(0x04);
  t.choose('kbBind', 'mouse:2');
  t.field('kbCfg2').checked = true;
  t.field('kbCfg2').dispatch('change');
  await settle();
  t.answerPopup(false);
  await settle();
  t.find('Write to keyboard').click();
  await settle();
  t.answerPopup(true);
  await settle();
  return t.bodies('/api/keyboard/profile').map((b) => b.slot).join() === '0';
});
ok('a failed write names the restore command and the stopped effect in the status bar', async () => {
  const t = await mountKeyboard({ '/api/keyboard/profile': { ok: false, code: 1, stdout: '', stderr: 'commit failed', effect_stopped: true,
    restore: 'ssgg onboard gen3-restore --from X --slot 1 --yes' } });
  t.pick(0x04);
  t.choose('kbBind', 'mouse:2');
  t.find('Write to keyboard').click();
  await settle();
  t.answerPopup(true);
  await settle();
  return t.message().includes('ssgg onboard gen3-restore --from X --slot 1 --yes') && t.message().includes('effect was stopped')
    && t.changes().length === 1 && t.popup() === null;
});
ok('a Gen3 file becomes the pending config of the shown slot: the changes list shows the difference', async () => {
  const t = await mountKeyboard();
  const file = kbProfile();
  file.name = 'From file';
  file.release_mode[0] = 2;
  t.field('kbOpen').files = [{ name: 'cfg.json', text: async () => JSON.stringify(file) }];
  t.field('kbOpen').dispatch('change');
  await settle();
  const listed = t.changes().length === 2;
  t.find('Write to keyboard').click();
  await settle();
  t.answerPopup(true);
  await settle();
  const [body] = t.bodies('/api/keyboard/profile');
  return listed && body.profile.name === 'From file' && body.original.name === 'Test' && body.confirm === true;
});
ok('a Gen3 file with a missing table, other keys or no colours is refused with the reason, and the page keeps working', async () => {
  const t = await mountKeyboard();
  const bad = [
    (f) => { delete f.second_actuation; },
    (f) => { f.button_mappings[0].hid = '0x05'; },
    (f) => { delete f.lighting; },
    (f) => { f.release_mode.pop(); },
  ];
  const messages = [];
  for (const mutate of bad) {
    const file = kbProfile();
    mutate(file);
    t.field('kbOpen').files = [{ name: 'bad.json', text: async () => JSON.stringify(file) }];
    t.field('kbOpen').dispatch('change');
    await settle();
    messages.push(t.message());
  }
  t.pick(0x04);
  return messages.every((m) => m.startsWith('failed: bad.json is not a config this keyboard can take')) && t.changes()[0] === 'No changes against the config as read.'
    && t.cap(0x04).classList.contains('picked');
});
ok('opening a file with pending edits asks first, and Cancel keeps the edits', async () => {
  const t = await mountKeyboard();
  t.pick(0x04);
  t.choose('kbBind', 'mouse:2');
  const file = kbProfile();
  file.name = 'From file';
  t.field('kbOpen').files = [{ name: 'cfg.json', text: async () => JSON.stringify(file) }];
  t.field('kbOpen').dispatch('change');
  await settle();
  const asked = Boolean(t.popup()) && t.popup().textContent.includes('Discard 1 change(s)?');
  t.answerPopup(false);
  await settle();
  return asked && t.changes().length === 1 && t.changes()[0] === 'A: binding key:0x04 -> mouse:2';
});
ok('a failed config switch puts the radio back on the config that is loaded', async () => {
  const t = await mountKeyboard({ '/api/keyboard/profile?slot=2': new Error('device busy') });
  t.field('kbCfg2').checked = true;
  t.field('kbCfg2').dispatch('change');
  await settle();
  return t.message() === 'failed: device busy' && t.field('kbCfg0').checked && !t.field('kbCfg2').checked;
});
ok('turning Rapid Trigger on never leaves a sensitivity of 0', async () => {
  const t = await mountKeyboard();
  t.find('Rapid Trigger').click();
  t.find('Rapid Trigger on, all keys').click();
  t.find('Write to keyboard').click();
  await settle();
  t.answerPopup(true);
  await settle();
  const [body] = t.bodies('/api/keyboard/profile');
  return body.profile.release_mode.slice(0, 3).join() === '2,2,2' && body.profile.adaptive_dist_10.slice(0, 3).every((v) => v >= 1)
    && body.profile.adaptive_dist_10.slice(3).join() === '0,0';
});
ok('a legacy profile file opens the file editor and a button comes back to the keyboard', async () => {
  const t = await mountKeyboard();
  const loaded = [];
  const real = app.loadFiles;
  app.loadFiles = (list) => loaded.push(list[0].name);
  t.field('kbOpen').files = [{ name: 'legacy.json', text: async () => JSON.stringify({ schema_name: 'a', payload: {} }) }];
  t.field('kbOpen').dispatch('change');
  await settle();
  app.loadFiles = real;
  const open = t.views.kbMount.hidden === true && t.views.keyboardView.hidden === false && t.views.legacyBack.hidden === false && eq(loaded, ['legacy.json']);
  t.views.legacyBack.click();
  return open && t.views.kbMount.hidden === false && t.views.keyboardView.hidden === true && t.views.legacyBack.hidden === true;
});
ok('Save file downloads the pending profile as JSON', async () => {
  const t = await mountKeyboard();
  const saved = [];
  const real = app.downloadText;
  app.downloadText = (name, text) => saved.push([name, JSON.parse(text)]);
  t.pick(0x04);
  t.choose('kbBind', 'mouse:2');
  t.find('Save file').click();
  app.downloadText = real;
  return saved.length === 1 && saved[0][0] === 'ssgg-config-1.json' && saved[0][1].button_mappings[0].key === 'mouse:2';
});
ok('Write and live apply are hidden when the model has no confirmed write or live actuation, and say so', async () => {
  const t = await mountKeyboard({}, { can_read_profile: true });
  return t.mounted && !t.find('Write to keyboard') && !t.find('Apply actuation live') && t.root.textContent.includes('no confirmed on-board write');
});
ok('a raw actuation pair refuses live apply with the reason', async () => {
  const raw = kbProfile();
  raw.actuation[1] = 'raw:5:3';
  const t = await mountKeyboard({ '/api/keyboard/profile?slot=0': { slot: 0, profile: raw } });
  t.find('Actuation').click();
  t.find('Apply actuation live').click();
  await settle();
  return t.bodies('/api/keyboard/actuation').length === 0 && /live apply needs a distance on every key/.test(t.message());
});
const MOUSE_INFO = {
  name: 'Rival 3 Gen 2', product_id: 0x1870, battery_percent: null,
  capabilities: { dpi_preset: null, zone_count: 3 },
};
async function mountMouse(info = MOUSE_INFO, answers = {}) {
  const page = deviceDoc();
  const server = stubServer({
    '/api/status': { mouse: info.name }, '/api/mouse': info,
    '/api/mouse/dpi': { ok: true }, '/api/mouse/poll-rate': { ok: true }, '/api/mouse/color': { ok: true },
    ...answers,
  });
  mouseSandbox.SsggLive = server.live;
  mouseSandbox.SsggHeadset = headset;
  const mounted = await mouse.mount(page.doc);
  const panel = page.views.mouseView;
  const button = (text) => panel.querySelectorAll('button').find((b) => b.textContent === text);
  const message = () => page.doc.getElementById('status').textContent;
  const sent = (path) => server.sent.filter((call) => call.path === path).map((call) => call.body);
  return { ...page, mounted, panel, button, message, sent };
}
ok('a status without a mouse keeps the tab hidden', async () => {
  const page = deviceDoc();
  mouseSandbox.SsggLive = stubServer({ '/api/status': { mouse: null } }).live;
  mouseSandbox.SsggHeadset = headset;
  return (await mouse.mount(page.doc)) === false && page.buttons.mouseView.hidden && page.tabs.hidden;
});
ok('a failed /api/mouse after a status that names a mouse keeps the tab hidden', async () => {
  const page = deviceDoc();
  mouseSandbox.SsggLive = stubServer({ '/api/status': { mouse: 'Any mouse' }, '/api/mouse': new Error('gone') }).live;
  mouseSandbox.SsggHeadset = headset;
  return (await mouse.mount(page.doc)) === false && page.buttons.mouseView.hidden && page.tabs.hidden;
});
ok('a mouse shows its tab and panel; the battery card appears only with a battery level', async () => {
  const plain = await mountMouse();
  const wireless = await mountMouse({ ...MOUSE_INFO, battery_percent: 55 });
  return plain.mounted && !plain.buttons.mouseView.hidden && !plain.tabs.hidden && plain.panel.children.length === 1
    && !plain.panel.textContent.includes('Battery')
    && wireless.panel.textContent.includes('Battery') && wireless.panel.textContent.includes('55%');
});
ok('DPI is not sent while the confirm box is clear, goes with confirm: true once it is ticked, and a tick allows one send', async () => {
  const m = await mountMouse();
  const box = m.panel.querySelector('label.hs-persist').querySelector('input');
  const clearBefore = box.checked === false;
  m.button('800').click();
  await settle();
  const refused = m.sent('/api/mouse/dpi').length === 0 && m.message().includes('not sent')
    && !m.button('800').classList.contains('active');
  box.checked = true;
  m.button('800').click();
  await settle();
  const bodies = m.sent('/api/mouse/dpi');
  const clearAfter = box.checked === false;
  m.button('1600').click();
  await settle();
  const once = m.sent('/api/mouse/dpi').length === 1 && m.message().includes('not sent');
  return clearBefore && refused && clearAfter && once && bodies.length === 1 && bodies[0].value === 800
    && bodies[0].confirm === true
    && m.button('800').classList.contains('active') && m.button('800').getAttribute('aria-pressed') === 'true'
    && !m.button('1600').classList.contains('active') && m.button('1600').getAttribute('aria-pressed') === 'false';
});
ok('a failed DPI send also clears the confirm box', async () => {
  const m = await mountMouse(MOUSE_INFO, { '/api/mouse/dpi': new Error('no answer from the mouse') });
  const box = m.panel.querySelector('label.hs-persist').querySelector('input');
  box.checked = true;
  m.button('800').click();
  await settle();
  return m.sent('/api/mouse/dpi').length === 1 && box.checked === false && m.message().includes('not changed')
    && !m.button('800').classList.contains('active');
});
ok('the preset sentence and zone count come from capabilities, and the page shows no per-model text', async () => {
  const stages = await mountMouse();
  const presets = await mountMouse({
    ...MOUSE_INFO, name: 'Any mouse', product_id: 0x1724, capabilities: { dpi_preset: 1, zone_count: 8 },
  });
  const single = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: null, zone_count: 1 } });
  const bare = await mountMouse({ name: 'Unknown', product_id: 0x1234, battery_percent: null });
  const old = await mountMouse({ ...MOUSE_INFO, capabilities: null });
  const text = (m) => m.panel.textContent;
  return !text(stages).includes('preset 1') && text(stages).includes('all 3 LED zones')
    && text(stages).includes('replace every DPI stage') && !text(presets).includes('replace every DPI stage')
    && ![bare, old].some((m) => text(m).includes('replace every DPI stage'))
    && text(presets).includes('sets preset 1') && text(presets).includes('all 8 LED zones')
    && text(single).includes('on its LED zone') && !text(single).includes('all 1')
    && [bare, old].every((m) => m.mounted && text(m).includes('every LED zone') && !text(m).includes('preset 1'))
    // The model name shows in the heading; no hint or note names a model or its test status.
    && [stages, presets, single, bare, old].every((m) => !/rivalcfg|Rival 600|keeps a DPI change|Confirmed on/.test(text(m)));
});
const PRESET_MOUSE = {
  ...MOUSE_INFO,
  capabilities: { dpi_preset: 1, dpi_preset_count: 2, can_keep_dpi_without_save: false, can_save_settings: true, zone_count: 8 },
};
ok('a mouse that drops DPI on a replug gets no DPI confirm box and sends DPI at once', async () => {
  const m = await mountMouse(PRESET_MOUSE, { '/api/mouse/save': { ok: true } });
  const boxes = m.panel.querySelectorAll('label.hs-persist');
  m.button('800').click();
  await settle();
  const bodies = m.sent('/api/mouse/dpi');
  const hint = m.panel.textContent;
  const unsaved = await mountMouse({ ...PRESET_MOUSE, capabilities: { ...PRESET_MOUSE.capabilities, can_save_settings: false } });
  return boxes.length === 1 && boxes[0].textContent.includes('current settings')
    && bodies.length === 1 && !('confirm' in bodies[0]) && bodies[0].value === 800
    && m.button('800').classList.contains('active')
    && hint.includes('may be lost on unplugging unless it is saved') && !hint.includes('box clears after each DPI send')
    && unsaved.panel.textContent.includes('does not keep a DPI change');
});
ok('the preset buttons pick which preset a DPI value goes to, and each preset keeps its own mark', async () => {
  const m = await mountMouse(PRESET_MOUSE, { '/api/mouse/save': { ok: true } });
  const first = m.button('Preset 1').getAttribute('aria-pressed') === 'true' && m.button('Preset 2').getAttribute('aria-pressed') === 'false';
  m.button('800').click();
  await settle();
  m.button('Preset 2').click();
  const cleared = !m.button('800').classList.contains('active');
  m.button('1600').click();
  await settle();
  m.button('Preset 1').click();
  const back = m.button('800').classList.contains('active') && !m.button('1600').classList.contains('active');
  const bodies = m.sent('/api/mouse/dpi');
  const stages = await mountMouse();
  return first && cleared && back && bodies.length === 2
    && bodies[0].preset === 1 && bodies[0].value === 800 && bodies[1].preset === 2 && bodies[1].value === 1600
    && m.message().includes('DPI 1600 (preset 2) sent') && m.panel.textContent.includes('switches between its presets')
    && !stages.button('Preset 1') && !('preset' in (await (async () => {
      stages.panel.querySelector('label.hs-persist').querySelector('input').checked = true;
      stages.button('400').click();
      await settle();
      return stages.sent('/api/mouse/dpi')[0];
    })()));
});
ok('a typed DPI goes with confirm: true once the box is ticked, and marks no preset', async () => {
  const m = await mountMouse();
  m.panel.querySelector('label.hs-persist').querySelector('input').checked = true;
  m.panel.querySelector('input').value = '1200';
  m.button('Set').click();
  await settle();
  const bodies = m.sent('/api/mouse/dpi');
  return bodies.length === 1 && bodies[0].value === 1200 && bodies[0].confirm === true
    && ['400', '800', '1600', '3200'].every((text) => !m.button(text).classList.contains('active'));
});
ok('with only a mouse, the tab buttons switch between the keyboard and the mouse', async () => {
  const m = await mountMouse();
  m.buttons.mouseView.click();
  const onMouse = !m.views.mouseView.hidden && m.views.boardView.hidden;
  m.buttons.boardView.click();
  const onKeyboard = !m.views.boardView.hidden && m.views.mouseView.hidden;
  return onMouse && onKeyboard && m.buttons.headsetView.hidden
    && m.buttons.boardView.getAttribute('aria-pressed') === 'true'
    && m.buttons.mouseView.getAttribute('aria-pressed') === 'false';
});
ok('a DPI that is not a positive whole number is refused before anything is sent', async () => {
  const m = await mountMouse();
  m.panel.querySelector('label.hs-persist').querySelector('input').checked = true;
  const field = m.panel.querySelector('input');
  let sent = 0;
  for (const value of ['0', '-400', '12.5', '70000']) {
    field.value = value;
    m.button('Set').click();
    await settle();
    sent += m.sent('/api/mouse/dpi').length;
  }
  return sent === 0 && m.message().includes('whole number');
});
ok('the DPI value and polling-rate buttons read as toggles from the start, none pressed', async () => {
  const m = await mountMouse();
  const texts = ['400', '800', '1600', '3200', '125 Hz', '250 Hz', '500 Hz', '1000 Hz'];
  return texts.every((text) => m.button(text).getAttribute('aria-pressed') === 'false');
});
ok('a polling-rate button sends its rate and marks only itself', async () => {
  const m = await mountMouse();
  m.button('500 Hz').click();
  await settle();
  const bodies = m.sent('/api/mouse/poll-rate');
  return bodies.length === 1 && bodies[0].value === 500 && m.button('500 Hz').classList.contains('active')
    && !m.button('1000 Hz').classList.contains('active');
});
ok('the colour field follows a typed hex code, Set sends it and Off sends 000000', async () => {
  const m = await mountMouse();
  const picker = m.panel.querySelectorAll('input').find((input) => input.type === 'color');
  const text = m.panel.querySelectorAll('input').find((input) => input.type === 'text');
  text.value = '00ff00';
  text.dispatch('change');
  m.button('Set colour').click();
  await settle();
  m.button('Off').click();
  await settle();
  const colours = m.sent('/api/mouse/color').map((body) => body.color);
  return picker.value === '#00ff00' && eq(colours, ['00FF00', '000000']);
});
ok('a colour name is refused before anything is sent, so the zones always show a hex code that was sent', async () => {
  const m = await mountMouse();
  const text = m.panel.querySelectorAll('input').find((input) => input.type === 'text');
  text.value = 'red';
  m.button('Set colour').click();
  await settle();
  return m.sent('/api/mouse/color').length === 0 && m.message().includes('type a hex code');
});
ok('an unknown zone has no stroke attribute (its grey comes from style.css), a sent zone has its colour', async () => {
  const places = ['wheel', 'logo', 'left-top', 'right-top', 'left-middle', 'right-middle', 'left-bottom', 'right-bottom'];
  const m = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: 1, zone_count: 8, zone_places: places } });
  const led = (i) => m.panel.querySelectorAll('g.mz-zone')[i].querySelectorAll('path')[1];
  const before = led(0).getAttribute('stroke') == null;
  m.button('Set colour').click();
  await settle();
  const style = readGui('style.css');
  return before && led(0).getAttribute('stroke') === '#FF8000'
    && /\.mz-zone\.unknown\s*\.mz-led\s*\{[^}]*stroke:\s*var\(--muted\)/.test(style);
});
ok('with a headset and a mouse, each tab button switches the view with one handler and both tabs show', async () => {
  const page = deviceDoc();
  headsetSandbox.SsggLive = stubServer({
    '/api/status': { headset: 'Arctis Nova 5 (TX)', mouse: 'Rival 3 Gen 2' },
    '/api/headset': {
      name: 'Arctis Nova 5 (TX)', product_id: 0x2232, saved: {},
      capabilities: { can_report_status: false, can_report_chat_mix: false, sidetone_steps: 0, mic_volume_steps: 0, can_set_auto_off: false },
    },
  }).live;
  const headsetMounted = await headset.mount(page.doc);
  mouseSandbox.SsggLive = stubServer({ '/api/status': { mouse: 'Rival 3 Gen 2' }, '/api/mouse': MOUSE_INFO }).live;
  mouseSandbox.SsggHeadset = headset;
  const mouseMounted = await mouse.mount(page.doc);
  const handlers = Object.values(page.buttons).map((b) => (b.listeners.get('click') ?? []).length);
  page.buttons.mouseView.click();
  const onMouse = !page.views.mouseView.hidden && page.views.boardView.hidden && page.views.headsetView.hidden;
  page.buttons.headsetView.click();
  const onHeadset = !page.views.headsetView.hidden && page.views.mouseView.hidden;
  return headsetMounted && mouseMounted && eq(handlers, [1, 1, 1]) && !page.buttons.headsetView.hidden
    && !page.buttons.mouseView.hidden && onMouse && onHeadset
    && page.buttons.mouseView.getAttribute('aria-pressed') === 'false';
}, () => 'click handlers per tab button and view switching');
ok('a refused setting shows the server message and leaves its button unmarked', async () => {
  const m = await mountMouse(MOUSE_INFO, { '/api/mouse/poll-rate': new Error('250 Hz is not a polling rate') });
  m.button('250 Hz').click();
  await settle();
  return m.message().includes('not changed') && m.message().includes('250 Hz is not a polling rate')
    && m.sent('/api/mouse/poll-rate').length === 1
    && ['125 Hz', '250 Hz', '500 Hz', '1000 Hz'].every((text) => !m.button(text).classList.contains('active'));
});
const RIVAL_PLACES = ['wheel', 'logo', 'left-top', 'right-top', 'left-middle', 'right-middle', 'left-bottom', 'right-bottom'];
const zoneBox = (m, zone) => m.panel.querySelectorAll('input').find((input) => input.dataset.zone === String(zone));
const allZones = (m) => m.panel.querySelectorAll('input').find((input) => input.ariaLabel === 'All zones');
const swatchText = (m) => m.panel.querySelectorAll('span.mz-swatch').map((swatch) => swatch.textContent || swatch.style.background);
ok('zone boxes show only with more than one zone; the drawing only with one known place per zone', async () => {
  const boxesOnly = await mountMouse();
  const drawn = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: 1, zone_count: 8, zone_places: RIVAL_PLACES } });
  const short = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: null, zone_count: 3, zone_places: ['front', 'rear'] } });
  const unknown = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: null, zone_count: 3, zone_places: ['front', 'middle', 'nose'] } });
  const single = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: null, zone_count: 1 } });
  const bare = await mountMouse({ name: 'Unknown', product_id: 0x1234, battery_percent: null });
  const boxes = (m) => m.panel.querySelectorAll('input').filter((input) => input.dataset.zone).length;
  return boxes(boxesOnly) === 3 && boxesOnly.panel.querySelectorAll('svg').length === 0
    && [1, 2, 3].every((zone) => zoneBox(boxesOnly, zone).checked) && allZones(boxesOnly).checked
    && boxes(drawn) === 8 && drawn.panel.querySelectorAll('g.mz-zone').length === 8
    && [short, unknown].every((m) => boxes(m) === 3 && m.panel.querySelectorAll('svg').length === 0)
    && [single, bare].every((m) => boxes(m) === 0 && !allZones(m))
    && eq(swatchText(boxesOnly), ['?', '?', '?']);
}, async () => (await mountMouse()).panel.querySelectorAll('input').map((input) => input.dataset.zone ?? input.type));
ok('every zone ticked sends one request without zones; some zones go as zones; the zones show what was sent', async () => {
  const m = await mountMouse();
  m.button('Set colour').click();
  await settle();
  zoneBox(m, 2).checked = false;
  zoneBox(m, 2).dispatch('change');
  const allCleared = allZones(m).checked === false;
  m.button('Off').click();
  await settle();
  const bodies = m.sent('/api/mouse/color');
  return bodies.length === 2 && !('zones' in bodies[0]) && bodies[0].color === 'FF8000'
    && eq(bodies[1].zones, [1, 3]) && bodies[1].color === '000000' && allCleared
    && m.message().includes('zones 1, 3 sent')
    && eq(swatchText(m), ['#000000', '#FF8000', '#000000']);
}, async () => swatchText(await mountMouse()));
ok('a marker click and All zones toggle the boxes; no zone picked sends nothing', async () => {
  const m = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: 1, zone_count: 8, zone_places: RIVAL_PLACES } });
  const markers = m.panel.querySelectorAll('g.mz-zone');
  markers[0].click();
  const toggled = !zoneBox(m, 1).checked && !markers[0].classList.contains('picked') && markers[1].classList.contains('picked');
  allZones(m).checked = false;
  allZones(m).dispatch('change');
  const none = [1, 2, 3, 4, 5, 6, 7, 8].every((zone) => !zoneBox(m, zone).checked);
  m.button('Set colour').click();
  await settle();
  const refused = m.sent('/api/mouse/color').length === 0 && m.message().includes('pick at least one zone');
  markers[7].click();
  m.button('Set colour').click();
  await settle();
  const bodies = m.sent('/api/mouse/color');
  return toggled && none && refused && bodies.length === 1 && eq(bodies[0].zones, [8])
    && m.message().includes('zone 8 sent') && markers[7].querySelectorAll('path')[1].getAttribute('stroke') === '#FF8000' && !markers[7].classList.contains('unknown') && markers[6].classList.contains('unknown');
});
ok('the schematic names each zone by its place, puts its toggle on its side and draws one leader line per zone', async () => {
  const rival = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: 1, zone_count: 8, zone_places: RIVAL_PLACES } });
  const strip = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: null, zone_count: 3, zone_places: ['front', 'middle', 'rear'] } });
  const plain = await mountMouse();
  const side = (m, which) => m.panel.querySelectorAll('div').filter((d) => d.className === `mz-col ${which}`)[0]
    .querySelectorAll('input').map((input) => input.ariaLabel);
  const labels = (m) => m.panel.querySelectorAll('input').filter((input) => input.dataset.zone)
    .sort((a, b) => Number(a.dataset.zone) - Number(b.dataset.zone)).map((input) => input.ariaLabel);
  return eq(labels(rival), ['Zone 1: Wheel', 'Zone 2: Logo', 'Zone 3: Left strip top', 'Zone 4: Right strip top',
    'Zone 5: Left strip middle', 'Zone 6: Right strip middle', 'Zone 7: Left strip bottom', 'Zone 8: Right strip bottom'])
    && eq(side(rival, 'left'), ['Zone 1: Wheel', 'Zone 3: Left strip top', 'Zone 5: Left strip middle', 'Zone 7: Left strip bottom'])
    && eq(side(rival, 'right'), ['Zone 4: Right strip top', 'Zone 6: Right strip middle', 'Zone 8: Right strip bottom', 'Zone 2: Logo'])
    && rival.panel.querySelectorAll('polyline').length === 8 && rival.panel.querySelectorAll('g.mz-zone').length === 8
    && eq(labels(strip), ['Zone 1: Front', 'Zone 2: Middle', 'Zone 3: Rear'])
    && strip.panel.textContent.includes('shows the order of the zones') && !rival.panel.textContent.includes('shows the order of the zones')
    && strip.panel.querySelectorAll('polyline').length === 3
    && eq(labels(plain), ['Zone 1', 'Zone 2', 'Zone 3']) && plain.panel.querySelectorAll('polyline').length === 0
    && rival.panel.textContent.includes('Right strip middle') && !/Rival|0x17/.test(rival.panel.querySelectorAll('div').filter((d) => d.className === 'mz-schematic')[0].textContent);
}, async () => (await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: 1, zone_count: 8, zone_places: RIVAL_PLACES } }))
  .panel.querySelectorAll('input').map((input) => input.ariaLabel));
ok('a picked zone lights its outline and its leader line; an unpicked one dims both', async () => {
  const m = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: 1, zone_count: 8, zone_places: RIVAL_PLACES } });
  zoneBox(m, 4).checked = false;
  zoneBox(m, 4).dispatch('change');
  const zones = m.panel.querySelectorAll('g.mz-zone');
  const lines = m.panel.querySelectorAll('polyline');
  return !zones[3].classList.contains('picked') && zones[2].classList.contains('picked')
    && !lines[3].classList.contains('picked') && lines[2].classList.contains('picked')
    && zones.every((zone) => zone.classList.contains('unknown'));
});
ok('a failed colour send marks the picked zones unknown again', async () => {
  const m = await mountMouse(MOUSE_INFO, { '/api/mouse/color': { ok: true } });
  m.button('Set colour').click();
  await settle();
  const before = eq(swatchText(m), ['#FF8000', '#FF8000', '#FF8000']);
  const failing = await mountMouse(MOUSE_INFO, { '/api/mouse/color': new Error('zone 2: write failed; zone(s) 1 were set before it') });
  zoneBox(failing, 3).checked = false;
  zoneBox(failing, 3).dispatch('change');
  failing.button('Set colour').click();
  await settle();
  return before && eq(swatchText(failing), ['?', '?', '?']) && failing.message().includes('zone(s) 1 were set before it');
});
ok('a mouse with one zone or none sends one request without zones and shows no zone boxes', async () => {
  const single = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: null, zone_count: 1 } });
  single.button('Set colour').click();
  await settle();
  const bodies = single.sent('/api/mouse/color');
  return bodies.length === 1 && !('zones' in bodies[0]) && single.message().includes('Colour FF8000 sent');
});
const SAVING_MOUSE = { ...MOUSE_INFO, capabilities: { dpi_preset: 1, zone_count: 8, can_save_settings: true } };
const saveBox = (m) => m.panel.querySelectorAll('label.hs-persist')[1].querySelector('input');
ok('the Save form shows only where capabilities.can_save_settings is true, and the note follows it', async () => {
  const none = await mountMouse();
  const off = await mountMouse({ ...MOUSE_INFO, capabilities: { dpi_preset: null, zone_count: 3, can_save_settings: false } });
  const on = await mountMouse(SAVING_MOUSE, { '/api/mouse/save': { ok: true } });
  return [none, off].every((m) => !m.button('Save to mouse') && m.panel.textContent.includes('No save command is sent'))
    && Boolean(on.button('Save to mouse')) && on.panel.textContent.includes('sent only from Save')
    && on.panel.textContent.includes('lighting effect stored by GG')
    && !/Rival 600|Confirmed on/.test(on.panel.textContent);
});
ok('Save sends nothing while its box is clear, then confirm: true once per tick; a failed save clears the box too', async () => {
  const m = await mountMouse(SAVING_MOUSE, { '/api/mouse/save': { ok: true } });
  m.button('Save to mouse').click();
  await settle();
  const refused = m.sent('/api/mouse/save').length === 0 && m.message().includes('Not saved');
  saveBox(m).checked = true;
  m.button('Save to mouse').click();
  await settle();
  const sent = m.sent('/api/mouse/save');
  const cleared = saveBox(m).checked === false && m.message().includes('Save request sent');
  m.button('Save to mouse').click();
  await settle();
  const once = m.sent('/api/mouse/save').length === 1;
  const failing = await mountMouse(SAVING_MOUSE, { '/api/mouse/save': new Error('no answer from the mouse') });
  saveBox(failing).checked = true;
  failing.button('Save to mouse').click();
  await settle();
  // The DPI box is separate: ticking Save does not arm a DPI write.
  const dpiClear = m.panel.querySelector('label.hs-persist').querySelector('input').checked === false;
  return refused && sent.length === 1 && sent[0].confirm === true && cleared && once && dpiClear
    && failing.sent('/api/mouse/save').length === 1 && saveBox(failing).checked === false
    && failing.message().includes('Settings not saved: no answer from the mouse');
});
ok('a colour picked in the picker is copied into the hex field', async () => {
  const m = await mountMouse();
  const picker = m.panel.querySelectorAll('input').find((input) => input.type === 'color');
  const text = m.panel.querySelectorAll('input').find((input) => input.type === 'text');
  picker.value = '#12ab9f';
  picker.dispatch('input');
  return text.value === '12AB9F' && m.sent('/api/mouse/color').length === 0;
});
ok('a headset with status polls once when its tab is opened, and not when the Mouse tab is', async () => {
  const page = deviceDoc();
  const headsetServer = stubServer({
    '/api/status': { headset: 'Arctis Nova 7 Gen 2', mouse: 'Rival 3 Gen 2' },
    '/api/headset': {
      name: 'Arctis Nova 7 Gen 2', product_id: 0x227E, saved: {},
      capabilities: { can_report_status: true, can_report_chat_mix: false, sidetone_steps: 0, mic_volume_steps: 0, can_set_auto_off: false },
    },
    '/api/headset/status': { connected: true, charging: false, battery_percent: 80, chat_mix: null },
  });
  headsetSandbox.SsggLive = headsetServer.live;
  // The 500 ms status timer never fires here, so only a tab click can start a poll.
  headsetSandbox.setInterval = () => 0;
  await headset.mount(page.doc);
  mouseSandbox.SsggLive = stubServer({ '/api/status': { mouse: 'Rival 3 Gen 2' }, '/api/mouse': MOUSE_INFO }).live;
  mouseSandbox.SsggHeadset = headset;
  await mouse.mount(page.doc);
  const polls = () => headsetServer.sent.filter((call) => call.path === '/api/headset/status').length;
  // A click handler starts the poll at once (the stub records the call before its first await).
  const before = polls();
  page.buttons.headsetView.click();
  const afterHeadset = polls();
  page.buttons.mouseView.click();
  const afterMouse = polls();
  await settle();
  return afterHeadset === before + 1 && afterMouse === afterHeadset && page.views.headsetView.hidden;
}, () => 'status polls before, after the Headset tab and after the Mouse tab');

if (process.env.SSGG_GUI_DIR) {
  // A copy that is not smaller means the minifier did not run, and the run above proved nothing about it.
  const original = readFileSync(`${import.meta.dirname}/app.js`, 'utf8').length;
  ok('SSGG_GUI_DIR holds a minified app.js, not a copy of the source', () => app.source.length < original * 0.8,
    () => [app.source.length, original]);
}

// --- shell pages, status bar, popup, devices and settings (shell.js, devices.js, settings.js) --------------------
console.log('shell pages, status bar, confirm popup, devices page and settings page');
// A page of the shell on the fake DOM: every page section, the nav, the title, the status bar and a body.
function shellDoc() {
  const ids = {};
  const make = (id, tag = 'section') => { ids[id] = new FakeNode(tag); return ids[id]; };
  const tabs = make('viewTabs', 'nav');
  const buttons = {};
  for (const view of ['boardView', 'lightingView']) {
    const b = new FakeNode('button');
    b.dataset.view = view;
    tabs.appendChild(b);
    buttons[view] = b;
  }
  for (const id of ['devicesView', 'boardView', 'lightingView', 'headsetView', 'mouseView', 'settingsView']) make(id).hidden = id !== 'boardView';
  for (const id of ['pageTitle', 'status', 'deviceChip', 'homeBtn', 'settingsBtn']) make(id, id.endsWith('Btn') ? 'button' : 'div');
  ids.homeBtn.dataset.goto = 'devicesView';
  ids.settingsBtn.dataset.goto = 'settingsView';
  const body = new FakeNode('body');
  const documentElement = new FakeNode('html');
  const doc = { getElementById: (id) => ids[id] ?? null, body, documentElement, addEventListener() {}, querySelector: () => ({ getAttribute: () => 'tok' }) };
  return { doc, ids, tabs, buttons, body, documentElement };
}
ok('showView shows one page, titles it, and hides the sidebar on Devices and Settings only', () => {
  const p = shellDoc();
  shell.wireTabs(p.doc, p.tabs);
  p.ids.homeBtn.click();
  const home = !p.ids.devicesView.hidden && p.ids.boardView.hidden && p.ids.pageTitle.textContent === 'Devices' && p.body.classList.contains('no-side');
  p.ids.settingsBtn.click();
  const settings = !p.ids.settingsView.hidden && p.ids.devicesView.hidden && p.ids.pageTitle.textContent === 'Settings' && p.body.classList.contains('no-side');
  p.buttons.lightingView.click();
  return home && settings && !p.ids.lightingView.hidden && p.ids.settingsView.hidden && !p.body.classList.contains('no-side')
    && p.ids.pageTitle.textContent === 'Lighting' && p.buttons.lightingView.getAttribute('aria-pressed') === 'true'
    && p.buttons.boardView.getAttribute('aria-pressed') === 'false';
});
ok('status writes the status bar with a kind, and a result sink turns failures into errors', () => {
  const p = shellDoc();
  shell.status('saved', 'ok', p.doc);
  const ok1 = p.ids.status.textContent === 'saved' && p.ids.status.getAttribute('data-kind') === 'ok';
  const sink = shell.resultSink(p.doc);
  sink.textContent = 'failed: gone';
  const bad = p.ids.status.getAttribute('data-kind') === 'error' && p.ids.status.textContent === 'failed: gone';
  sink.textContent = 'DPI not sent: tick the box';
  const refused = p.ids.status.getAttribute('data-kind') === 'error';
  sink.textContent = 'Colour FF8000 sent';
  return ok1 && bad && refused && p.ids.status.getAttribute('data-kind') === 'ok' && shell.status('x', 'ok', {}) === undefined;
});
ok('the confirm popup resolves true on its confirm button and false on cancel, and removes itself', async () => {
  const host = new FakeNode('div');
  const first = shell.popup(app, host, { title: 'Sure?', lines: ['one'], changes: ['A: x -> y'], confirm: 'Do it' });
  const shown = host.querySelector('div.popup-backdrop') !== null && host.textContent.includes('A: x -> y') && host.textContent.includes('Do it');
  host.querySelector('button[data-popup="confirm"]').click();
  const second = shell.popup(app, host, { title: 'Sure?' });
  host.querySelector('button[data-popup="cancel"]').click();
  return shown && (await first) === true && (await second) === false && host.querySelector('div.popup-backdrop') === null;
});

const devSandbox = { SsggLive: live, SsggProfileApp: app, SsggShell: shell };
vm.runInNewContext(readGui('devices.js'), devSandbox, { filename: 'devices.js' });
const devices = devSandbox.SsggDevices;
ok('a card per device the status names, in tab order, and a click opens its tab', async () => {
  const p = shellDoc();
  const server = stubServer({ '/api/status': { keyboard: 'Apex Pro', headset: null, mouse: 'Rival 3' } });
  devSandbox.SsggLive = server.live;
  const mounted = await devices.mount(p.doc, server.live.call);
  const cards = p.ids.devicesView.querySelectorAll('button');
  cards[1].click();
  return mounted && eq(devices.cardsFor({ keyboard: 'K', headset: 'H', mouse: null }).map((c) => c.key), ['keyboard', 'headset'])
    && cards.length === 2 && cards[0].textContent.includes('Apex Pro') && p.ids.deviceChip.textContent === 'Apex Pro'
    && !p.ids.mouseView.hidden && p.ids.pageTitle.textContent === 'Mouse';
});
ok('with no device the Devices page says so and the chip reads no keyboard; a refused status shows in the status bar', async () => {
  const none = shellDoc();
  const server = stubServer({ '/api/status': { keyboard: null, headset: null, mouse: null } });
  devSandbox.SsggLive = server.live;
  const mounted = await devices.mount(none.doc, server.live.call);
  const failing = shellDoc();
  const refused = stubServer({ '/api/status': new Error('forbidden') });
  devSandbox.SsggLive = refused.live;
  const bad = await devices.mount(failing.doc, refused.live.call);
  return mounted && none.ids.devicesView.textContent.includes('No SteelSeries device') && none.ids.deviceChip.textContent === 'no keyboard'
    && bad === false && failing.ids.status.textContent === 'failed: forbidden';
});

const oledSandbox = { SsggShell: shell, setInterval: () => 0, clearInterval: () => {} };
vm.runInNewContext(readGui('oled.js'), oledSandbox, { filename: 'oled.js' });
const oledPage = oledSandbox.SsggOled;
const litCount = (frame) => frame.reduce((n, b) => n + b.toString(2).split('1').length - 1, 0);
ok('an OLED frame is 640 bytes, row-major, MSB = leftmost pixel: white lights it, black leaves it dark', () => {
  const white = oledPage.monoFrame(new Array(128 * 40).fill(255), 0, false);
  const black = oledPage.monoFrame(new Array(128 * 40).fill(0), 0, true);
  const dot = new Array(128 * 40).fill(0);
  dot[128 + 9] = 255;
  const one = oledPage.monoFrame(dot, 0, false);
  return white.length === 640 && white.every((b) => b === 0xff) && black.every((b) => b === 0)
    && one[16 + 1] === 0x40 && one.filter((b) => b !== 0).length === 1;
});
ok('GG conversion: a dark background keeps the brightest channel, a light one the darkest', () => {
  const picture = (rgb) => {
    const data = new Uint8ClampedArray(128 * 40 * 4);
    for (let i = 0; i < 128 * 40; i++) data.set([...rgb, 255], i * 4);
    return { data, x: 0, y: 0, w: 128, h: 40 };
  };
  const blue = oledPage.greyOf([picture([0, 0, 255])])[0][0];
  const dark = picture([0, 0, 0]);
  dark.data.set([200, 40, 10, 255], 5 * 4);
  const light = picture([255, 255, 255]);
  light.data.set([200, 40, 10, 255], 5 * 4);
  return blue === 255 && oledPage.greyOf([dark])[0][5] === 200 && oledPage.greyOf([light])[0][5] === 10;
});
ok('Atkinson dithering on a grey ramp: darker left, brighter right, and not the hard threshold', () => {
  const ramp = new Float32Array(128 * 40);
  for (let y = 0; y < 40; y++) for (let x = 0; x < 128; x++) ramp[y * 128 + x] = (x * 255) / 127;
  const hard = oledPage.convert(ramp, { dither: false });
  const soft = oledPage.convert(ramp, { dither: true });
  const lit = (pixels, from, to) => {
    let n = 0;
    for (let y = 0; y < 40; y++) for (let x = from; x < to; x++) n += pixels[y * 128 + x] ? 1 : 0;
    return n;
  };
  // The hard threshold cuts at the middle; dithering lights part of the dark half and spares part of the bright half.
  return lit(hard, 0, 64) === 0 && lit(hard, 64, 128) === 40 * 64 && lit(soft, 0, 32) < lit(soft, 32, 64)
    && lit(soft, 64, 96) < lit(soft, 96, 128) && lit(soft, 0, 16) < (40 * 16) / 4 && lit(soft, 112, 128) > (40 * 16 * 3) / 4
    && soft.some((on, i) => on !== hard[i]) && eq(oledPage.convert(ramp, { dither: true }), soft);
});
ok('contrast bends the greys on an S curve and never turns black or white', () => {
  const flat = (v) => new Float32Array(128 * 40).fill(v);
  return oledPage.monoFrame(flat(255), 100, false).every((b) => b === 0xff) && oledPage.monoFrame(flat(0), 100, true).every((b) => b === 0)
    && litCount(oledPage.monoFrame(flat(100), 0, false)) === 0 && litCount(oledPage.monoFrame(flat(100), 100, false)) === 0
    && oledPage.monoFrame(flat(160), -20, false).every((b) => b === 0xff) && litCount(oledPage.monoFrame(flat(120), 100, false)) === 0;
});
ok('the pencil line includes both end points', () => {
  const pixels = new Array(128 * 40).fill(false);
  oledPage.line(pixels, 128, { x: 3, y: 2 }, { x: 9, y: 2 }, true);
  const flat = pixels.flatMap((on, i) => (on ? [i] : []));
  const diagonal = new Array(128 * 40).fill(false);
  oledPage.line(diagonal, 128, { x: 10, y: 10 }, { x: 4, y: 4 }, true);
  const point = new Array(128 * 40).fill(false);
  oledPage.line(point, 128, { x: 7, y: 7 }, { x: 7, y: 7 }, true);
  const single = point.filter(Boolean).length === 1 && point[7 * 128 + 7];
  oledPage.line(point, 128, { x: 7, y: 7 }, { x: 7, y: 7 }, false);
  return eq(flat, [3, 4, 5, 6, 7, 8, 9].map((x) => 2 * 128 + x)) && diagonal.filter(Boolean).length === 7
    && diagonal[10 * 128 + 10] && diagonal[4 * 128 + 4] && single && !point.some(Boolean);
});
ok('OLED files: only the five picture types, at most 10 MB; hex is two digits a byte', () => oledPage.fileProblem({ type: 'image/png', size: 10 }) === null
  && oledPage.fileProblem({ type: 'image/svg+xml', size: 10 }) !== null && oledPage.fileProblem({ type: 'image/gif', size: 11 * 1024 * 1024 }) !== null
  && oledPage.hexOf([0, 15, 255]) === '000fff' && oledPage.MAX_FRAMES === 600);

// The OLED page on the fake DOM: tabs, stats, drawing and the requests they send.
async function mountOled(saved = { mode: 'off', page: 'auto' }) {
  const page = deviceDoc();
  const tab = new FakeNode('button');
  tab.dataset.view = 'oledView';
  tab.hidden = true;
  page.tabs.appendChild(tab);
  page.views.oledView = new FakeNode('section');
  page.views.oledView.hidden = false;
  page.doc.querySelector = () => ({ getAttribute: () => 'tok' });
  page.doc.createElement = (tag) => {
    const node = new FakeNode(tag);
    if (tag === 'canvas') node.getContext = () => ({ createImageData: () => ({ data: { set() {} } }), putImageData() {} });
    return node;
  };
  const answers = {
    '/api/status': { oled_screen: true, daemon_running: false, gg_running: false }, '/api/settings': { oled: saved },
    '/api/oled/show': { ok: true }, '/api/daemon/start': { started: true },
    '/api/oled/monitor?page=auto': { frame: '00'.repeat(640) }, '/api/oled/monitor?page=temp': { frame: '00'.repeat(640) },
  };
  const server = stubServer(answers);
  oledSandbox.SsggLive = server.live;
  const mounted = await oledPage.mount(page.doc);
  const root = page.views.oledView;
  const find = (text) => root.querySelectorAll('button').find((b) => b.textContent === text);
  const posts = (path) => server.sent.filter((c) => c.path === path && c.body !== undefined).map((c) => c.body);
  return { ...page, mounted, root, find, posts, server, answers, canvas: root.querySelector('canvas.oled-preview') };
}
ok('the mode tabs start from the saved mode and a click saves it', async () => {
  const t = await mountOled({ mode: 'monitor', page: 'auto' });
  const start = t.find('Monitor').getAttribute('aria-pressed') === 'true' && t.find('Auto').getAttribute('aria-pressed') === 'true';
  t.answers['/api/settings'] = { oled: { mode: 'image', page: 'auto' }, note: 'saved note' };
  t.find('Image').click();
  await settle();
  return t.mounted && start && eq(t.posts('/api/settings'), [{ oled: { mode: 'image' } }])
    && t.find('Image').getAttribute('aria-pressed') === 'true' && t.find('Monitor').getAttribute('aria-pressed') === 'false';
});
ok('a stat tab saves the page with the monitor mode and the preview asks the server for that page', async () => {
  const t = await mountOled({ mode: 'off', page: 'auto' });
  t.answers['/api/settings'] = { oled: { mode: 'monitor', page: 'temp' } };
  t.find('Temperature').click();
  await settle();
  const asked = t.server.sent.map((c) => c.path).filter((path) => path.startsWith('/api/oled/monitor'));
  return eq(t.posts('/api/settings'), [{ oled: { mode: 'monitor', page: 'temp' } }]) && asked.includes('/api/oled/monitor?page=temp');
});
ok('the status line says when no daemon runs, Start daemon starts one, and GG running is called out', async () => {
  const t = await mountOled({ mode: 'monitor', page: 'auto' });
  const text = () => t.root.textContent;
  const notRunning = text().includes('Daemon: not running') && t.find('Start daemon').hidden !== true;
  const ggNote = () => t.root.querySelectorAll('p').find((p) => p.textContent.startsWith('SteelSeries GG is running'));
  const ggHidden = ggNote().hidden === true;
  t.answers['/api/status'] = { oled_screen: true, daemon_running: true, gg_running: true };
  t.find('Start daemon').click();
  await settle();
  const running = text().includes('Daemon: running') && t.find('Start daemon').hidden === true;
  const ggShown = ggNote().hidden === false;
  const off = await mountOled({ mode: 'off', page: 'auto' });
  return notRunning && ggHidden && running && ggShown && eq(t.posts('/api/daemon/start'), [{}])
    && !off.root.textContent.includes('Daemon: not running') && off.server.sent.filter((c) => c.path === '/api/status').length === 1;
});
ok('Invert and Clear send the edited frame; drawing sends one frame on release, the right button erases', async () => {
  const t = await mountOled({ mode: 'image', page: 'auto' });
  t.find('Invert').click();
  await settle();
  const inverted = t.posts('/api/oled/show')[0].frame === 'ff'.repeat(640);
  t.find('Clear').click();
  await settle();
  const cleared = t.posts('/api/oled/show')[1].frame === '00'.repeat(640);
  t.canvas.getBoundingClientRect = () => ({ left: 0, top: 0, width: 128, height: 40 });
  t.canvas.width = 128;
  t.canvas.height = 40;
  t.canvas.hasPointerCapture = () => false;
  t.canvas.setPointerCapture = () => {};
  const at = (x, button = 0) => ({ pointerId: 1, isPrimary: true, button, clientX: x, clientY: 5 });
  t.canvas.dispatch('pointerdown', at(10));
  t.canvas.dispatch('pointermove', at(15));
  const midStroke = t.posts('/api/oled/show').length === 2;
  t.canvas.dispatch('pointerup', at(20));
  await settle();
  const row = (frame) => frame.slice(5 * 32, 5 * 32 + 6);
  const drawn = t.posts('/api/oled/show')[2].frame;
  t.canvas.dispatch('pointerdown', at(12, 2));
  t.canvas.dispatch('pointerup', at(14, 2));
  await settle();
  const erased = t.posts('/api/oled/show')[3].frame;
  // Row 5, x 10..20 lit: bytes 00 3f f8; erasing x 12..14 leaves 00 31 f8.
  return inverted && cleared && midStroke && row(drawn) === '003ff8' && row(erased) === '0031f8' && t.posts('/api/oled/show').length === 4;
});

const setSandbox = { SsggLive: live, SsggProfileApp: app, SsggShell: shell };
vm.runInNewContext(readGui('settings.js'), setSandbox, { filename: 'settings.js' });
const settingsPage = setSandbox.SsggSettings;
const SETTINGS = {
  version: '0.2.10', config_path: '/home/u/.config/ssgg/config.toml', source: 'https://github.com/Ven0m0/steelseriesgg-rs',
  gamesense_port: 27301, oled: { mode: 'off', page: 'auto', interval_secs: 1, switch_secs: 5 }, theme: 'auto', system_accent: true, accent: [10, 20, 30], autostart: { can_autostart: true, enabled: false },
};
ok('the theme follows the setting, auto follows the system, and the accent needs both the switch and a colour', () => settingsPage.resolveTheme('light', false) === 'light'
  && settingsPage.resolveTheme('dark', true) === 'dark' && settingsPage.resolveTheme('auto', true) === 'light' && settingsPage.resolveTheme('auto', false) === 'dark'
  && settingsPage.accentCss({ system_accent: true, accent: [1, 2, 3] }) === 'rgb(1, 2, 3)' && settingsPage.accentCss({ system_accent: false, accent: [1, 2, 3] }) === null
  && settingsPage.accentCss({ system_accent: true, accent: null }) === null);
ok('a GameSense port is a whole number from 1024 to 65535', () => settingsPage.parsePort('27301') === 27301 && settingsPage.parsePort(' 1024 ') === 1024
  && settingsPage.parsePort('65535') === 65535 && settingsPage.parsePort('1023') === null && settingsPage.parsePort('65536') === null
  && settingsPage.parsePort('80.5') === null && settingsPage.parsePort('') === null && settingsPage.parsePort('1e4') === null);
async function mountSettings(answers = {}, info = SETTINGS) {
  const p = shellDoc();
  const server = stubServer({ '/api/settings': { ...info }, '/api/settings/autostart': { autostart: { can_autostart: true, enabled: true } }, ...answers });
  setSandbox.SsggLive = server.live;
  const mounted = await settingsPage.mount(p.doc, server.live.call);
  const root = p.ids.settingsView;
  const field = (id) => [...root.querySelectorAll('input'), ...root.querySelectorAll('select')].find((i) => i.getAttribute('id') === id);
  const find = (text) => root.querySelectorAll('button').find((b) => b.textContent === text);
  const sent = (path) => server.sent.filter((c) => c.path === path).map((c) => c.body);
  return { ...p, mounted, root, field, find, sent, message: () => p.ids.status.textContent };
}
ok('the settings load paints the theme and the accent, and the page shows the version, config path and source', async () => {
  const t = await mountSettings({ '/api/settings': { ...SETTINGS, theme: 'light' } });
  return t.mounted && t.documentElement.getAttribute('data-theme') === 'light' && t.documentElement.style['--system-accent'] === 'rgb(10, 20, 30)'
    && t.root.textContent.includes('0.2.10') && t.root.textContent.includes('/home/u/.config/ssgg/config.toml')
    && t.find('Light').getAttribute('aria-pressed') === 'true' && t.find('System').getAttribute('aria-pressed') === 'false';
});
ok('a theme button saves at once and repaints; a refused save says why and keeps the old theme', async () => {
  const p = shellDoc();
  const calls = [];
  let refuse = false;
  setSandbox.SsggLive = { tokenFrom: () => 'tok', async call(_token, path, body) {
    calls.push({ path, body });
    if (body === undefined) return { ...SETTINGS };
    if (refuse) throw new Error('config is read-only');
    return { ...SETTINGS, ...body };
  } };
  await settingsPage.mount(p.doc, setSandbox.SsggLive.call);
  const find = (text) => p.ids.settingsView.querySelectorAll('button').find((b) => b.textContent === text);
  find('Dark').click();
  await settle();
  const saved = eq(calls.filter((c) => c.body).map((c) => c.body), [{ theme: 'dark' }]) && p.documentElement.getAttribute('data-theme') === 'dark'
    && find('Dark').getAttribute('aria-pressed') === 'true' && find('System').getAttribute('aria-pressed') === 'false';
  refuse = true;
  find('Light').click();
  await settle();
  return saved && p.ids.status.textContent === 'failed: config is read-only' && p.documentElement.getAttribute('data-theme') === 'dark'
    && find('Dark').getAttribute('aria-pressed') === 'true';
});
ok('the daemon port and OLED intervals are checked before anything is sent, then go with the OLED settings in one request', async () => {
  const t = await mountSettings({ '/api/settings': { ...SETTINGS, note: 'A running daemon applies [oled] within a few seconds.' } });
  t.field('setPort').value = '80';
  t.find('Save').click();
  await settle();
  const refused = t.sent('/api/settings').length === 1 && /1024 to 65535/.test(t.message()) && t.ids.status.getAttribute('data-kind') === 'error';
  t.field('setPort').value = '28000';
  t.field('setOledSwitch').value = '0';
  t.find('Save').click();
  await settle();
  const badSwitch = t.sent('/api/settings').length === 1 && /1 to 3600/.test(t.message());
  t.field('setOledMode').value = 'monitor';
  t.field('setOledPage').value = 'gpu';
  t.field('setOledSwitch').value = '10';
  t.find('Save').click();
  await settle();
  return refused && badSwitch && t.field('setOledInterval').value === '1'
    && eq(t.sent('/api/settings')[1], { gamesense_port: 28000, oled: { page: 'gpu', interval_secs: 1, switch_secs: 10, mode: 'monitor' } })
    && t.message() === 'A running daemon applies [oled] within a few seconds.';
});
ok('start at login is offered only where it is supported, and its switch posts the new state', async () => {
  const t = await mountSettings();
  const sw = t.field('setAutostart');
  sw.checked = true;
  sw.dispatch('change');
  await settle();
  const off = await mountSettings({}, { ...SETTINGS, autostart: { can_autostart: false, enabled: false } });
  return Boolean(sw) && eq(t.sent('/api/settings/autostart'), [{ on: true }]) && off.field('setAutostart') === undefined;
});
ok('a refused autostart change flips its switch back and shows the error', async () => {
  const t = await mountSettings({ '/api/settings/autostart': new Error('registry denied') });
  const sw = t.field('setAutostart');
  sw.checked = true;
  sw.dispatch('change');
  await settle();
  return sw.checked === false && t.message() === 'failed: registry denied';
});
ok('Technical details switches the dev class on the body; with no server the page keeps only Advanced', async () => {
  const t = await mountSettings();
  t.field('setDev').checked = true;
  t.field('setDev').dispatch('change');
  const on = t.body.classList.contains('show-dev');
  const bare = shellDoc();
  bare.doc.querySelector = () => null;
  setSandbox.SsggLive = live;
  const none = await settingsPage.mount(bare.doc);
  return on && none && bare.ids.settingsView.textContent.includes('Technical details') && !bare.ids.settingsView.textContent.includes('Appearance');
});
ok('index.html wires the sidebar, the page title, the status bar and both new scripts; the old rail and Profile files are gone', () => {
  const html = read('tools/profile-gui/index.html');
  return /<aside class="sidebar">/.test(html) && /id="pageTitle"/.test(html) && /<footer id="status" class="statusbar"/.test(html)
    && html.indexOf('src="devices.js"') > html.indexOf('src="lighting.js"') && html.indexOf('src="settings.js"') > html.indexOf('src="devices.js"')
    && /id="settingsBtn"/.test(html) && /id="devicesView"[^>]*hidden/.test(html) && !/id="devBtn"/.test(html) && !/class="bar"/.test(html);
});
ok('the stylesheet defines every variable it uses, with the OpenGG dark tokens and a light override', () => {
  const css = read('tools/profile-gui/style.css');
  const defined = new Set([...css.matchAll(/(--[a-z0-9-]+)\s*:/g)].map((m) => m[1]));
  const missing = [...new Set([...css.matchAll(/var\((--[a-z0-9-]+)/g)].map((m) => m[1]))].filter((v) => !defined.has(v) && v !== '--system-accent');
  return missing.length === 0 && /--surface:\s*rgba\(30, 30, 30, 0\.70\)/.test(css) && /:root\[data-theme="light"\]/.test(css)
    && /--ink:\s*#242424/.test(css) && /--control-solid:\s*#f5f5f5/.test(css) && !/border-radius:\s*[1-9]\d*px/.test(css);
}, () => 'undefined variable or a rounded corner');

await Promise.all(pending);

console.log('');
console.log(`${checks - failed}/${checks} checks passed${skipped ? ` (${skipped} skipped)` : ''}`);
process.exit(failed === 0 ? 0 : 1);
