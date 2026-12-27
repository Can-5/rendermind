# Architecture

## Verdict on the brief

The core of the brief holds: Rust core, an engine-neutral scene format, a replaceable renderer, no Blender. An experiment rendered the acceptance scene to MP4 through an official Godot runtime, without the editor, from a neutral scene file ([measurements](MEASUREMENTS.md)).

Seven points should change:

| Brief | Problem | Change |
| --- | --- | --- |
| Models produce geometry and object positions | A local 7B model placed 19 of 26 objects wrongly by coordinates | Models write a plan of objects and relations. A Rust solver computes positions |
| Five specialist models from the start | No training data, and five sets of weights on one small GPU | One language model with one plan schema. Director and Motion begin as rule libraries. A role gets its own model when an evaluation shows it needs one |
| Godot covers the profiles up to Photoreal | Godot has no path tracer | Godot covers Draft to Cinematic. Photoreal is shown as unavailable until our renderer exists |
| RenderMind Engine is a general engine, built last | A second real-time engine repeats what Godot does well | Its first form is an offline path tracer that reads RMSF. That is smaller and supplies what Godot lacks |
| About 14 crates, plus `models/`, `training/`, `engine/`, `formats/` | Empty boundaries harden before anyone knows where they belong | Start with 6 crates and split when there is a reason |
| Generated 3D assets | TRELLIS.2 (MIT) asks for 24 GB of VRAM. Hunyuan3D 2.1 excludes the EU, UK and South Korea | Procedural geometry plus a curated CC0 library first. Model-made assets later, on a server worker |
| Web and mobile clients | Need accounts, hosting and a job API | After the desktop product. The worker protocol is designed so it can be moved off the machine |

## Data flow

```
prompt
  -> planner     language model, output forced to the Plan schema
  -> Plan        objects, relations, mood, shots. No coordinates
  -> solver      sizes, placement, light rig, camera path (Rust, deterministic)
  -> RMSF        validated, versioned, editable, saved in the project
  -> adapter     RMSF -> what one engine needs
  -> worker      separate process, returns raw frames
  -> composer    FFmpeg process -> MP4, WebM or image sequence
```

The user edits RMSF. A new render starts there and does not call the model again. The same RMSF and seed give the same scene.

Plan and RMSF are separate formats because they change for different reasons: Plan is shaped by what a model can write reliably, RMSF by what a renderer must know.

## Workspace

```
crates/
  rmsf/        types, JSON read and write, validation, version migration
  planner/     (phase 2) prompt -> Plan (model process, schema, retry), solver -> RMSF
  geometry/    GeometryProvider trait, built-in primitives, lathe, sweep, bevel
  engine/      EngineAdapter trait, profiles, capabilities; Godot adapter
  render/      worker process, job queue, frame transport, FFmpeg
  sound/       text -> layers (small network), layers -> samples (synthesiser)
  cli/         rendermind new | check | render | sound | schema | doctor
apps/desktop/  Tauri + TypeScript (phase 3)
player/        the fixed Godot project that draws compiled scenes
docs/  spikes/
```

`rmsf` depends on no other crate here. Storage, assets and model downloads begin as modules and become crates when a second user of them appears.

## RMSF

- **Project** is a folder: `scene.rmsf.json` and `assets/<sha256>.glb`. Naming assets by content removes duplicates, and a changed file is noticed. Packing it as one zip file is planned.
- **Conventions**: metres, right-handed, Y up, camera looks along -Z, as in glTF. Colours are linear Rec.709. Light uses physical units (lux, lumen, nit), or two engines cannot agree on brightness.
- **Time** is a whole number of ticks at 120,000 per second, so 24, 25, 30, 60 and 29.97 fps all land on exact values.
- **Content**: node tree, geometry (GLB asset or a parametric recipe), metallic-roughness materials, procedural patterns, sun and lamps, cameras, environment, tracks with keyframes and interpolation, shots, and for each asset its source and licence. Image textures come inside GLB assets. `rendermind schema` prints the full schema.
- **Validation** covers types, unknown fields, ranges, missing references, cycles, gaps between shots and keys outside the timeline. Each problem names its node.
- **Versioning**: `major.minor`. Each future major step gets one migration function and a stored sample file as its test; there is none yet. Newer files are refused with a clear message, never half read.
- **Engine extras** live under `extensions.<engine>`. They may improve an image; a scene must stay correct without them.

RMSF refers to GLB and does not replace it. glTF has no shots, render settings or asset provenance. OpenUSD has these, but its reference implementation is a large C++ library, against the size goal.

## Engine boundary

```rust
trait EngineAdapter {
    fn qualities(&self) -> &[Quality];
    fn check(&self, project: &Project, quality: Quality) -> Vec<Unsupported>;
    fn compile(&self, project: &Project, quality: Quality, folder: &Path) -> Result<Compiled>;
    fn command(&self, compiled: &Compiled) -> Result<Command>;
}
```

`check` runs first and its result is shown to the user, so nothing is dropped silently. `RenderMindEngineAdapter` exists, offers no quality and refuses every scene.

**Godot adapter.** `player/` is one fixed Godot project, 8 KB when packed. It loads compiled scene data and GLB files at run time. No GDScript is ever generated. Rust computes every pose of every frame and converts physical light to exposed values, so a second engine gets the same motion and brightness.

Godot's indirect light works in 5 cm cells. Walls thinner than about 20 cm let sky light through at the corners, so build rooms with thick walls.

**Worker.** Each render is its own process, so an engine crash or a full GPU does not take the application down. It connects to the Rust side over loopback TCP with a one-time token and sends progress and raw frames. Rust passes frames to FFmpeg's input. No frames touch the disk, cancelling means ending two processes, and the transport is the same on every system. A worker that dies or is silent for 45 s is restarted, three attempts in all. A queue comes with the desktop application.

**Resuming** is planned, not built. A shot is rendered in segments of about 2 s. Finished segments stay valid. Each segment first draws discarded warm-up frames, because Godot's global illumination builds up over time. Whether segment joins are invisible is not tested yet (task 9).

## Quality profiles

| Profile | Output | Godot settings | Available |
| --- | --- | --- | --- |
| Draft | 640x360 | Direct light, shadows | Yes |
| Standard | 1280x720 | SDFGI, SSAO, SSIL, 2x MSAA | Yes |
| High | 1920x1080 | + SSR, 4x MSAA | Yes |
| Cinematic | 1920x1080 | + 1.5x supersampling, 6 moments per frame blended into motion blur | Yes |
| Photoreal | up to 4K | Not possible in Godot. Path tracer | Phase 5 |

What Godot will not do well: glass and caustics, exact reflections of things off screen, clean indirect light on small objects. The experiment shows the last one: a bright rim leaks in under the apple. Godot also has no built-in motion blur, so sub-frames must be blended.

## Future renderer

An offline path tracer on `wgpu`, reading RMSF directly.

| Option | For | Against |
| --- | --- | --- |
| **wgpu 31 + own path tracer** | Vulkan, Metal, DX12, small, MIT/Apache | Ray queries still experimental, and reports differ by backend. Needs a compute BVH fallback |
| Bevy + Solari | Working ray-traced lighting to learn from | Documented as experimental. Its path tracer is for validation. Brings a whole engine and its release cycle |
| ash (Vulkan only) | Full, stable hardware ray tracing | Far more code, and macOS needs a translation layer |
| rend3 | Simple | Last release 2022 |

Bevy Solari stays a reference, not a dependency.

## Geometry and Sculta

Sculta 0.5.1 was used for the apple. It is capable: watertight booleans, bevels, 3.3 MB npm package, GLB output, 63 ms for this model.

It is not a dependency, for two reasons:
- **Licence.** GPL-3.0-or-later. Linking the crate would put the application under the GPL. Running it as a separate program is normally treated as separate works, but the FSF's older FAQ warns that intimate data exchange can change that. A commercial release needs a lawyer's answer.
- **Age.** The repository was created on 2 December 2026 and is at 0.5.

`GeometryProvider` keeps it replaceable. The built-in provider covers primitives, lathe, sweep and bevel. If booleans are needed, `manifold3d` (Apache-2.0) is the first candidate. Sculta can be an optional add-on that the user installs.

## Sound

```
text -> network -> layers {kind, level, pace, distance} -> synthesiser -> WAV -> FFmpeg
```

RMSF 1.1 stores the layers and a seed under `audio`, not the text and not a recording. So a user can correct what the model misread, the file stays small, and the same scene always gives the same sound. This is the same split as for scenes: the model chooses, Rust computes.

The network hashes letter groups of each word, which copes with Turkish endings and typing errors. Three convolutions let a word see its neighbours. Then each kind of sound has its own attention over the words and its own four outputs. Training is plain Rust in `crates/sound/examples/train`, with hand-written slopes that a test compares with small steps. The sentences are generated by our own code, so no data licence applies.

A larger audio model can later stand beside this one as an optional download. It would add recordings to a scene as assets.

## Video

FFmpeg as a separate process. The build we ship must be LGPL, which excludes x264 and x265. Encoders: the GPU's own H.264 or AV1, then OpenH264, SVT-AV1 for WebM. H.264 patent terms need checking before a commercial release. Linking FFmpeg into Rust was rejected: harder builds, and a decoder crash would take the application with it.

## Security

- Prompts, model output, project files and GLB files are untrusted. All are size-limited and validated in Rust before a worker sees them.
- Asset paths inside a project are hashes, so a project cannot point outside its folder.
- Model output is data. Nothing from it is executed.
- The worker socket listens on loopback only and needs the token.
- Downloaded components are checked against signed SHA-256 lists.
