//! strudel-editor: egui widgets shared by the sandbox and the plugin.

use egui::{Color32, Ui};
use strudel_engine::MidiEvent;

// ---------------------------------------------------------------------------
// Clipboard (truce-egui 7.0.1 never services egui's RequestPaste/RequestCopy/
// RequestCut viewport commands, so Cmd+C/V/X inside a TextEdit do nothing.
// We read/write NSPasteboard directly on macOS and inject egui Events.)
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod clipboard {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
    use objc2_foundation::NSString;

    pub fn read() -> Option<String> {
        unsafe {
            let pb = NSPasteboard::generalPasteboard();
            let s = pb.stringForType(NSPasteboardTypeString)?;
            Some(s.to_string())
        }
    }

    pub fn write(text: &str) {
        unsafe {
            let pb = NSPasteboard::generalPasteboard();
            pb.clearContents();
            let ns = NSString::from_str(text);
            pb.setString_forType(&ns, NSPasteboardTypeString);
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod clipboard {
    pub fn read() -> Option<String> { None }
    pub fn write(_text: &str) {}
}

/// If a text edit has focus and the user pressed Cmd+C/V/X this frame, inject
/// the corresponding egui Event so the TextEdit handles it natively.
fn inject_clipboard_shortcuts(ui: &Ui) {
    if !ui.ctx().text_edit_focused() {
        return;
    }
    let (cmd, key) = ui.input(|i| {
        let cmd = i.modifiers.command || i.modifiers.mac_cmd;
        let key = if i.key_pressed(egui::Key::V) {
            Some('v')
        } else if i.key_pressed(egui::Key::C) {
            Some('c')
        } else if i.key_pressed(egui::Key::X) {
            Some('x')
        } else {
            None
        };
        (cmd, key)
    });
    if !cmd {
        return;
    }
    match key {
        Some('v') => {
            if let Some(text) = clipboard::read() {
                if !text.is_empty() {
                    ui.ctx().input_mut(|i| i.events.push(egui::Event::Paste(text)));
                }
            }
        }
        Some('c') => {
            ui.ctx().input_mut(|i| i.events.push(egui::Event::Copy));
        }
        Some('x') => {
            ui.ctx().input_mut(|i| i.events.push(egui::Event::Cut));
        }
        _ => {}
    }
}

/// After the frame, service any CopyText output command (truce drops it).
pub fn service_clipboard_output(ui: &Ui) {
    let cmds = ui.ctx().output(|o| o.commands.clone());
    for cmd in cmds {
        if let egui::OutputCommand::CopyText(text) = cmd {
            clipboard::write(&text);
        }
    }
}

const KEYWORDS: &[&str] = &[
    "note", "s", "sound", "n", "gain", "pan", "speed", "cutoff", "delay", "room", "attack",
    "decay", "sustain", "release", "legato", "dur", "slow", "fast", "stack", "cat", "silence",
];

fn highlight(code: &str, style: &egui::Style) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let body = egui::TextStyle::Body.resolve(style);
    let mono = egui::TextStyle::Monospace.resolve(style);
    let mut rest = code;
    while !rest.is_empty() {
        let bytes = rest.as_bytes();
        let mut idx = rest.len();
        let mut kind = 0u8;
        for (i, &b) in bytes.iter().enumerate() {
            if b == b'"' { idx = i; kind = 1; break; }
            if b.is_ascii_digit() { idx = i; kind = 2; break; }
            if b.is_ascii_alphabetic() || b == b'_' { idx = i; kind = 3; break; }
        }
        let (plain, tail) = rest.split_at(idx);
        if !plain.is_empty() {
            job.append(plain, 0.0, egui::TextFormat::simple(body.clone(), Color32::from_gray(200)));
        }
        rest = tail;
        if rest.is_empty() { break; }
        match kind {
            1 => {
                let end = rest[1..].find('"').map(|i| i + 2).unwrap_or(rest.len());
                let (s, tail) = rest.split_at(end);
                job.append(s, 0.0, egui::TextFormat::simple(mono.clone(), Color32::from_rgb(206, 145, 120)));
                rest = tail;
            }
            2 => {
                let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.' && c != '/').unwrap_or(rest.len());
                let (s, tail) = rest.split_at(end);
                job.append(s, 0.0, egui::TextFormat::simple(mono.clone(), Color32::from_rgb(181, 206, 168)));
                rest = tail;
            }
            _ => {
                let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
                let (word, tail) = rest.split_at(end);
                let color = if KEYWORDS.contains(&word) {
                    Color32::from_rgb(198, 120, 221)
                } else {
                    Color32::from_rgb(86, 156, 214)
                };
                job.append(word, 0.0, egui::TextFormat::simple(mono.clone(), color));
                rest = tail;
            }
        }
    }
    job
}

/// A code editor widget with mini-notation highlighting. Returns true if changed.
pub fn code_editor(ui: &mut Ui, code: &mut String) -> bool {
    inject_clipboard_shortcuts(ui);
    let style = ui.style().clone();
    let mut layouter = move |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
        let job = highlight(buf.as_str(), &style);
        ui.painter().layout_job(job)
    };
    let editor = egui::TextEdit::multiline(code)
        .font(egui::TextStyle::Monospace)
        .layouter(&mut layouter)
        .desired_width(f32::INFINITY)
        .desired_rows(12);
    ui.add(editor).changed()
}

/// Read-only piano roll. Event times are relative to `window_start`.
pub fn piano_roll(ui: &mut Ui, events: &[MidiEvent], window_start: f64, window_end: f64, playhead: f64) {
    let (rect, _resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 160.0), egui::Sense::hover());
    let painter = ui.painter();
    let bg = ui.visuals().extreme_bg_color;
    painter.rect_filled(rect, 0.0, bg);

    let span = (window_end - window_start).max(1e-6);
    let x = |t: f64| rect.left() + ((t - window_start) / span) as f32 * rect.width();
    let note_min = 36u8;
    let note_max = 84u8;
    let rows = (note_max - note_min + 1) as f32;
    let y = |n: u8| rect.bottom() - ((n - note_min) as f32 / rows) * rect.height();

    let grid = ui.visuals().widgets.inactive.weak_bg_fill;
    for c in 0..=(span as i64) {
        let gx = x(window_start + c as f64);
        painter.line_segment([egui::pos2(gx, rect.top()), egui::pos2(gx, rect.bottom())], (1.0, grid));
    }
    for n in note_min..=note_max {
        let gy = y(n);
        let is_c = n % 12 == 0;
        let col = if is_c { ui.visuals().widgets.inactive.bg_fill } else { grid };
        painter.line_segment([egui::pos2(rect.left(), gy), egui::pos2(rect.right(), gy)], (1.0, col));
    }

    for e in events {
        let t0 = window_start + e.time;
        let t1 = t0 + e.duration;
        if t1 < window_start || t0 >= window_end { continue; }
        let x0 = x(t0);
        let x1 = x(t1).max(x0 + 1.0);
        let y0 = y(e.note + 1);
        let y1 = y(e.note);
        let vel = e.velocity as f32 / 127.0;
        let col = Color32::from_rgb(100 + (100.0 * vel) as u8, 160, 220);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1)), 1.0, col);
    }

    let px = x(playhead);
    if px >= rect.left() && px <= rect.right() {
        painter.line_segment([egui::pos2(px, rect.top()), egui::pos2(px, rect.bottom())], (2.0, Color32::from_rgb(255, 90, 90)));
    }

    painter.text(
        rect.left_top() + egui::vec2(4.0, 2.0),
        egui::Align2::LEFT_TOP,
        format!("{} events", events.len()),
        egui::TextStyle::Small.resolve(ui.style()),
        ui.visuals().text_color(),
    );
}
