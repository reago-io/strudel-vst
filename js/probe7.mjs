import { note, noteToMidi, valueToMidi } from '@strudel/core';
const ser = (o) => JSON.stringify(o, (k, v) => typeof v === 'bigint' ? Number(v) : v);
console.log('noteToMidi c3:', noteToMidi('c3'), 'e3:', noteToMidi('e3'), 'a4:', noteToMidi('a4'));
const p = note('c3 e3 g3 b3');
for (const h of p.queryArc(0, 1)) console.log('hap:', ser(h.value), ser(h.part));
