// Keyboard tab: one on-board profile slot's per-key actuation, second actuation, release mode and Rapid Trigger,
// and the lock/META colours. It reads the slot from the board, sets actuation live, and saves the slot through the
// gated `ssgg onboard gen3-write`. Every write is [EXPERIMENTAL]. Like lighting.js it appears only when `ssgg-gui`
// served the page and the keyboard can run the profile commands. Plain script (not a module) for the same reason
// app.js is.
'use strict';

(function () {
  const RELEASE_MODES = [[0, 'Off'], [2, 'Rapid Trigger'], [3, 'Key Guard']];
  const MIXED = 'mixed';
  // All-zero thresholds: the board has no second actuation point for the key.
  const SECOND_OFF = 'raw:0:0';
  const FIELDS = ['actuation', 'second_actuation', 'release_mode', 'adaptive_dist_10'];

  // Tenths of a mm for a profile actuation entry ("1.8" -> 18); null for a raw pair outside GG's table.
  function tenthsOf(text) {
    const match = /^(\d+)\.(\d)$/.exec(String(text));
    return match ? Number(match[1]) * 10 + Number(match[2]) : null;
  }

  function actuationText(tenths) {
    return `${Math.floor(tenths / 10)}.${tenths % 10}`;
  }

  // The one value the selected keys share, MIXED when they differ, null with nothing selected.
  function common(values) {
    if (!values.length) return null;
    return values.every((v) => v === values[0]) ? values[0] : MIXED;
  }

  // The live request for the edited slot: one frame for every analog key, so the board needs no saved frame. Null
  // when a key holds a raw pair outside GG's table, which a live frame cannot carry.
  function liveBody(profile, analogHids) {
    const keys = {};
    for (const [i, hid] of analogHids.entries()) {
      if (!hid) continue;
      const tenths = tenthsOf(profile.actuation[i]);
      if (tenths === null) return null;
      keys[hid] = tenths;
    }
    return { layer: 0, keys };
  }

  // Keys whose settings differ from the slot as read.
  function changedKeys(original, edited, analogHids) {
    return analogHids.filter((hid, i) => hid && FIELDS.some((f) => JSON.stringify(original[f][i]) !== JSON.stringify(edited[f][i])));
  }

  function hexColor(rgb) {
    return `#${rgb.map((v) => Number(v).toString(16).padStart(2, '0')).join('')}`;
  }

  function rgbOf(hex) {
    return [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  }

  // `request` is SsggLive.call; the selftest passes a stub server.
  async function mount(doc, request) {
    const live = globalThis.SsggLive;
    const app = globalThis.SsggProfileApp;
    const shell = globalThis.SsggShell;
    const root = doc.getElementById('boardView');
    const tabs = doc.getElementById('viewTabs');
    const token = live && live.tokenFrom(doc);
    if (!app || !shell || !root || !tabs || !token) return false;
    const send = request || live.call;
    let info;
    try {
      const status = await send(token, '/api/status');
      if (!status.keyboard) return false;
      info = await send(token, '/api/keyboard');
    } catch {
      return false;
    }
    const caps = info.capabilities || {};
    if (!caps.can_read_profile || !Array.isArray(info.analog_hids) || !info.analog_hids.length) return false;

    const { el } = app;
    const analogHids = info.analog_hids;
    const slotOf = new Map(analogHids.map((hid, i) => [hid, i]).filter(([hid]) => hid));
    let original = null;
    let profile = null;
    // The slot `original` came from: a save always goes there, whatever the picker shows now.
    let loadedSlot = null;
    let selected = new Set();
    const controls = [];
    const result = el('p', { class: 'mono note', 'aria-live': 'polite' });
    const output = el('pre', { class: 'ctl-out mono' });
    output.hidden = true;

    function input(attrs) {
      const node = el('input', attrs);
      controls.push(node);
      return node;
    }
    function button(label, onClick, cls = 'btn') {
      const b = el('button', { type: 'button', class: cls, text: label });
      b.addEventListener('click', onClick);
      controls.push(b);
      return b;
    }

    // --- board: the keys up to the right edge of the analog ones; the others are drawn but not selectable ---
    const analog = app.LAYOUT.filter((k) => slotOf.has(k.hid));
    const right = analog.length ? Math.max(...analog.map((k) => k.x + k.w)) : 0;
    const drawn = app.LAYOUT.filter((k) => k.x + k.w <= right);
    const picker = live.keyBoard(app, doc, drawn, (hid) => slotOf.has(hid), (next) => {
      selected = next;
      show();
    });

    // --- slot ---
    const slotPick = el('select', { id: 'kbSlot' }, [1, 2, 3, 4, 5].map((n) => el('option', { value: String(n - 1), text: `Slot ${n}` })));
    controls.push(slotPick);
    // Another slot drops what was read, so a save can never send one slot's settings to another.
    slotPick.addEventListener('change', () => {
      original = null;
      profile = null;
      loadedSlot = null;
      confirm.checked = false;
      output.hidden = true;
      result.textContent = '';
      picker.select([]);
    });

    // --- selection panel ---
    const act = input({ type: 'range', id: 'kbAct', min: 1, max: 40, step: 1 });
    const actText = el('span', { class: 'mono' });
    const secondOn = input({ type: 'checkbox', id: 'kbSecondOn' });
    const second = input({ type: 'range', id: 'kbSecond', min: 1, max: 40, step: 1 });
    const secondText = el('span', { class: 'mono' });
    const release = el('select', { id: 'kbRelease' }, [
      el('option', { value: '', text: MIXED }),
      ...RELEASE_MODES.map(([value, label]) => el('option', { value: String(value), text: label })),
    ]);
    controls.push(release);
    const rt = input({ type: 'number', id: 'kbRt', min: 1, max: 40 });
    const lockColor = input({ type: 'color', id: 'kbLock' });
    const metaColor = input({ type: 'color', id: 'kbMeta' });
    const changed = el('span', { class: 'hint' });
    const count = el('span', { class: 'hint' });
    const confirm = input({ type: 'checkbox', id: 'kbConfirm' });
    const confirmLabel = el('label', { for: 'kbConfirm' });
    const liveBtn = button('Apply actuation live', applyLive);
    const saveBtn = button('Save to slot', save, 'btn primary');

    // Write `value` into `field` for every selected key.
    function setField(field, value) {
      if (!profile) return;
      for (const hid of selected) profile[field][slotOf.get(hid)] = value;
      show();
    }
    act.addEventListener('input', () => setField('actuation', actuationText(Number(act.value))));
    second.addEventListener('input', () => setField('second_actuation', actuationText(Number(second.value))));
    secondOn.addEventListener('change', () => setField('second_actuation', secondOn.checked ? actuationText(Number(second.value)) : SECOND_OFF));
    release.addEventListener('change', () => { if (release.value !== '') setField('release_mode', Number(release.value)); });
    rt.addEventListener('change', () => {
      const value = Math.round(Number(rt.value));
      if (value >= 1 && value <= 40) setField('adaptive_dist_10', value);
      else show();
    });
    lockColor.addEventListener('input', () => { if (profile) profile.lighting.lock_keys_color = rgbOf(lockColor.value); show(); });
    metaColor.addEventListener('input', () => { if (profile) profile.lighting.meta_keys_color = rgbOf(metaColor.value); show(); });
    confirm.addEventListener('change', show);

    function show() {
      const values = (field) => [...selected].map((hid) => profile[field][slotOf.get(hid)]);
      const none = !profile || selected.size === 0;
      for (const c of [act, secondOn, second, release, rt]) c.disabled = none;
      const a = none ? null : common(values('actuation'));
      actText.textContent = a === null ? '-' : a === MIXED ? MIXED : tenthsOf(a) === null ? a : `${a} mm`;
      if (a && a !== MIXED && tenthsOf(a) !== null) act.value = String(tenthsOf(a));
      const s = none ? null : common(values('second_actuation'));
      secondOn.checked = s !== null && s !== SECOND_OFF && s !== MIXED;
      secondOn.indeterminate = s === MIXED;
      second.disabled = none || !secondOn.checked;
      secondText.textContent = s === null || s === SECOND_OFF ? '-' : s === MIXED ? MIXED : `${s} mm`;
      if (s && s !== MIXED && tenthsOf(s) !== null) second.value = String(tenthsOf(s));
      const r = none ? null : common(values('release_mode'));
      // A mode outside the known three gets its own entry rather than reading as mixed.
      if (r !== null && r !== MIXED && ![...release.querySelectorAll('option')].some((o) => o.getAttribute('value') === String(r))) {
        release.append(el('option', { value: String(r), text: `mode ${r} (unknown)` }));
      }
      release.value = r === null || r === MIXED ? '' : String(r);
      const d = none ? null : common(values('adaptive_dist_10'));
      rt.value = d === null || d === MIXED ? '' : String(d);
      rt.placeholder = d === MIXED ? MIXED : '';
      lockColor.disabled = !profile;
      metaColor.disabled = !profile;
      if (profile) {
        lockColor.value = hexColor(profile.lighting.lock_keys_color);
        metaColor.value = hexColor(profile.lighting.meta_keys_color);
      }
      const edited = profile ? changedKeys(original, profile, analogHids) : [];
      for (const [hid, group] of picker.caps) {
        group.classList.toggle('picked', selected.has(hid));
        group.classList.toggle('edited', edited.includes(hid));
        group.setAttribute('aria-pressed', String(selected.has(hid)));
      }
      count.textContent = `${selected.size} key(s) selected`;
      changed.textContent = profile ? `${edited.length} key(s) changed against the slot as read` : 'Read a slot to start';
      confirmLabel.textContent = loadedSlot === null ? ' Read a slot first' : ` Replace slot ${loadedSlot + 1} on the keyboard`;
      liveBtn.disabled = !profile;
      confirm.disabled = !profile;
      saveBtn.disabled = !profile || !confirm.checked;
    }

    async function run(work) {
      for (const c of controls) c.disabled = true;
      try {
        await work();
      } catch (e) {
        result.textContent = `failed: ${e.message}`;
      } finally {
        for (const c of controls) c.disabled = false;
        show();
      }
    }

    function readSlot() {
      return run(async () => {
        const slot = Number(slotPick.value);
        const reply = await send(token, `/api/keyboard/profile?slot=${slot}`);
        original = reply.profile;
        profile = JSON.parse(JSON.stringify(reply.profile));
        loadedSlot = slot;
        confirm.checked = false;
        output.hidden = true;
        picker.select([]);
        result.textContent = `slot ${slot + 1} read`;
      });
    }

    function applyLive() {
      return run(async () => {
        const body = liveBody(profile, analogHids);
        if (!body) throw new Error('a key holds an actuation outside 0.1-4.0 mm: live apply needs a distance on every key');
        await send(token, '/api/keyboard/actuation', body);
        result.textContent = `actuation sent for ${Object.keys(body.keys).length} keys. ssgg does not save this; whether the keyboard keeps it is untested [EXPERIMENTAL]`;
      });
    }

    function save() {
      return run(async () => {
        const slot = loadedSlot;
        const armed = confirm.checked;
        // One tick arms one write, also when the call fails.
        confirm.checked = false;
        const reply = await send(token, '/api/keyboard/profile', { slot, profile, original, confirm: armed });
        output.textContent = [reply.stdout, reply.stderr].filter(Boolean).join('\n') || '(no output)';
        output.hidden = false;
        const stopped = reply.effect_stopped ? ' The lighting effect was stopped for the write.' : '';
        if (!reply.ok) {
          const failure = reply.timed_out ? 'ssgg timed out' : `ssgg exited with code ${reply.code}`;
          throw new Error(`${failure}. If the slot was erased, restore it with: ${reply.restore}.${stopped}`);
        }
        original = JSON.parse(JSON.stringify(profile));
        result.textContent = `slot ${slot + 1} written: stored in the slot; when the keyboard starts using it is untested [EXPERIMENTAL].${stopped}`;
      });
    }

    const row = (label, id, ...nodes) => el('div', { class: 'lt-row' }, [el('label', { for: id, text: label }), ...nodes]);
    root.replaceChildren(el('div', { class: 'lt-page' }, [
      el('section', { class: 'panel lt-side' }, [
        el('h2', { text: 'On-board profile' }),
        row('Slot', 'kbSlot', slotPick),
        el('div', { class: 'btnrow' }, [button('Read slot', readSlot)]),
        el('p', { class: 'hint', text: 'Close SteelSeries GG first: it rewrites the slots. Saving runs ssgg onboard gen3-write, which backs up all five slots and checks the slot first.' }),
      ]),
      el('section', { class: 'panel lt-main' }, [
        el('h2', {}, [el('span', { text: 'Keys ' }), el('span', { class: 'tag', text: 'experimental' })]),
        picker.board,
        el('div', { class: 'lt-tools' }, [
          button('Select all', () => picker.select(slotOf.keys())),
          button('Clear selection', () => picker.select([])),
          count,
          changed,
        ]),
        result,
        output,
      ]),
      el('section', { class: 'panel lt-card' }, [
        el('h2', { text: 'Selected keys' }),
        row('Actuation', 'kbAct', act, actText),
        // A mixed checkbox shows unticked: the first click turns the second point on at the distance shown.
        row('Second point [EXPERIMENTAL]', 'kbSecondOn', secondOn, second, secondText),
        row('Release', 'kbRelease', release),
        row('Rapid Trigger (0.1 mm)', 'kbRt', rt),
        el('h2', { text: 'Profile colours' }),
        row('Lock keys', 'kbLock', lockColor),
        row('META keys', 'kbMeta', metaColor),
        caps.can_set_actuation_live ? el('div', { class: 'btnrow' }, [liveBtn]) : null,
        el('p', { class: 'hint', text: 'Apply live sends the actuation point of every key; ssgg does not save it. Everything else takes effect only when saved to the slot.' }),
        caps.can_write_profile ? el('div', { class: 'btnrow' }, [confirm, confirmLabel]) : null,
        caps.can_write_profile ? el('div', { class: 'btnrow' }, [saveBtn]) : null,
      ]),
    ]));
    show();

    shell.wireTabs(doc, tabs);
    const tab = tabs.querySelector('button[data-view="boardView"]');
    if (tab) tab.hidden = false;
    tabs.hidden = false;
    return true;
  }

  globalThis.SsggKeyboard = { actuationText, changedKeys, common, liveBody, mount, tenthsOf };

  if (typeof document !== 'undefined') mount(document).catch((e) => console.error('keyboard tab:', e));
})();
