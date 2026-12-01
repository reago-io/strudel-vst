//! strudel-sandbox: standalone app combining the Strudel engine, a sample-based
//! synth voice, an egui editor, a piano roll, and a live ground-truth panel.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};


use truce::prelude::*;
use truce_core::editor::PluginContext;
use truce_egui::EguiEditor;

use strudel_engine::{Engine, MidiEvent};

// ---------------------------------------------------------------------------
// Sampler
// ---------------------------------------------------------------------------

struct WavSample {
    data: Vec<f32>,
    rate: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Wave {
    Triangle,
    Square,
    Sawtooth,
    Sine,
}

impl Wave {
    /// strudel/superdough synth names (superdough synth.mjs waveforms + aliases).
    /// superdough's default `s` is 'triangle'.
    fn parse(bank: &str) -> Option<Wave> {
        match bank.to_ascii_lowercase().as_str() {
            "triangle" | "tri" => Some(Wave::Triangle),
            "square" | "sqr" => Some(Wave::Square),
            "sawtooth" | "saw" => Some(Wave::Sawtooth),
            "sine" | "sin" => Some(Wave::Sine),
            _ => None,
        }
    }

    fn sample(&self, phase: f64) -> f32 {
        let p = phase - phase.floor();
        match self {
            Wave::Triangle => (4.0 * (p - 0.5).abs() - 1.0) as f32,
            Wave::Square => (if p < 0.5 { 1.0 } else { -1.0 }) as f32,
            Wave::Sawtooth => (2.0 * p - 1.0) as f32,
            Wave::Sine => (2.0 * std::f64::consts::PI * p).sin() as f32,
        }
    }
}

enum VoiceSrc {
    Sample(Arc<WavSample>),
    Osc(Wave, f64), // waveform, frequency in Hz
}

struct Voice {
    src: VoiceSrc,
    pos: f64,
    rate: f64,
    gain: f64,
    pan: f64,
    cutoff: f64,
    lp_state: f64,
    remaining: f64,
    /// samples to wait before the voice starts (sample-accurate scheduling)
    delay: usize,
}

impl Voice {
    fn render(&mut self, out_l: &mut [f32], out_r: &mut [f32], sample_rate: f64) {
        let n = out_l.len();
        let alpha = (self.cutoff * 20.0).min(1.0);
        for i in 0..n {
            if self.delay > 0 {
                self.delay -= 1;
                continue;
            }
            if self.remaining <= 0.0 {
                continue;
            }
            let s = match &self.src {
                VoiceSrc::Sample(sample) => {
                    if self.pos >= sample.data.len() as f64 {
                        0.0
                    } else {
                        let src_rate = sample.rate as f64;
                        let step = self.rate * src_rate / sample_rate;
                        let idx = self.pos as usize;
                        let frac = self.pos - idx as f64;
                        let s0 = sample.data[idx];
                        let s1 = sample.data.get(idx + 1).copied().unwrap_or(0.0);
                        self.pos += step;
                        s0 + (s1 - s0) * frac as f32
                    }
                }
                VoiceSrc::Osc(wave, freq) => {
                    let s = wave.sample(self.pos);
                    self.pos += freq / sample_rate;
                    s
                }
            };
            self.lp_state += alpha * (s as f64 - self.lp_state);
            let v = self.lp_state as f32 * self.gain as f32;
            let l = v * (1.0 - self.pan.max(0.0)) as f32;
            let r = v * (1.0 + self.pan.min(0.0)) as f32;
            out_l[i] += l;
            out_r[i] += r;
            self.remaining -= 1.0 / sample_rate;
        }
    }
}

struct Sampler {
    banks: HashMap<String, Vec<Arc<WavSample>>>,
    voices: Vec<Voice>,
}

impl Sampler {
    fn load(dir: &PathBuf) -> Self {
        let mut banks: HashMap<String, Vec<Arc<WavSample>>> = HashMap::new();
        let map_path = dir.join("strudel.json");
        if let Ok(txt) = std::fs::read_to_string(&map_path) {
            if let Ok(map) = serde_json::from_str::<serde_json::Value>(&txt) {
                if let Some(obj) = map.as_object() {
                    for (bank, files) in obj {
                        if bank == "_base" { continue; }
                        let mut v = Vec::new();
                        if let Some(arr) = files.as_array() {
                            for f in arr {
                                if let Some(name) = f.as_str() {
                                    let p = dir.join(name);
                                    if let Ok(rdr) = hound::WavReader::open(&p) {
                                        let spec = rdr.spec();
                                        let data: Vec<f32> = match spec.sample_format {
                                            hound::SampleFormat::Int => {
                                                // i32 covers 16/24/32-bit int WAVs;
                                                // scale by the actual bit depth
                                                let scale = (1i64 << (spec.bits_per_sample - 1)) as f32;
                                                rdr.into_samples::<i32>()
                                                    .map(|s| s.unwrap_or(0) as f32 / scale)
                                                    .collect()
                                            }
                                            hound::SampleFormat::Float => rdr
                                                .into_samples::<f32>()
                                                .map(|s| s.unwrap_or(0.0))
                                                .collect(),
                                        };
                                        v.push(Arc::new(WavSample { data, rate: spec.sample_rate }));
                                    }
                                }
                            }
                        }
                        banks.insert(bank.clone(), v);
                    }
                }
            }
        }
        Sampler { banks, voices: Vec::new() }
    }

    fn note_on(&mut self, bank: &str, n: u8, vel: u8, dur_cycles: f64, bpm: f64, gain: f64, delay: usize) {
        let secs_per_cycle = 60.0 / bpm * 4.0;
        let remaining = (dur_cycles * secs_per_cycle).max(0.05);
        let gain = gain * (vel as f64 / 127.0);
        // strudel semantics: synth waveforms (default `s` = 'triangle') are
        // pitched oscillators; sample banks play sample index `n` — pitch-shift
        // only when `n` is a real MIDI note (>= 36), otherwise `n` is a sample
        // variation index and the sample plays at rate 1.
        let (src, rate) = if let Some(wave) = Wave::parse(bank) {
            let freq = 440.0 * 2f64.powf((n as f64 - 69.0) / 12.0);
            (VoiceSrc::Osc(wave, freq), 1.0)
        } else if let Some(list) = self.banks.get(bank) {
            if list.is_empty() { return; }
            let sample = list[(n as usize) % list.len()].clone();
            let rate = if n >= 36 { 2f64.powf((n as f64 - 48.0) / 12.0) } else { 1.0 };
            (VoiceSrc::Sample(sample), rate)
        } else {
            return;
        };
        self.voices.push(Voice {
            src,
            pos: 0.0,
            rate,
            gain,
            pan: 0.0,
            cutoff: 1.0,
            lp_state: 0.0,
            remaining,
            delay,
        });
        if self.voices.len() > 64 {
            self.voices.drain(0..self.voices.len() - 64);
        }
    }

    fn render(&mut self, out_l: &mut [f32], out_r: &mut [f32], sample_rate: f64) {
        for v in &mut self.voices {
            v.render(out_l, out_r, sample_rate);
        }
        self.voices.retain(|v| {
            v.remaining > 0.0
                && match &v.src {
                    VoiceSrc::Sample(s) => v.pos < s.data.len() as f64,
                    VoiceSrc::Osc(..) => true,
                }
        });
    }
}

// ---------------------------------------------------------------------------
// Shared state
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct ScheduledNote {
    at: f64,
    bank: String,
    note: u8,
    vel: u8,
    dur_cycles: f64,
    gain: f64,
}

/// Loop scheduling state + the per-buffer scheduling step, extracted from
/// `process` so note timing is unit-testable offline.
struct LoopClock {
    /// audio-clock time (s) of the current loop iteration's start
    loop_start: f64,
    /// revision of `shared.current` already scheduled
    last_rev: u64,
    was_running: bool,
}

impl LoopClock {
    fn new() -> Self {
        Self { loop_start: 0.0, last_rev: 0, was_running: true }
    }

    /// Schedule loop iterations and fire due notes for the buffer starting at
    /// `now` (s) with `n` samples at `sample_rate`. Returns (note, delay in
    /// samples) for notes that start within this buffer; the note's exact
    /// onset sample is `buffer_start_sample + delay`.
    fn pump(
        &mut self,
        now: f64,
        n: usize,
        sample_rate: f64,
        spc: f64,
        running: bool,
        rev: u64,
        events: &[MidiEvent],
        ws: f64,
        we: f64,
        queue: &Mutex<VecDeque<ScheduledNote>>,
    ) -> Vec<(ScheduledNote, usize)> {
        let window_secs = (we - ws) * spc;
        // VecDeque (not SegQueue): a not-yet-due note must go back to the
        // FRONT — pop-front/push-back rotates the queue and buries due notes,
        // which fires them late by up to (queue length) buffers.
        let mut q = queue.lock().unwrap();
        if running {
            // (re)start the loop on resume or when the pattern changed
            // (strudel restarts the pattern on every edit)
            if !self.was_running || rev != self.last_rev {
                self.loop_start = now + 0.1;
                self.last_rev = rev;
                q.clear();
                for ev in events {
                    q.push_back(ScheduledNote {
                        at: self.loop_start + (ev.time - ws) * spc,
                        bank: ev.sound.clone().unwrap_or_else(|| "triangle".to_string()),
                        note: ev.note,
                        vel: ev.velocity,
                        dur_cycles: ev.duration,
                        gain: ev.velocity as f64 / 127.0,
                    });
                }
            }
            // auto-repeat: schedule each new loop iteration as it begins
            while now + n as f64 / sample_rate >= self.loop_start + window_secs {
                self.loop_start += window_secs;
                for ev in events {
                    q.push_back(ScheduledNote {
                        at: self.loop_start + (ev.time - ws) * spc,
                        bank: ev.sound.clone().unwrap_or_else(|| "triangle".to_string()),
                        note: ev.note,
                        vel: ev.velocity,
                        dur_cycles: ev.duration,
                        gain: ev.velocity as f64 / 127.0,
                    });
                }
            }
        } else {
            // paused: drop pending notes
            q.clear();
        }
        self.was_running = running;

        // fire due notes sample-accurately within this buffer
        let mut fired = Vec::new();
        let buf_end = now + n as f64 / sample_rate;
        while let Some(note) = q.pop_front() {
            if note.at <= buf_end {
                let delay = if note.at > now {
                    ((note.at - now) * sample_rate).round().clamp(0.0, (n - 1) as f64) as usize
                } else {
                    0
                };
                fired.push((note, delay));
            } else {
                q.push_front(note);
                break;
            }
        }
        fired
    }
}

struct Shared {
    pending_code: Mutex<String>,
    current: Mutex<(u64, Vec<MidiEvent>)>,
    last_error: Mutex<Option<String>>,
    schedule: Mutex<VecDeque<ScheduledNote>>,
    playhead_cycles: AtomicU64,
    running: Mutex<bool>,
    bpm: Mutex<f64>,
    roll_events: Mutex<Vec<MidiEvent>>,
    roll_window: Mutex<(f64, f64)>,
    ground_truth: Mutex<Option<GroundTruth>>,
}

#[derive(Clone)]
struct GroundTruth {
    match_count: usize,
    total: usize,
    first_diff: Option<String>,
    engine_ok: bool,
    node_ok: bool,
}

impl Shared {
    fn new() -> Self {
        Self {
            pending_code: Mutex::new("c3 e3 g3 b3".to_string()),
            current: Mutex::new((0, Vec::new())),
            last_error: Mutex::new(None),
            schedule: Mutex::new(VecDeque::new()),
            playhead_cycles: AtomicU64::new(0),
            running: Mutex::new(true),
            bpm: Mutex::new(120.0),
            roll_events: Mutex::new(Vec::new()),
            roll_window: Mutex::new((0.0, 8.0)),
            ground_truth: Mutex::new(None),
        }
    }
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

fn shared() -> Arc<Shared> {
    SHARED.get().expect("shared init").clone()
}

// ---------------------------------------------------------------------------
// Engine thread
// ---------------------------------------------------------------------------

fn engine_thread(shared: Arc<Shared>) {
    let mut last_code = String::new();
    let mut last_eval = Instant::now() - Duration::from_secs(10);
    let mut rev: u64 = 0;
    loop {
        thread::sleep(Duration::from_millis(50));
        let code = shared.pending_code.lock().unwrap().clone();
        if code != last_code && last_eval.elapsed() >= Duration::from_millis(400) {
            last_code = code.clone();
            last_eval = Instant::now();
            // evaluate even when paused, so the roll/ground-truth stay live;
            // playback gating happens on the audio thread
            match Engine::new().and_then(|e| e.query_script(&code, 0.0, 8.0)) {
                Ok(events) => {
                    *shared.last_error.lock().unwrap() = None;
                    rev += 1;
                    *shared.current.lock().unwrap() = (rev, events.clone());
                    *shared.roll_events.lock().unwrap() = events.clone();
                    *shared.roll_window.lock().unwrap() = (0.0, 8.0);
                    run_ground_truth(&shared, &events, &code);
                }
                Err(e) => {
                    *shared.last_error.lock().unwrap() = Some(e.to_string());
                }
            }
        }
    }
}

fn run_ground_truth(shared: &Arc<Shared>, engine_events: &[MidiEvent], code: &str) {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let script = format!("{}/../../js/golden.mjs", manifest);
    let out = std::process::Command::new("node")
        .arg(&script)
        .arg(code)
        .arg("0")
        .arg("8")
        .output();
    let (node_ok, node_events) = match out {
        Ok(o) if o.status.success() => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            let json = stdout.lines().last().unwrap_or("[]");
            match serde_json::from_str::<Vec<MidiEvent>>(json) {
                Ok(v) => (true, v),
                Err(_) => (false, Vec::new()),
            }
        }
        _ => (false, Vec::new()),
    };
    let total = engine_events.len().max(node_events.len());
    let mut match_count = 0;
    let mut first_diff = None;
    for (i, (a, b)) in engine_events.iter().zip(node_events.iter()).enumerate() {
        if a == b {
            match_count += 1;
        } else if first_diff.is_none() {
            first_diff = Some(format!("event {}: engine {:?} vs node {:?}", i, a, b));
        }
    }
    if engine_events.len() != node_events.len() && first_diff.is_none() {
        first_diff = Some(format!(
            "length mismatch: engine {} vs node {}",
            engine_events.len(),
            node_events.len()
        ));
    }
    *shared.ground_truth.lock().unwrap() = Some(GroundTruth {
        match_count,
        total,
        first_diff,
        engine_ok: true,
        node_ok,
    });
}

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

#[derive(Params)]
pub struct SandboxParams {
    #[param(name = "BPM", range = "linear(30, 300)", default = 120.0)]
    pub bpm: FloatParam,
}

pub struct Sandbox;

pub struct SandboxState {
    shared: Arc<Shared>,
    sampler: Sampler,
    start: Instant,
    /// audio-clock: samples rendered so far. The master clock for scheduling —
    /// derived from the sample count, NOT wall time, so callback jitter can't
    /// wobble note onsets.
    playhead_samples: u64,
    clock: LoopClock,
}

impl Default for SandboxState {
    fn default() -> Self {
        Self {
            shared: Arc::new(Shared::new()),
            sampler: Sampler { banks: HashMap::new(), voices: Vec::new() },
            start: Instant::now(),
            playhead_samples: 0,
            clock: LoopClock::new(),
        }
    }
}

impl PluginLogic for Sandbox {
    type Params = SandboxParams;
    type DspState = SandboxState;

    fn init(_params: &SandboxParams, _cx: &InitContext) -> SandboxState {
        let shared = Arc::new(Shared::new());
        let _ = SHARED.set(shared.clone());
        let samples_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/samples");
        let sampler = Sampler::load(&samples_dir);
        let thread_shared = shared.clone();
        thread::spawn(move || engine_thread(thread_shared));
        SandboxState { shared, sampler, start: Instant::now(), playhead_samples: 0, clock: LoopClock::new() }
    }


    fn reset(state: &mut SandboxState, _params: &SandboxParams, _config: &AudioConfig) {
        state.start = Instant::now();
        state.playhead_samples = 0;
        state.clock = LoopClock::new();
        state.sampler.voices.clear();
        state.shared.schedule.lock().unwrap().clear();
    }

    fn process(
        state: &mut SandboxState,
        params: &SandboxParams,
        buffer: &mut AudioBuffer,
        _events: &EventList,
        context: &mut ProcessContext,
    ) -> ProcessStatus {
        let sample_rate = context.sample_rate;
        let bpm = params.bpm.read() as f64;
        *state.shared.bpm.lock().unwrap() = bpm;
        let spc = 60.0 / bpm * 4.0;

        // master clock = samples rendered (buffer-aligned); wall clock only
        // jitters between callbacks, which would wobble note onsets
        let now = state.playhead_samples as f64 / sample_rate;
        state.playhead_samples += buffer.num_samples() as u64;
        let playhead_cycles = now / spc;
        state
            .shared
            .playhead_cycles
            .store((playhead_cycles * 1000.0) as u64, Ordering::Relaxed);

        let n = buffer.num_samples();
        let mut out_l = vec![0.0f32; n];
        let mut out_r = vec![0.0f32; n];

        let running = *state.shared.running.lock().unwrap();
        let (rev, events) = state.shared.current.lock().unwrap().clone();
        let (ws, we) = *state.shared.roll_window.lock().unwrap();

        let fired = state.clock.pump(
            now, n, sample_rate, spc, running, rev, &events, ws, we, &state.shared.schedule,
        );
        if !running {
            // paused: silence
            state.sampler.voices.clear();
        }
        for (note, delay) in fired {
            state.sampler.note_on(&note.bank, note.note, note.vel, note.dur_cycles, bpm, note.gain, delay);
        }

        state.sampler.render(&mut out_l, &mut out_r, sample_rate);

        for ch in 0..buffer.channels() {
            let (_, out) = buffer.io(ch);
            let src = if ch == 0 { &out_l } else { &out_r };
            for i in 0..n {
                out[i] = src[i];
            }
        }
        ProcessStatus::Normal
    }

    fn editor(params: Arc<SandboxParams>) -> Box<dyn Editor> {
        EguiEditor::new(params, (900, 640), sandbox_ui)
            .with_visuals(truce_egui::theme::dark())
            .resizable(true)
            .into_editor()
    }
}

// ---------------------------------------------------------------------------
// UI
// ---------------------------------------------------------------------------

fn sandbox_ui(ui: &mut egui::Ui, _state: &PluginContext<SandboxParams>) {
    let shared = shared();

    egui::Panel::top("controls").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("BPM:");
            let mut bpm = *shared.bpm.lock().unwrap();
            if ui.add(egui::Slider::new(&mut bpm, 30.0..=300.0)).changed() {
                *shared.bpm.lock().unwrap() = bpm;
            }
            let running = *shared.running.lock().unwrap();
            let label = if running { "⏸ Pause" } else { "▶ Play" };
            if ui.add(egui::Button::new(label).min_size(egui::vec2(80.0, 24.0))).clicked() {
                *shared.running.lock().unwrap() = !running;
            }
        });
    });

    egui::Panel::left("editor").show(ui, |ui| {
        ui.heading("Strudel");
        let mut code = shared.pending_code.lock().unwrap().clone();
        if strudel_editor::code_editor(ui, &mut code) {
            *shared.pending_code.lock().unwrap() = code;
        }
        strudel_editor::service_clipboard_output(ui);
        if let Some(err) = shared.last_error.lock().unwrap().as_ref() {
            ui.colored_label(egui::Color32::from_rgb(255, 90, 90), format!("error: {}", err));
        } else {
            ui.colored_label(egui::Color32::from_rgb(120, 220, 120), "ok (last good pattern playing)");
        }
    });

    egui::CentralPanel::default().show(ui, |ui| {
        ui.heading("Piano roll");
        let events = shared.roll_events.lock().unwrap().clone();
        let (ws, we) = *shared.roll_window.lock().unwrap();
        let playhead = shared.playhead_cycles.load(Ordering::Relaxed) as f64 / 1000.0;
        strudel_editor::piano_roll(ui, &events, ws, we, playhead);

        ui.add_space(8.0);
        ui.heading("Ground truth (vs node @strudel)");
        if let Some(gt) = shared.ground_truth.lock().unwrap().as_ref() {
            let col = if gt.first_diff.is_none() && gt.engine_ok && gt.node_ok {
                egui::Color32::from_rgb(120, 220, 120)
            } else {
                egui::Color32::from_rgb(255, 90, 90)
            };
            ui.colored_label(col, format!("{}/{} events match", gt.match_count, gt.total));
            if let Some(d) = &gt.first_diff {
                ui.colored_label(egui::Color32::from_rgb(255, 90, 90), d);
            }
        } else {
            ui.label("no ground-truth run yet");
        }
    });
}

truce::plugin! {
    logic: Sandbox,
    params: SandboxParams,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_all_bundled_sample_banks() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/samples");
        let sampler = Sampler::load(&dir);
        assert!(sampler.banks.len() >= 20, "expected drum banks, got {}", sampler.banks.len());
        for (bank, list) in &sampler.banks {
            assert!(!list.is_empty(), "bank {bank} has no decodable samples");
            for s in list {
                assert!(!s.data.is_empty(), "bank {bank} has an empty sample");
                assert!(s.data.iter().all(|x| x.is_finite()), "bank {bank} has non-finite sample data");
            }
        }
        // spot-check the strudel defaults
        assert!(sampler.banks.contains_key("bd"));
        assert!(sampler.banks.contains_key("sd"));
        assert!(sampler.banks.contains_key("hh"));
    }

    #[test]
    fn audio_output_is_sample_accurate_for_known_input() {
        // known input -> known MIDI via the real engine:
        // "c3 ~" over one cycle = a single note at cycle time 0
        let engine = Engine::new().unwrap();
        let events = engine.query_script("c3 ~", 0.0, 1.0).unwrap();
        assert_eq!(events.len(), 1, "expected one event, got {:?}", events);
        assert!((events[0].time - 0.0).abs() < 1e-9);
        assert!(events[0].sound.is_none(), "tone default should have no s");

        let sr = 48000.0;
        let n = 512usize; // buffer frames per callback
        let spc = 2.0; // 120 bpm, 4 beats per cycle
        let (ws, we) = (0.0, 1.0); // 2 s loop window
        let queue = Mutex::new(VecDeque::new());
        let mut clock = LoopClock::new();
        let mut sampler = Sampler { banks: HashMap::new(), voices: Vec::new() };
        let mut playhead = 0u64;
        let mut signal: Vec<f32> = Vec::new();
        let mut fired_onsets: Vec<u64> = Vec::new();

        // simulate 5 s of audio; the pattern revision appears after buffer 1
        for _ in 0..((5.0 * sr) as usize / n) {
            let now = playhead as f64 / sr;
            let rev = if playhead > 0 { 1 } else { 0 };
            let fired = clock.pump(now, n, sr, spc, true, rev, &events, ws, we, &queue);
            for (note, delay) in fired {
                fired_onsets.push(playhead + delay as u64);
                let bank = note.bank.clone();
                sampler.note_on(&bank, note.note, note.vel, note.dur_cycles, 120.0, note.gain, delay);
            }
            let mut l = vec![0.0f32; n];
            let mut r = vec![0.0f32; n];
            sampler.render(&mut l, &mut r, sr);
            signal.extend_from_slice(&l);
            playhead += n as u64;
        }

        // scheduler: loop 1 starts 0.1 s after the rev (buffer 2), window is
        // 2 s, so onsets must be exactly at first + k*2s in samples
        let first = ((512.0 / sr + 0.1) * sr).round() as u64;
        let expected: Vec<u64> = (0..3).map(|k| first + k * (2.0 * sr) as u64).collect();
        assert_eq!(fired_onsets, expected, "fired onsets not sample-accurate");

        // rendered audio: detect energy-rise onsets, each within 1 sample of intent
        let win = 32usize;
        let mut detected = Vec::new();
        let mut last = 0usize;
        let mut i = 2 * win;
        while i < signal.len() {
            let e: f32 = signal[i - win..i].iter().map(|x| x * x).sum::<f32>() / win as f32;
            let ep: f32 = signal[i - 2 * win..i - win].iter().map(|x| x * x).sum::<f32>() / win as f32;
            if e > 1e-4 && ep < 1e-6 && (detected.is_empty() || i - last > (0.5 * sr) as usize) {
                let mut j = i - win;
                while j > 0 && signal[j - 1].abs() > 1e-3 {
                    j -= 1;
                }
                detected.push(j);
                last = i;
            }
            i += win;
        }
        assert_eq!(detected.len(), expected.len(), "detected {:?} vs expected {:?}", detected, expected);
        for (d, e) in detected.iter().zip(expected.iter()) {
            let off = *d as i64 - *e as i64;
            assert!(off.abs() <= 1, "audio onset {} vs intended {} (off by {} samples)", d, e, off);
        }
    }
}
