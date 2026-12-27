# RenderMind

Open-source core of a tool that will turn a written prompt into an editable 3D scene and a video.

![A red apple on a wooden table in a sunny room, last frame of the example video](docs/media/apple.jpg)

**What works today (0.2):** you describe a scene in a readable JSON format, RMSF, and one command renders it to video, with sound. A small built-in model makes the sound from a sentence in Turkish or English. No Blender, no editor, no Python.

**What does not exist yet:** writing the scene from a prompt, the desktop application, rigged characters, photorealistic path tracing. See the [roadmap](docs/ROADMAP.md).

## Install (Linux, x86_64)

Download the archive from [Releases](https://github.com/Can-5/rendermind/releases), then:

```
tar xf rendermind-*-linux-x86_64.tar.xz
cd rendermind
./rendermind doctor
```

It needs a graphics card with Vulkan and `ffmpeg`. With `gamescope` installed, rendering is invisible; without it, a tiny window opens meanwhile.

## Use

```
./rendermind new my-scene
./rendermind check my-scene
./rendermind render my-scene -q cinematic -o apple.mp4
```

| Quality | Output | 5 s example on an RTX 3060 Laptop |
| --- | --- | --- |
| `draft` | 640x360 | 5 s |
| `standard` | 1280x720, bounced light | 7 s |
| `high` | 1920x1080, reflections | 7 s |
| `cinematic` | 1920x1080, supersampled, motion blur | 35 s |
| `photoreal` | not available: needs our own path tracer | - |

The output can be `.mp4`, `.webm` or a folder of PNG images.

## Sound

```
./rendermind sound "heavy rain and distant thunder" -o storm.wav --seconds 20
./rendermind sound "sahilde yavaş ayak sesleri" -o beach.wav
./rendermind sound "a ticking clock" --into my-scene
```

A neural network with 346,000 parameters (337 KB, trained for this project on made-up sentences) reads the text and chooses among 18 sounds, each with strength, pace and distance. A synthesiser written in Rust plays them. No recordings are used, everything runs on the processor, and 20 seconds of a storm take about a second. `--seed` gives another version of the same sound.

It knows rain, thunder, wind, sea, stream, fire, birds, crickets, footsteps, engine, traffic, crowd, clock, bell, knock, whoosh, hum and music (soft chords only).

**Limits.** This is not a large generative audio model. It cannot make speech, songs or any other sound, such as a dog, and sounds are recognisable rather than lifelike. On 32 new sentences it got 23 fully right; it finds the sounds well but is weak at pace and distance. It prints what it understood, and in a project you can correct the numbers under `audio`. [Details](docs/MEASUREMENTS.md#sound-model).

## The scene format

A project is a folder with `scene.rmsf.json` and an `assets` folder. Units are real: metres, lux, lumens, nits. Shapes can be boxes, spheres, cylinders, turned outlines, tubes or GLB files. `rendermind schema` prints the JSON Schema, and [the example](examples/apple/scene.rmsf.json) shows most of it.

RMSF knows nothing about the renderer. Godot 4.8 draws today; a Rust path tracer is planned behind the same interface.

## Build

```
cargo test --workspace
tools/package.sh <Godot 4.8 Linux release template>
```

Design: [architecture](docs/ARCHITECTURE.md), [decisions](docs/decisions/README.md), [measurements](docs/MEASUREMENTS.md).

## License

MIT. The release contains the unmodified Godot runtime (MIT, see `third_party/`). FFmpeg is not included.
