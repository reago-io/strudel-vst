import * as core from '@strudel/core';
import * as miniAll from '@strudel/mini';
const mini = miniAll.mini;
import { transpiler } from './transpiler.mjs';
import './plugin-mini.mjs';
import '@strudel/tonal';

const script = process.argv[2];
const scope = { ...core, ...miniAll };
import * as tonal from '@strudel/tonal';
Object.assign(scope, tonal);
Object.assign(scope, core.createParams('o', 'diode'));
scope.samples = async () => ({});
scope.setcps = () => {};
for (const k of Object.keys(scope)) { try { globalThis[k] = scope[k]; } catch {} }

const { output } = transpiler(script, { wrapAsync: true });
globalThis.__collected = [];
const Pattern = mini('c3').constructor;
if (!Pattern.prototype.p) {
  Pattern.prototype.p = function () { globalThis.__collected.push(this); return this; };
}
const result = await (0, eval)(output);
console.log('return ctor:', result && result.constructor && result.constructor.name);
console.log('collected:', globalThis.__collected.length);
const all = [...globalThis.__collected, result].filter(x => x && typeof x.queryArc === 'function');
const stacked = all.length > 1 ? core.stack(...all) : all[0];
const haps = stacked.queryArc(0, 2);
console.log('haps:', haps.length);
for (const h of haps.slice(0, 8)) console.log(+Number(h.part.begin).toFixed(3), JSON.stringify(h.value).slice(0, 90));
