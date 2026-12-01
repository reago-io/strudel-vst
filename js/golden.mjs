// golden.mjs — Node ground-truth runner (canonical @strudel evaluation).
// Usage: node golden.mjs '<strudel code>' <start> <end>
// Prints JSON array of MIDI events (only line on stdout).
const origLog = console.log;
console.log = () => {};
const { runScript } = await import('./harness.mjs');
console.log = origLog;

const [code, startS, endS] = process.argv.slice(2);
const out = runScript(code, Number(startS), Number(endS));
console.log(JSON.stringify(out));
