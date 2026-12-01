//! Offline smoke test: drive the plugin's process() with a playing transport
//! and assert it emits NoteOn/NoteOff events on the configured channel.

use strudel_plugin::{Strudel, StrudelParams};
use truce::prelude::*;
use truce_test::block::BlockRunner;

fn transport_playing(pos_beats: f64) -> TransportInfo {
    TransportInfo {
        playing: true,
        recording: false,
        tempo: 120.0,
        time_sig_num: 4,
        time_sig_den: 4,
        position_samples: (pos_beats * 0.5 * 44100.0) as i64,
        position_seconds: pos_beats * 0.5,
        position_beats: pos_beats,
        bar_start_beats: (pos_beats / 4.0).floor() * 4.0,
        loop_active: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
    }
}

#[test]
fn emits_note_events_when_transport_plays() {
    let params = StrudelParams::default();
    // Start transport at beat 0 so the first window's notes fall in-block.
    let mut runner = BlockRunner::<Strudel>::new(&params)
        .sample_rate(44100.0)
        .outputs(2, 4410) // 100 ms at 44.1k = 0.2 beats at 120bpm
        .transport(transport_playing(0.0));

    // Give the engine thread time to evaluate the default pattern.
    std::thread::sleep(std::time::Duration::from_millis(1500));

    let out = runner.run(&params, &[&[0.0f32; 4410], &[0.0f32; 4410]], &EventList::default());
    let note_ons: Vec<_> = out
        .events
        .iter()
        .filter(|e| matches!(e.body, EventBody::NoteOn { .. }))
        .collect();
    let note_offs: Vec<_> = out
        .events
        .iter()
        .filter(|e| matches!(e.body, EventBody::NoteOff { .. }))
        .collect();
    assert!(!note_ons.is_empty(), "expected NoteOn events, got {:?}", out.events.iter().map(|e| &e.body).collect::<Vec<_>>());
    assert!(!note_offs.is_empty(), "expected NoteOff events");
    // channel 1 → channel index 0
    for e in &note_ons {
        if let EventBody::NoteOn { channel, .. } = e.body {
            assert_eq!(channel, 0);
        }
    }
}

#[test]
fn emits_notes_across_multiple_windows() {
    // Regression: the engine thread must re-evaluate when the window advances,
    // not just when the code changes. Run 20 blocks of 100ms each at 120bpm
    // (= 4 beats total = 1 cycle), advancing the transport each block, and
    // assert we get NoteOns in blocks beyond the first.
    let params = StrudelParams::default();
    let mut runner = BlockRunner::<Strudel>::new(&params)
        .sample_rate(44100.0)
        .outputs(2, 4410);

    std::thread::sleep(std::time::Duration::from_millis(1500));

    let mut total_ons = 0;
    let mut late_ons = 0; // NoteOns after the first 2 blocks (past beat 0.4)
    for block_idx in 0..20u32 {
        let pos_beats = block_idx as f64 * 0.2; // 100ms at 120bpm = 0.2 beats
        runner = runner.transport(transport_playing(pos_beats));
        let out = runner.run(&params, &[&[0.0f32; 4410], &[0.0f32; 4410]], &EventList::default());
        let ons = out.events.iter().filter(|e| matches!(e.body, EventBody::NoteOn { .. })).count();
        total_ons += ons;
        if block_idx >= 2 && ons > 0 {
            late_ons += ons;
        }
    }
    assert!(total_ons >= 4, "expected at least 4 NoteOns across 20 blocks, got {}", total_ons);
    assert!(late_ons > 0, "expected NoteOns in later blocks (window advance), got {} late of {} total", late_ons, total_ons);
}

#[test]
fn info_is_valid() {
    truce_test::assert_valid_info::<strudel_plugin::Plugin>();
}


#[test]
fn silent_while_transport_stopped() {
    // Regression: hosts route plugin MIDI out even when the transport is
    // parked, so process() must not emit (or advance its clock) while stopped.
    let params = StrudelParams::default();
    let mut runner = BlockRunner::<Strudel>::new(&params)
        .sample_rate(44100.0)
        .outputs(2, 4410);
    std::thread::sleep(std::time::Duration::from_millis(1500));
    for block_idx in 0..10u32 {
        let mut t = transport_playing(0.0);
        t.playing = false;
        runner = runner.transport(t);
        let out = runner.run(&params, &[&[0.0f32; 4410], &[0.0f32; 4410]], &EventList::default());
        assert!(out.events.is_empty(), "block {}: emitted {} events while stopped", block_idx, out.events.len());
    }
}
