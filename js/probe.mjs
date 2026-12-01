import { mini } from '@strudel/mini';
import { Pattern, queryArc } from '@strudel/core';
const p = mini('bd sd, hh*8');
console.log('pattern type:', p.constructor.name);
const haps = p.queryArc(0, 2);
for (const h of haps) {
  console.log('hap:', JSON.stringify({ value: h.value, whole: h.whole, part: h.part, context: h.context?.locations?.length }));
  console.log('  value keys:', Object.keys(h.value ?? {}));
  console.log('  value:', JSON.stringify(h.value));
}
