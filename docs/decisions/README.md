# Decisions

All dated 2026-12-27. 1 to 10 were approved by the project owner that day. 11 and 12 were made while building the sound model.

| # | Decision | Rejected | Reason |
| --- | --- | --- | --- |
| 1 | Godot 4.8 runtime as the first renderer | Bevy, own renderer, Blender | Produced the acceptance scene in the experiment. MIT. Bevy's global illumination is experimental. Blender is 1.3 GB installed |
| 2 | A fixed player loads scene data | Generated GDScript or `.tscn` | Nothing generated is executed, and the player can be tested once |
| 3 | Own trimmed Godot build | Official template | 32 MB against 76 MB, same image. Official 4.8 templates also refuse `--main-pack` |
| 4 | Raw frames over loopback TCP to Rust, then FFmpeg | `--write-movie`, PNG files | OGV writing exists only in editor builds, AVI stops at 4 GB, a 1080p PNG costs 0.3 to 0.5 s against 2 to 3 ms for a send |
| 5 | Models write relations, Rust computes positions | Coordinates from the model | 19 of 26 placements were wrong |
| 6 | llama.cpp server as a separate process | candle, `llama-cpp-2`, Ollama | JSON-schema output, all GPU vendors through Vulkan, a crash stays isolated. 75 MB unpacked, 30 MB to download |
| 7 | RMSF as JSON plus GLB assets | OpenUSD, glTF extensions, binary format | Readable, easy to compare and migrate, small |
| 8 | Sculta not linked, optional at most | Sculta crate as the geometry core | GPL-3.0-or-later, and a project less than a month old |
| 9 | Own path tracer first, no second real-time engine | Full engine | Supplies what Godot lacks, with less work |
| 10 | Tauri 2 + TypeScript | Electron, egui | An existing local Tauri application packs to 4.5 MB. egui would need its own text and accessibility work |
| 11 | Own small network and a synthesiser for sound | Stable Audio Open, AudioGen, MusicGen, a library of recordings | The large models need gigabytes and mostly Python, and their weights have terms that limit commercial use. Ours is 337 KB, runs in about a second and has no licence question. The price is 18 sounds and less realism |
| 12 | RMSF stores sound as layers and a seed | The text, or a WAV file | Editable, small, and independent of later models |

## Dependencies for phase 1

| Crate | Why | Licence | Lighter option |
| --- | --- | --- | --- |
| serde, serde_json | Read and write RMSF | MIT or Apache-2.0 | None worth the hand-written parsing |
| schemars | One source for the types and the schema the model must follow | MIT | A hand-kept schema, which drifts |
| sha2 | Asset names | MIT or Apache-2.0 | None |

The sound crate adds no dependency.

The GLB writer for built-in shapes is small enough to write ourselves. `gltf` 1.4.1 is used for reading only; its last release was in 2024. Binary size per crate is to be recorded when task 1 is built.
