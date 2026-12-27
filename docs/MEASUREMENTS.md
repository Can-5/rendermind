# Measurements

27 December 2026. Fedora 45, 16 threads, 16 GB RAM, RTX 3060 Laptop (6 GB, driver 620.85), Intel UHD (Comet Lake). Single runs unless stated, so treat times as indicative.

## Release 0.1.0

The packaged program on the example scene: 5 s, 150 frames, RTX 3060 Laptop, hidden Gamescope display, NVENC. Time is for the whole command.

| Quality | Time | Video memory (Godot's figure) |
| --- | --- | --- |
| Draft | 5.4 s | 60 MB |
| Standard | 6.5 s | 561 MB |
| High | 7.0 s | 1.0 GB |
| Cinematic | 35 s | 1.4 GB |

Sizes: `rendermind` 1.9 MB (static), player 75.8 MB (official template), download 22.4 MB. Five draft renders in a row needed no restart.

The rest of this page is about the experiments that came before.

## Rendering without the editor

The acceptance scene (room, table, Sculta-made apple, camera move; 150 frames) was read from a neutral JSON file by a fixed player on the **official Godot 4.8 release runtime**, sent as raw frames over loopback and encoded by FFmpeg with OpenH264. The scene was written by hand: no prompt was involved. 

| Profile | GPU | Output | Start to first frame | Per frame | VRAM (Godot's figure) | Peak RAM |
| --- | --- | --- | --- | --- | --- | --- |
| Draft | RTX 3060 | 640x360 | 3.0 s | 4 ms | 61 MB | 664 MB |
| Standard | RTX 3060 | 1280x720 | 1.9 s | 14 ms | 541 MB | 888 MB |
| High | RTX 3060 | 1920x1080 | 2.3 s | 24 ms | 783 MB | 906 MB |
| Cinematic | RTX 3060 | 1080p from 4K | 4.1 s | 55 ms | 1.8 GB | 906 MB |
| 4K | RTX 3060 | 3840x2160 | 4.3 s | 81 ms | 1.8 GB | 1.1 GB |
| Draft | Intel UHD | 640x360 | 1.4 s | 19 ms | 70 MB | 324 MB |
| Standard | Intel UHD | 1280x720 | 5.3 s | 100 ms | 506 MB | 513 MB |

Start time includes making the wood texture in script and the discarded warm-up frames. "Cinematic" here had supersampling but no motion blur.

## Runtime size, Linux x86_64

| Runtime | On disk | xz -9 | High, per frame | Peak RAM |
| --- | --- | --- | --- | --- |
| Editor | 138.9 MB | - | - | - |
| Official release template | 75.8 MB | 21.8 MB | 14 ms | 818 MB |
| Trimmed build | 32.3 MB | 9.0 MB | 18 ms | 800 MB |

Both rows were run one after the other on an idle machine, unlike the first table. The last frames match (SSIM 0.99994). The trimmed build seems slower, which `optimize=size` would explain, but that is one or two runs each.

Not like for like in two ways: the trimmed build links the system's C++ library, because no static one is installed here, and it supports only Wayland. A shipped build adds a few MB for these. Link-time optimisation was off.

```
scons platform=linuxbsd target=template_release arch=x86_64 optimize=size lto=none debug_symbols=no use_static_cpp=no \
  disable_path_overrides=no modules_enabled_by_default=no module_{gdscript,gltf,glslang,jpg,webp,hdr,noise,text_server_fb,freetype}_enabled=yes \
  disable_physics_2d=yes disable_physics_3d=yes disable_navigation_2d=yes disable_navigation_3d=yes disable_xr=yes disable_advanced_gui=yes \
  opengl3=no x11=no wayland=yes pulseaudio=no alsa=no speechd=no dbus=no udev=no
```

It took about 5.5 minutes on 12 threads. SCons is a Python tool: needed on the build machine only.

## Findings about Godot

- Official 4.8 templates refuse `--main-pack`. The pack must sit beside the program under the same name.
- With `--headless` the player produced no frame and hung until stopped. Rendering needs a display server.
- **Virtual displays are not equal.** Under `kwin_wayland --virtual`, 3 of the last 12 renders hung, cause not found; earlier ones also failed when Godot connected too early. Under `gamescope --backend headless`, 8 of 8 worked, limited to 60 frames per second.
- Light leaks in under the apple in SDFGI profiles.

## Language model planning

Qwen2.5-Coder 7B Q4_K_M on llama.cpp b13735, output forced to a JSON schema, 4 prompts (one Turkish) with 2 seeds each.

| Check | Result |
| --- | --- |
| Valid JSON | 8 of 8 |
| Duration | 8 of 8 |
| Camera move | 4 of 8. It chose "orbit" for the push towards the apple and for the moving car |
| Object placed on its support by coordinates | **7 of 26** |
| Time per plan | 4 to 9 s |

It also stood the vase on the floor and not on the shelf, so relations need checking too. This is a coding model that happened to be installed, and the sample is small: enough to reject model-written coordinates, not to choose the final model.

llama.cpp with Vulkan: 29.5 MB to download, 75 MB unpacked.

## Sound model

345,872 parameters, 337 KB. 6,000 steps of 256 generated sentences took 56 s on 8 threads of the test machine. A text counts as fully right when all its sounds are found, none is added, and every stated strength, pace and distance is on the right side.

| Hand-written texts | Role | Fully right | Sounds found | Sounds added | Strength, pace, distance |
| --- | --- | --- | --- | --- | --- |
| `prompts-dev` | Used while building | 34 of 34 | 36 of 36 | 0 | 12 of 12 |
| `prompts-test` | Looked at during training | 43 of 44 | 47 of 47 | 0 | 16 of 17 |
| `prompts-hard` | First run 17 of 30, then the training data was widened | 28 of 30 | 15 of 15 | 2 | 2 of 2 |
| `prompts-final` | **Written before the last training, measured once** | **23 of 32** | **16 of 17** | **5** | **2 of 6** |

Only the last row says what to expect from new texts. Three of its four missed limits were within 0.03 of the limit. All lists were written by the same author, so real users will find more gaps.

All 18 sounds were checked by tests (repeatable, no clipping, no offset, louder with strength, duller and quieter with distance) and by looking at their spectrograms. **Nobody has compared them with real recordings in a listening test.**
