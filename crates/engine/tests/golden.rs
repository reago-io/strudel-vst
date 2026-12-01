//! Golden tests: the Rust engine (QuickJS + bundled Strudel) must produce
//! byte-identical MIDI events to Node running the same @strudel packages.

use std::process::Command;
use strudel_engine::{Engine, MidiEvent};

fn node_golden(code: &str, start: f64, end: f64) -> Vec<MidiEvent> {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let script = format!("{}/../../js/golden.mjs", manifest);
    let out = Command::new("node")
        .arg(&script)
        .arg(code)
        .arg(start.to_string())
        .arg(end.to_string())
        .output()
        .expect("failed to run node golden.mjs — is node on PATH?");
    assert!(out.status.success(), "node failed: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    // Node prints strudel's banner lines before the JSON; take the last line.
    let json = stdout.lines().last().unwrap();
    serde_json::from_str(json).expect("parse node golden json")
}

fn assert_golden(code: &str, start: f64, end: f64) {
    let engine = Engine::new().expect("engine init");
    let rust = engine.query(code, start, end).expect("rust query");
    let node = node_golden(code, start, end);
    assert_eq!(rust, node, "engine output diverged from Node for {:?}", code);
}

#[test]
fn golden_simple_notes() {
    assert_golden("c3 e3 g3", 0.0, 1.0);
}

#[test]
fn golden_four_notes_two_cycles() {
    assert_golden("c3 e3 g3 b3", 0.0, 2.0);
}

#[test]
fn golden_repetition() {
    assert_golden("c3*4", 0.0, 1.0);
}

#[test]
fn golden_polyphony() {
    assert_golden("[c3 e3, g3 b3]", 0.0, 1.0);
}

#[test]
fn golden_slow() {
    assert_golden("c3 e3 g3 b3", 0.0, 4.0);
}

#[test]
fn golden_window_offset() {
    // query a window that starts mid-pattern
    assert_golden("c3 e3 g3 b3", 1.0, 2.0);
}

// Full strudel scripts (as used on strudel.cc), evaluated through the
// transpiling REPL path on both sides. Compared over [0, 2) cycles.
const SCRIPT_1: &str = r#"
$: n("<0 6 10 14 4>*16").add("<0 4 3 6>*2")
  .scale("d:phrygian").s("triangle").pan(rand)
  .delay(.5).gain(1).o(5).dec(.1)

$: note("<7@4 15@2 10@2>".add(24))
   .detune(.7)
   .s("supersaw")
   .diode("1:1").o(4)

s$: note("<g4 f4 g5 g4 g4 f4 d5 g4 g4!2 d5 g4 g4 f4 d5>*8")
  .s("piano").delay(.6)
"#;

// Note: the `(❤️ 5>,8)` bjorklund ornament in the original uses an emoji
// placeholder that the published mini grammar rejects; normalized to the
// equivalent comma form `(5,8)` (same rhythm — the pulse token is
// non-numeric either way). Everything else is verbatim.
const SCRIPT_2: &str = r#"
samples('github:eddyflux/crate')
setcps(.75)
let chords = chord("<Bbm9 Fm9>/4").dict('ireal')
stack(
  stack( // DRUMS
    s("bd").struct("<[x*<1 2> [~@3 x]] x>"),
    s("~ [rim, sd:<2 3>]").room("<0 .2>"),
    n("[0 <1 3>]*<2!3 4>").s("hh"),
    s("rd:<1!3 2>*2").mask("<0 0 1 1>/16").gain(.5)
  ).bank('crate')
  .mask("<[0 1] 1 1 1>/16".early(.5))
  , // CHORDS
  chords.offset(-1).voicing().s("gm_epiano1:1")
  .phaser(4).room(.5)
  , // MELODY
  n("<0!3 1*2>").set(chords).mode("root:g2")
  .voicing().s("gm_acoustic_bass"),
  chords.n("[0 <4 3 <2 5>>*2](5,8)")
  .anchor("D5").voicing()
  .segment(4).clip(rand.range(.4,.8))
  .room(.75).shape(.3).delay(.25)
  .fm(sine.range(3,8).slow(8))
  .lpf(sine.range(500,1000).slow(8)).lpq(5)
  .rarely(ply("2")).chunk(4, fast(2))
  .gain(perlin.range(.6, .9))
  .mask("<0 1 1 0>/16")
)
.late("[0 .01]*4").late("[0 .01]*2").size(4)
"#;

fn assert_golden_script(code: &str, start: f64, end: f64) {
    let engine = Engine::new().expect("engine init");
    let rust = engine.query_script(code, start, end).expect("rust query_script");
    let node = node_golden(code, start, end);
    assert_eq!(rust, node, "engine output diverged from Node for script ({} events vs {})", rust.len(), node.len());
}

#[test]
fn golden_full_script_1() {
    assert_golden_script(SCRIPT_1, 0.0, 2.0);
}

#[test]
fn golden_full_script_2() {
    assert_golden_script(SCRIPT_2, 0.0, 1.0);
}
