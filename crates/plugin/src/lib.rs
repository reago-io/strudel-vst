//! strudel-plugin: Strudel live-coding MIDI generator for DAWs.
//!
//! Stage 1 (M3): MIDI-out only. The DAW supplies the instrument; this plugin
//! emits note on/off on a configurable channel, scheduled against the host
//! transport over a configurable number of bars. The script lives in the
//! plugin state chunk (saved with the DAW project).
//!
//! Architecture (D7): a dedicated engine thread evaluates the debounced
//! script with the embedded QuickJS Strudel engine and pushes events into a
//! lock-free ring; the audio thread reads the ring and emits MIDI with
//! sample-accurate offsets. JS never runs on the audio thread; a JS error
//! keeps the last-good pattern playing.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_queue::SegQueue;
use truce::prelude::*;
use truce_core::editor::PluginContext;
use truce_egui::EguiEditor;

use strudel_engine::{Engine, MidiEvent};

// ---------------------------------------------------------------------------
// Shared state between engine thread, audio thread, and UI
// ---------------------------------------------------------------------------

/// One MIDI note to emit, with absolute time in beats from transport start.
#[derive(Clone, Copy)]
struct OutNote {
    at_beats: f64,
    dur_beats: f64,
    note: u8,
    vel: u8,
    channel: u8,
}

struct Shared {
    /// Script text from the editor (UI writes, engine thread reads).
    pending_code: Mutex<String>,
    /// Latest good events for the current window, in cycles relative to window start.
    current: Mutex<Vec<MidiEvent>>,
    /// Last JS error, if any.
    last_error: Mutex<Option<String>>,
    /// Window length in cycles that the engine thread evaluates.
    window_cycles: Mutex<f64>,
    /// Queue of notes to emit (audio thread drains). Notes carry ABSOLUTE beat times.
    out: SegQueue<OutNote>,
    /// Playhead in beats (audio thread writes, UI reads).
    playhead_beats: AtomicU64, // fixed-point beats * 1000
    /// Current window start in CYCLES (audio thread writes, engine thread reads).
    /// Engine re-evaluates when this changes or when code changes.
    window_start_cycles: AtomicU64, // fixed-point cycles * 1000
    /// Transport tempo seen by the audio thread (for UI display).
    tempo: Mutex<f64>,
}

impl Shared {
    fn new() -> Self {
        Self {
            pending_code: Mutex::new("c3 e3 g3 b3".to_string()),
            current: Mutex::new(Vec::new()),
            last_error: Mutex::new(None),
            window_cycles: Mutex::new(4.0),
            out: SegQueue::new(),
            playhead_beats: AtomicU64::new(0),
            window_start_cycles: AtomicU64::new(0),
            tempo: Mutex::new(120.0),
        }
    }
}


static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

fn shared() -> Arc<Shared> {
    SHARED.get().expect("shared init").clone()
}

// ---------------------------------------------------------------------------
// Engine thread: debounce + evaluate + push notes into the ring
// ---------------------------------------------------------------------------

fn engine_thread(shared: Arc<Shared>) {
    let mut last_code = String::new();
    let mut last_window_start = -1.0f64; // cycles
    let mut last_eval = Instant::now() - Duration::from_secs(10);
    loop {
        thread::sleep(Duration::from_millis(50));
        let code = shared.pending_code.lock().unwrap().clone();
        let window = *shared.window_cycles.lock().unwrap();
        let ws_cycles = shared.window_start_cycles.load(Ordering::Relaxed) as f64 / 1000.0;
        let code_changed = code != last_code;
        let window_changed = (ws_cycles - last_window_start).abs() > 1e-6;
        if (code_changed || window_changed) && last_eval.elapsed() >= Duration::from_millis(400) {
            last_code = code.clone();
            last_window_start = ws_cycles;
            last_eval = Instant::now();
            // Query events for [ws_cycles, ws_cycles + window) — absolute cycle times.
            // Engine returns times relative to query start, so ev.time is already
            // in [ws_cycles, ws_cycles+window); multiply by beats_per_cycle for absolute beats.
            match Engine::new().and_then(|e| e.query_script(&code, ws_cycles, ws_cycles + window)) {
                Ok(events) => {
                    *shared.last_error.lock().unwrap() = None;
                    let beats_per_cycle = 4.0;
                    for ev in &events {
                        // Shim returns times in [0, window) — add ws_cycles for absolute cycles.
                        shared.out.push(OutNote {
                            at_beats: (ws_cycles + ev.time) * beats_per_cycle, // absolute beats
                            dur_beats: ev.duration * beats_per_cycle,
                            note: ev.note,
                            vel: ev.velocity,
                            channel: 0,
                        });
                    }
                    *shared.current.lock().unwrap() = events;
                }
                Err(e) => {
                    *shared.last_error.lock().unwrap() = Some(e.to_string());
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

#[derive(Params)]
pub struct StrudelParams {
    #[param(name = "Channel", range = "linear(1, 16)", default = 1.0, )]
    pub channel: FloatParam,

    #[param(name = "Bars", range = "linear(1, 16)", default = 4.0, )]
    pub bars: FloatParam,

    #[param(name = "Root", range = "linear(-24, 24)", default = 0.0, unit = "st")]
    pub root: FloatParam,
}

pub struct Strudel;

pub struct StrudelState {
    shared: Arc<Shared>,
    /// Beat position at the start of the current block.
    block_start_beats: f64,
    /// Events already emitted for the current window (to avoid duplicates
    /// when the engine re-evals mid-window). Keyed by (at_beats, note).
    emitted: Vec<(f64, u8)>,
    /// Window start in beats for the current pattern.
    window_start_beats: f64,
}

impl Default for StrudelState {
    fn default() -> Self {
        Self {
            shared: Arc::new(Shared::new()),
            block_start_beats: 0.0,
            emitted: Vec::new(),
            window_start_beats: 0.0,
        }
    }
}

impl PluginLogic for Strudel {
    type Params = StrudelParams;
    type DspState = StrudelState;

    fn bus_layouts() -> Vec<BusLayout> {
        // Instrument shape: stereo audio out (silent pass-through) + MIDI out.
        // Live lists VST3 instruments under Instruments and allows them on MIDI
        // tracks; a pure note-effect (0 audio buses) is not shown by Live.
        BusLayout::stereo_and_mono_output()
    }

    fn init(_params: &StrudelParams, _cx: &InitContext) -> StrudelState {
        let shared = Arc::new(Shared::new());
        let _ = SHARED.set(shared.clone());
        let thread_shared = shared.clone();
        thread::spawn(move || engine_thread(thread_shared));
        StrudelState {
            shared,
            block_start_beats: 0.0,
            emitted: Vec::new(),
            window_start_beats: 0.0,
        }
    }

    fn reset(state: &mut StrudelState, _params: &StrudelParams, _config: &AudioConfig) {
        state.block_start_beats = 0.0;
        state.emitted.clear();
        state.window_start_beats = 0.0;
    }

    fn process(
        state: &mut StrudelState,
        params: &StrudelParams,
        buffer: &mut AudioBuffer,
        _events: &EventList,
        context: &mut ProcessContext,
    ) -> ProcessStatus {
        let sr = context.sample_rate;
        let n = buffer.num_samples();
        let transport = context.transport;

        *state.shared.tempo.lock().unwrap() = transport.tempo;

        // Map transport position to beats. position_beats is absolute beats
        // from project start; we schedule relative to the window start.
        let pos_beats = if transport.playing {
            transport.position_beats
        } else {
            state.block_start_beats
        };
        state
            .shared
            .playhead_beats
            .store((pos_beats * 1000.0) as u64, Ordering::Relaxed);

        let channel = (params.channel.read() as u8).saturating_sub(1).min(15);
        let bars = params.bars.read().max(1.0) as f64;
        let root = params.root.read() as i32;
        *state.shared.window_cycles.lock().unwrap() = bars;

        let beats_per_cycle = 4.0; // 4/4 assumption for M3
        let window_beats = bars * beats_per_cycle;
        let block_start = pos_beats;
        let block_end = pos_beats + (n as f64 / sr) * transport.tempo / 60.0;

        // Window anchored at the bar boundary containing block_start.
        let window_start = (block_start / beats_per_cycle).floor() * beats_per_cycle;
        let window_start_cycles = window_start / beats_per_cycle;
        // Publish to engine thread so it re-evaluates when the window advances.
        state
            .shared
            .window_start_cycles
            .store((window_start_cycles * 1000.0) as u64, Ordering::Relaxed);
        if (window_start - state.window_start_beats).abs() > 1e-9 {
            state.window_start_beats = window_start;
            state.emitted.clear();
        }

        // While the transport is stopped, freeze scheduling: emit nothing and
        // don't advance the block clock. Hosts still route a plugin's MIDI out
        // when stopped, so emitting here would sound notes with transport parked.
        if !transport.playing {
            for ch in 0..buffer.channels() {
                let (inp, out) = buffer.io(ch);
                for i in 0..n {
                    out[i] = inp[i];
                }
            }
            return ProcessStatus::Normal;
        }

        // Drain the ring: notes carry ABSOLUTE beat times. Emit those in [block_start, block_end).
        // Pop ALL notes, emit the ones in-window, push back the future ones (preserving order).
        let mut future: Vec<OutNote> = Vec::new();
        while let Some(note) = state.shared.out.pop() {
            let at = note.at_beats; // absolute
            if at >= block_end {
                future.push(note); // not yet — keep for later blocks
                continue;
            }
            if at + note.dur_beats <= block_start {
                continue; // already past — discard
            }
            let note_num = (note.note as i32 + root).clamp(0, 127) as u8;
            let key = (at, note_num);
            if state.emitted.contains(&key) {
                continue;
            }
            state.emitted.push(key);

            let offset_on = (((at - block_start) * 60.0 / transport.tempo) * sr) as u32;
            let offset_on = offset_on.min(n.saturating_sub(1) as u32);
            context.output_events.push(Event::new(
                offset_on,
                EventBody::NoteOn {
                    group: 0,
                    channel,
                    note: note_num,
                    velocity: note.vel,
                },
            ));
            let off_beats = at + note.dur_beats;
            let offset_off = (((off_beats - block_start) * 60.0 / transport.tempo) * sr) as u32;
            let offset_off = offset_off.min(n.saturating_sub(1) as u32);
            context.output_events.push(Event::new(
                offset_off,
                EventBody::NoteOff {
                    group: 0,
                    channel,
                    note: note_num,
                    velocity: 0,
                },
            ));
        }
        // Push future notes back in order (they were popped in FIFO order).
        for note in future {
            state.shared.out.push(note);
        }

        // Pass audio through untouched (MIDI generator; audio is silent).
        for ch in 0..buffer.channels() {
            let (inp, out) = buffer.io(ch);
            for i in 0..n {
                out[i] = inp[i];
            }
        }

        state.block_start_beats = block_end;
        ProcessStatus::Normal
    }

    fn save_state(state: &StrudelState) -> Vec<u8> {
        let code = state.shared.pending_code.lock().unwrap().clone();
        serde_json::to_vec(&code).unwrap_or_default()
    }

    fn load_state(state: &mut StrudelState, data: &[u8]) -> Result<(), StateLoadError> {
        if let Ok(code) = serde_json::from_slice::<String>(data) {
            *state.shared.pending_code.lock().unwrap() = code;
        }
        Ok(())
    }

    fn editor(params: Arc<StrudelParams>) -> Box<dyn Editor> {
        EguiEditor::new(params, (800, 560), plugin_ui)
            .with_visuals(truce_egui::theme::dark())
            .resizable(true)
            .into_editor()
    }
}

// ---------------------------------------------------------------------------
// UI
// ---------------------------------------------------------------------------

fn plugin_ui(ui: &mut egui::Ui, state: &PluginContext<StrudelParams>) {
    let shared = shared();

    egui::Panel::top("params").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Strudel MIDI-out");
            ui.separator();
            ui.label(format!(
                "ch {} · bars {} · root {:+}",
                state.params().channel.read() as u8,
                state.params().bars.read() as u8,
                state.params().root.read() as i32,
            ));
            ui.separator();
            ui.label(format!("tempo {:.1} · pos {:.2} beats", *shared.tempo.lock().unwrap(), shared.playhead_beats.load(Ordering::Relaxed) as f64 / 1000.0));
        });
    });

    egui::Panel::left("editor").show(ui, |ui| {
        ui.heading("Pattern");
        let mut code = shared.pending_code.lock().unwrap().clone();
        if strudel_editor::code_editor(ui, &mut code) {
            *shared.pending_code.lock().unwrap() = code;
        }
        strudel_editor::service_clipboard_output(ui);
        if let Some(err) = shared.last_error.lock().unwrap().as_ref() {
            ui.colored_label(egui::Color32::from_rgb(255, 90, 90), format!("error: {}", err));
        } else {
            ui.colored_label(egui::Color32::from_rgb(120, 220, 120), "ok — last good pattern playing");
        }
    });

    egui::CentralPanel::default().show(ui, |ui| {
        ui.heading("Piano roll (current window)");
        let events = shared.current.lock().unwrap().clone();
        let bars = *shared.window_cycles.lock().unwrap();
        let playhead = shared.playhead_beats.load(Ordering::Relaxed) as f64 / 1000.0;
        // convert beats→cycles for the roll (4 beats per cycle)
        let roll_events: Vec<MidiEvent> = events
            .iter()
            .map(|e| MidiEvent {
                time: e.time,
                duration: e.duration,
                note: e.note,
                velocity: e.velocity,
                channel: e.channel,
                sound: e.sound.clone(),
            })
            .collect();
        strudel_editor::piano_roll(ui, &roll_events, 0.0, bars, playhead / 4.0);
    });
}

truce::plugin! {
    logic: Strudel,
    params: StrudelParams,
}
