import { mini } from '@strudel/mini';
import * as core from '@strudel/core';
export { mini };
export const noteToMidi = core.noteToMidi;
export const valueToMidi = core.valueToMidi;
export const isNote = core.isNote;
export const freqToMidi = core.freqToMidi;
import { runScript } from './harness.mjs';
export const runScriptJson = (code, start, end) => JSON.stringify(runScript(code, start, end));
