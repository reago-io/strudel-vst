import { note, s, sound } from '@strudel/core';
import { mini } from '@strudel/mini';
const ser = (o) => JSON.stringify(o, (k, v) => typeof v === 'bigint' ? Number(v) : v);
// how do controls appear?
const p = note('c3 e3 g3 b3');
for (const h of p.queryArc(0, 1)) console.log('note:', ser(h.value), ser(h.part));
const q = sound('bd sd');
for (const h of q.queryArc(0, 1)) console.log('sound:', ser(h.value));
// combined
const r = note('c3 e3').s('sawtooth');
for (const h of r.queryArc(0, 1)) console.log('combo:', ser(h.value));
