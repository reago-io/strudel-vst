//! Dev workflow entry point: `cargo xtask <task>`.
//! Thin dispatcher over scripts/*.sh — keeps workflow logic in shell,
//! gives one cargo-native command surface (the package.json "scripts" analog).
//! Pure-cargo test aliases live in .cargo/config.toml [alias].

use std::process::{exit, Command};

/// task name -> (script file in scripts/, one-line description shown by `cargo xtask`)
const TASKS: &[(&str, &str, &str)] = &[
    ("bundle-js", "bundle-js.sh", "rebuild js/strudel.bundle.js (embedded QuickJS payload) — required after editing js/*.mjs"),
    ("test", "test.sh", "run tests: no args = workspace, --engine/--golden/--plugin to narrow"),
    ("build-vst3", "build.sh", "dev VST3 build + macOS hardening into target/bundles/ (--install copies to ~/Library/Audio/Plug-Ins/VST3, --debug for dev profile)"),
    ("install-vst3", "install-vst3.sh", "install an already-built VST3 bundle into the per-user plugin dir Live scans"),
    ("sandbox", "sandbox.sh", "run the standalone sandbox app (egui editor + sampler, no DAW)"),
    ("dev", "dev.sh", "inner loop: bundle-js -> full tests -> build-vst3 --install"),
    ("release", "release.sh", "release bundles into dist/; ad-hoc sign, or DEVELOPER_ID/NOTARY_PROFILE for signed+notarized (--all for every format)"),
];

fn main() {
    let mut args = std::env::args().skip(1);
    let task = args.next().unwrap_or_default();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    match TASKS.iter().find(|(name, _, _)| *name == task) {
        Some((_, script, _)) => {
            let status = Command::new("bash")
                .arg(format!("{}/scripts/{}", root, script))
                .args(args)
                .current_dir(root)
                .status()
                .expect("failed to spawn bash");
            exit(status.code().unwrap_or(1));
        }
        None => {
            eprintln!("usage: cargo xtask <task> [args...]\n\ntasks:");
            for (name, _, desc) in TASKS {
                eprintln!("  {:14} {}", name, desc);
            }
            exit(2);
        }
    }
}
