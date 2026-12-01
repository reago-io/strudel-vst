import { note, toMidi } from '@strudel/core';
import { mini } from '@strudel/mini';
const ser = (o) => JSON.stringify(o, (k, v) => typeof v === 'bigint' ? Number(v) : v);
console.log('toMidi c3:', toMidi ? toMidi('c3') : 'n/a');
const p = note('c3 e3 g3 b3');
for (const h of p.queryArc(0, 1)) console.log('hap value:', ser(h.value), 'part:', ser(h.part));
// maybe value has .value or pattern of numbers after .fmap?
import * as core from '@strudel/core';
console.log('exports sample:', Object.keys(core).filter(k => /midi|note|freq/i.test(k)));
