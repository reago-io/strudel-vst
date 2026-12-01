import { note, noteToMidi } from '@strudel/core';
import { mini } from '@strudel/mini';
const ser = (o) => JSON.stringify(o, (k, v) => typeof v === 'bigint' ? Number(v) : v);
// mini with note: does mini parse note names into numbers?
const p = mini('c3 e3 g3');
for (const h of p.queryArc(0, 1)) console.log('mini c3:', ser(h.value));
// note() then query - value is object {note: 'c3 e3...'} because note() wraps whole pattern?
const q = note('c3').queryArc(0, 1);
for (const h of q) console.log('note c3 hap:', ser(h.value));
// try .fmap with proper value
const r = note('c3 e3').fmap((v) => v); 
for (const h of r.queryArc(0,1)) console.log('fmap identity:', ser(h.value));
