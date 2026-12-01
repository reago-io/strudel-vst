import { mini } from '@strudel/mini';
const p = mini('bd sd, hh*8');
console.log('ctor:', p.constructor.name);
const haps = p.queryArc(0, 2);
for (const h of haps.slice(0, 6)) {
  console.log(JSON.stringify({ value: h.value, part: h.part, whole: h.whole }));
}
