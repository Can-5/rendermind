# RenderMind

Prompt to editable 3D scene to video. Rust core, Tauri + TypeScript desktop, Godot 4.8 runtime as the first renderer. Phase 1 is done: scene to video from the command line. Sound from words (`crates/sound`) came early from phase 4. Read `docs/ARCHITECTURE.md` and `docs/ROADMAP.md` before writing code.

## Commands
- Test: `cargo test --workspace` (the render tests need ffmpeg and bash)
- Lint: `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings`
- Package: `tools/package.sh <Godot 4.8 Linux release template>` writes `dist/`
- Render: `dist/rendermind/rendermind render examples/apple -q draft`. Look at the frames after any change to `player/` or `crates/geometry`.
- Sound model: `cargo run --release -p sound --example train 6000` (about a minute) rewrites `crates/sound/src/model.bin`. `... --example train eval <prompts.tsv>` measures it. `--example all <folder>` writes every sound.

## Rules
- `crates/sound/tests/prompts-final.tsv` was measured once, after training. Before you train again because of its results, write a new final list: a list that guided the training no longer measures anything.
- No Blender dependency. No Python in the application.
- The scene format crate (`rmsf`) knows nothing about any engine. Models write plans, never engine scripts or coordinates.
- Before adding a dependency, record in `docs/decisions/` why it is needed, its size, runtime cost, licence and the lighter Rust option.
- Sculta is GPL-3.0-or-later: never link it. Separate process only.
- Mark unfinished work as unfinished. A quality profile that cannot be delivered is shown as unavailable.
- Performance figures in docs come from a run. Say on what machine.

## Experiments
`spikes/` holds throwaway code that produced the figures in `docs/MEASUREMENTS.md`. Do not build on it; its scene file is not RMSF.
- `spikes/godot-player/render.sh <draft|standard|high|cinematic|uhd> <out.mp4> <runtime>`
- `node spikes/scene-plan/plan.mjs` (needs `llama-server` on port 18431)
