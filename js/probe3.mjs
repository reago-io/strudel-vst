import { mini } from '@strudel/mini';
const p = mini('bd sd, hh*8');
console.log('ctor:', p.constructor.name);
const haps = p.queryArc(0, 2);
console.log('n haps:', haps.length);
for (const h of haps.slice(0, 8)) {
  console.log(JSON.stringify({ value: h.value, part: h.part, whole: h.whole }));
}
