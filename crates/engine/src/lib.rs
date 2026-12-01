//! strudel-engine: runs the real Strudel pattern engine inside QuickJS and
//! extracts MIDI events from patterns.

use rquickjs::{Context, Runtime};
use serde::{Deserialize, Serialize};

/// One extracted MIDI note event. Times are in cycles relative to the query start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MidiEvent {
    pub time: f64,
    pub duration: f64,
    pub note: u8,
    pub velocity: u8,
    pub channel: u8,
    /// The strudel `s` control (sample bank / synth name), if the hap had one.
    /// Sample-only haps (no note, e.g. `s("bd")`) carry the sample index `n`
    /// in `note` instead of a MIDI pitch.
    #[serde(default)]
    pub sound: Option<String>,
}

/// JS shim: evaluate mini-notation, query [start, end), return JSON events.
/// NOTE: Strudel's queryArc(a, b) returns haps whose part times are absolute
/// cycle times offset by `a` (i.e. in [a, a+b)), so we subtract `start`.
const SHIM: &str = r#"
function __strudelQuery(code, start, end) {
  const p = __strudel.mini(code).note();
  const haps = p.queryArc(0, end - start);
  const out = [];
  for (const h of haps) {
    const v = h.value;
    if (!v || typeof v !== 'object') continue;
    let nv = v.note !== undefined ? v.note : v.n;
    if (nv === undefined && typeof v.s === 'string') nv = Number(v.n) || 0;
    if (nv === undefined) continue;
    let note;
    if (typeof nv === 'number' && Number.isFinite(nv)) note = nv;
    else { try { note = __strudel.noteToMidi(nv); } catch { continue; } }
    if (typeof note !== 'number' || !Number.isFinite(note)) continue;
    const part = h.part;
    const num = (f) => Number(f);
    const gain = v.gain !== undefined ? Number(v.gain) : 1.0;
    out.push({
      time: num(part.begin),
      duration: num(part.end) - num(part.begin),
      note: Math.round(note),
      velocity: Math.max(1, Math.min(127, Math.round(gain * 100))),
      channel: 0,
      sound: typeof v.s === 'string' ? v.s : (v.s !== undefined && v.s !== null ? String(v.s) : null),
    });
  }
  out.sort((a, b) => a.time - b.time);
  return JSON.stringify(out);
}
function __strudelQueryScript(code, start, end) {
  return __strudel.runScriptJson(code, start, end);
}
"#;

pub struct Engine {
    ctx: Context,
}

impl Engine {
    pub fn new() -> Result<Self, Error> {
        let runtime = Runtime::new().map_err(Error::Js)?;
        // QuickJS's default stack (~256KB) overflows on deeply chained strudel
        // patterns (long effect chains recurse per wrapper); V8 tolerates them.
        // Raise to 16MB so full scripts behave like the Node engine.
        runtime.set_max_stack_size(16 * 1024 * 1024);
        let ctx = Context::full(&runtime).map_err(Error::Js)?;
        ctx.with(|ctx| {
            ctx.eval::<(), _>(r#"var performance = { now: () => Date.now() }; var console = { log: function(){}, warn: function(){}, error: function(){} };"#)
                .map_err(Error::Js)?;
            let bundle = include_str!("../../../js/strudel.bundle.js");
            if let Err(e) = ctx.eval::<(), _>(bundle) {
                let msg = {
                    let caught = ctx.catch();
                    if let Some(obj) = caught.as_object() {
                        let name: String = obj.get("name").unwrap_or_default();
                        let message: String = obj.get("message").unwrap_or_default();
                        format!("{}: {}", name, message)
                    } else {
                        format!("{}", e)
                    }
                };
                return Err(Error::Init(format!("bundle load: {}", msg)));
            }
            ctx.eval::<(), _>(SHIM)
                .map_err(|e| Error::Init(format!("shim load: {}", e)))?;
            Ok::<(), Error>(())
        })?;
        Ok(Self { ctx })
    }

    /// Evaluate a mini-notation string and extract MIDI events in [start, end) cycles.
    /// Returned event times are relative to `start`.
    pub fn query(&self, code: &str, start: f64, end: f64) -> Result<Vec<MidiEvent>, Error> {
        let code = code.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        let script = format!("__strudelQuery(\"{}\", {}, {})", code, start, end);
        self.ctx.with(|ctx| {
            let json: String = ctx.eval(script.as_str()).map_err(Error::Js)?;
            serde_json::from_str(&json).map_err(Error::Json)
        })
    }

    /// Evaluate a full strudel script (transpiled like the strudel.cc REPL) and
    /// extract MIDI events in [start, end). Returned times are relative to `start`.
    pub fn query_script(&self, code: &str, start: f64, end: f64) -> Result<Vec<MidiEvent>, Error> {
        let code = code.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        let script = format!("__strudelQueryScript(\"{}\", {}, {})", code, start, end);
        self.ctx.with(|ctx| {
            let json: String = ctx.eval(script.as_str()).map_err(Error::Js)?;
            serde_json::from_str(&json).map_err(Error::Json)
        })
    }
}

#[derive(Debug)]
pub enum Error {
    Js(rquickjs::Error),
    Init(String),
    Json(serde_json::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Js(e) => write!(f, "js error: {}", e),
            Error::Init(s) => write!(f, "init error: {}", s),
            Error::Json(e) => write!(f, "json error: {}", e),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_notes_from_mini_notation() {
        let engine = Engine::new().expect("engine init");
        let events = engine.query("c3 e3 g3", 0.0, 1.0).expect("query");
        eprintln!("events: {:?}", events);
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].note, 48);
        assert_eq!(events[1].note, 52);
        assert_eq!(events[2].note, 55);
        assert!((events[0].time - 0.0).abs() < 1e-9);
        assert!((events[0].duration - 1.0 / 3.0).abs() < 1e-9);
        assert!((events[2].time - 2.0 / 3.0).abs() < 1e-9);
    }
}
