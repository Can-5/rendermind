# Roadmap

**Phase 1 is done on Linux** (0.1.0, 27 December 2026). Tasks 1 to 7 are implemented and tested, except comparing player output with stored reference images (task 5). Tasks 8 to 10 are open.

**Sound came early** (0.2.0, same day): 18 synthesised sounds chosen by a small model. Open: more kinds, better reading of pace and distance, sounds that follow objects and shots.

Phases end when their check passes, not on a date. Effort is not estimated in weeks, because team size is unknown.

| Phase | Result | Done when |
| --- | --- | --- |
| 1. Scene to video | RMSF, Godot adapter, worker, CLI | A hand-written RMSF of the apple scene renders to MP4 on Linux with one command |
| 2. Prompt to video | Planner, solver, geometry, CC0 library, shot rules | **The acceptance prompt works end to end**, and at least 24 of 30 test prompts give a valid scene with correct placement |
| 3. Desktop product | Tauri app: prompt, preview, scene editing, queue, export | Someone who has not seen it makes, edits and exports a video unaided. Windows and Linux installers |
| 4. Wider range | Characters and rigged motion, weather, multi-shot films, sound that follows the action, macOS, remote worker | The sports car prompt from the brief gives an acceptable 10 s video |
| 5. RenderMind Engine | Offline path tracer behind the same adapter | The same RMSF renders in both, and Photoreal is available |
| 6. Own models, web and mobile | Fine-tuned planner, remote clients | A tuned model beats the prompted one on the test prompts |

The sports car in a rainy city is a phase 4 scene. It needs a detailed car, a city, rain, wet reflections and tracking shots. Do not promise it earlier.

## First ten tasks

1. **`rmsf` types and JSON.** Round trip of every type; unknown fields refused. Record the binary size.
2. **`rmsf` validation and versioning.** One bad sample file per rule, each with a message that names the node.
3. **`geometry` provider.** Primitives, lathe, sweep, bevel to GLB. Output watertight; an apple and a table built from recipes.
4. **`engine` trait and Godot adapter.** Compile RMSF to player input. `check` lists unsupported features. Stub adapter for RenderMind Engine.
5. **`player/`.** Materials, lights, environment, camera tracks, profiles. Reference images compared with a tolerance.
6. **`render` worker.** Token, frame transport, FFmpeg, progress, cancel. Killing the worker mid-render leaves no process or partial file behind.
7. **`cli render` on the acceptance scene.** Phase 1 check.
8. **Trimmed Godot build in CI** for Linux and Windows, with sizes recorded for each build.
9. **Display and resume check.** Rendering on a machine without a screen; segments joined without a visible jump; a time limit and retry when the display hangs.
10. **`planner`.** Plan schema, llama.cpp process, solver, and the 30-prompt test set in English and Turkish.

## Budgets

Baseline is in [MEASUREMENTS.md](MEASUREMENTS.md). Test machine: RTX 3060 Laptop, 16 threads, 16 GB RAM.

| What | Baseline | Target |
| --- | --- | --- |
| Installer, no models | - | 60 MB or less |
| Installed, no models | - | 160 MB or less |
| Desktop app alone | 4.5 MB (comparable app) | 8 MB or less |
| Godot runtime, compressed | 21.8 MB official, 9.0 MB trimmed | 12 MB or less |
| FFmpeg, LGPL and trimmed | not measured | 15 MB or less |
| llama.cpp, optional download | 30 MB | 30 MB or less |
| Planner model, optional download | 4.7 GB | 3 GB or less |
| Time to first frame, High | 2.3 s | 3 s or less |
| 5 s video, High 1080p | 7 s in all | 10 s or less |
| 5 s video, Standard, integrated GPU | about 20 s (experiment) | 30 s or less |
| Worker RAM, High | 0.9 GB | 1.2 GB or less |
| VRAM reported by Godot, High | 0.8 GB | 1.5 GB or less for a simple room |
| Desktop app idle RAM | not measured | 200 MB or less |

## Risks

| Risk | Effect | Answer |
| --- | --- | --- |
| Two engines render the same RMSF differently | Projects change look at migration | Physical light units, one tone curve applied by us, reference images from both engines |
| Godot needs a display | Server rendering depends on a compositor | gamescope worked 8 of 8 times, KWin hung in 3 of 12. Task 9 settles it. Fallbacks: LibGodot (Godot as a library, desktop only) or a small patch |
| Godot-only settings creep into RMSF | Migration fails | `extensions` rule, and a test that renders with them removed |
| Local model plans poorly | Bad scenes | Fixed test prompts, a solver that repairs, and an editor that makes fixing easy |
| Asset quality limits everything | Videos look like block models | Curated CC0 library in phase 2. This decides quality more than the renderer |
| Moving characters | Largest gap to the brief | Kept out until phase 4, with rigged library assets first |
| Licences: GPL tools, H.264, model terms | Blocks a commercial release | Provenance stored for each asset, licence check in CI, legal advice before release |
| The name | Several GitHub projects already use RenderMind, one for automated video processing | Trademark search before anything is published |
