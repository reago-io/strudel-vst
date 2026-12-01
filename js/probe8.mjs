import { note, noteToMidi, valueToMidi } from '@strudel/core';
const ser = (o) => JSON.stringify(o, (k, v) => typeof v === 'bigint' ? Number(v) : v);
// apply noteToMidi inside pattern
const p = note('c3 e3 g3 b3').fmap(v => noteToMidi(v));
for (const h of p.queryArc(0, 1)) console.log('mapped:', ser(h.value), ser(h.part));
// valueToMidi directly
console.log('valueToMidi c3:', valueToMidi('c3'));
