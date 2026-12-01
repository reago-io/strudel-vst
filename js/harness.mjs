// harness.mjs — shared full-script evaluation for golden tests.
// Used by Node (golden.mjs) and bundled into QuickJS (strudel.bundle.js),
// so both sides run identical JS semantics.
//
// Mirrors the strudel.cc REPL: transpile user code (double-quoted strings ->
// mini-notation m(...) calls, `label:` -> .p('label')), evaluate with all
// strudel globals in scope, collect every registered pattern plus the final
// expression, stack them, and extract MIDI note events from [start, end).
// Bare mini-notation (not valid JS) falls back to the mini path.
import * as core from '@strudel/core';
import * as miniAll from '@strudel/mini';
import * as tonal from '@strudel/tonal';
import { transpiler } from './transpiler.mjs';
import './plugin-mini.mjs';

function extractFromHaps(haps) {
  const out = [];
  for (const h of haps) {
    const v = h.value;
    if (!v || typeof v !== 'object') continue;
    let nv = v.note !== undefined ? v.note : v.n;
    // sample-only hap (e.g. s("bd")): no note — carry the sample index n
    if (nv === undefined && typeof v.s === 'string') nv = Number(v.n) || 0;
    if (nv === undefined) continue;
    let note;
    try {
      note = typeof nv === 'number' ? nv : core.noteToMidi(nv);
    } catch {
      continue;
    }
    if (typeof note !== 'number' || !Number.isFinite(note)) continue;
    const gain = v.gain !== undefined ? Number(v.gain) : 1.0;
    out.push({
      time: Number(h.part.begin),
      duration: Number(h.part.end) - Number(h.part.begin),
      note: Math.round(note),
      velocity: Math.max(1, Math.min(127, Math.round(gain * 100))),
      channel: 0,
      // strudel's `s` control: sample bank or synth name. Sample-only haps
      // (e.g. `s("bd")`) have no note and carry the sample index `n` in note.
      sound: typeof v.s === 'string' ? v.s : v.s != null ? String(v.s) : null,
    });
  }
  out.sort((a, b) => a.time - b.time);
  return out;
}

function setupScope() {
  const scope = { ...core, ...miniAll, ...tonal };
  // control params that live in the audio package; pure value annotations,
  // irrelevant to MIDI extraction
  Object.assign(scope, core.createParams('o', 'diode'));
  // network/tempo functions: no effect on note events
  scope.samples = async () => ({});
  scope.setcps = () => {};
  for (const k of Object.keys(scope)) {
    try { globalThis[k] = scope[k]; } catch {}
  }
  // collect patterns registered via .p('name') (the `$:` / `s$:` labels)
  globalThis.__collected = [];
  const Pattern = miniAll.mini('c3').constructor;
  if (!Pattern.prototype.p) {
    Pattern.prototype.p = function () { globalThis.__collected.push(this); return this; };
  }
}

export function runScript(code, start, end) {
  // bare mini-notation is not valid JS — the transpiler would reject it
  let output;
  try {
    output = transpiler(code, { wrapAsync: false }).output;
  } catch {
    return extractFromHaps(miniAll.mini(code).note().queryArc(0, end - start));
  }

  setupScope();
  let result;
  try {
    result = new Function(output)();
  } catch {
    // evaluated as JS but references undefined names (e.g. bare `c3*4`):
    // treat as bare mini-notation
    return extractFromHaps(miniAll.mini(code).note().queryArc(0, end - start));
  }
  const all = [...globalThis.__collected, result].filter(
    (x) => x && typeof x.queryArc === 'function',
  );
  const stacked = all.length > 1 ? core.stack(...all) : all[0] || core.silence();
  return extractFromHaps(stacked.queryArc(0, end - start));
}
