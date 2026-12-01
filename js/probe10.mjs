import { note, noteToMidi, seq, silence } from '@strudel/core';
const ser = (o) => JSON.stringify(o, (k, v) => typeof v === 'bigint' ? Number(v) : v);
// note('c3 e3') as control: query the control pattern directly
const p = note('c3 e3 g3 b3');
// h.value is {note: 'c3 e3 g3 b3'} - the whole string? that means note() applies to whole pattern not per step
// try seq
const q = seq('c3', 'e3', 'g3');
for (const h of q.queryArc(0, 1)) console.log('seq:', ser(h.value));
// The right way: mini('c3 e3').note() ?
import { mini } from '@strudel/mini';
const m = mini('c3 e3 g3').note();
for (const h of m.queryArc(0, 1)) console.log('mini.note:', ser(h.value), ser(h.part));
