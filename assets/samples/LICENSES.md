# Sample licenses

All bundled audio is freely licensed; nothing from Dirt-Samples is included
(that repo has no license file — individual samples are mixed-license
freesound uploads, so we do not redistribute them).

| Content | Source | License | File |
|---|---|---|---|
| `bd/ brk/ cb/ cp/ cr/ hh/ ht/ lt/ misc/ mt/ oh/ rd/ rim/ sd/ sh/ tb/` | https://github.com/tidalcycles/uzu-drumkit (strudel author's drumkit) | Unlicense (public domain) | `LICENSE-uzu-drumkit.txt` |
| `tr808/` (mapped to `808*` banks in `strudel.json`) | https://github.com/tidalcycles/sounds-tr808-fischer | CC0-1.0 (public domain) | `LICENSE-tr808-fischer.txt` |

## How strudel.cc picks instruments (mirrored here)

- **Tone default**: superdough's `defaultDefaultValues.s = 'triangle'` —
  `note("c3 e3 g3 b3")` with no `.s()` plays a **triangle oscillator**, not a
  sample. Synth waveforms: `triangle/tri`, `square/sqr`, `sawtooth/saw`,
  `sine/sin`. The sandbox implements these as native oscillators (no samples).
- **Percussion**: no default — drums come only from explicit `s("bd")` etc.,
  resolved as sample banks via `strudel.json` (this directory).
- **`gm_*` instruments** on strudel.cc come from soundfont presets
  (webaudiofontdata, MIT) — not bundled here; the sandbox covers tones with
  oscillators and drums with the banks above.

`strudel.json` maps bank name -> sample files, same format strudel uses.
