import { mini } from '@strudel/mini';
const ser = (o) => JSON.stringify(o, (k, v) => typeof v === 'bigint' ? v.toString() + 'n' : v);
const p = mini('bd sd, hh*8');
const haps = p.queryArc(0, 1);
for (const h of haps.slice(0, 10)) {
  console.log(ser({ value: h.value, part: h.part, whole: h.whole }));
}
console.log('--- with note ---');
const q = mini('c3 e3 g3').note ? mini('c3 e3 g3') : null;
const p2 = mini('c3 e3 g3');
for (const h of p2.queryArc(0, 1).slice(0, 5)) console.log(ser({ value: h.value, part: h.part }));
