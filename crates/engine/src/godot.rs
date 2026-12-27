use std::collections::BTreeMap;
use std::f32::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use geometry::{BuiltIn, GeometryProvider, Mesh, write_glb};
use rmsf::{Content, LoadError, Pose, Project, Sampler, Scene, Shape, ToneCurve};
use serde_json::{Value, json};

use crate::{Compiled, EngineAdapter, EngineError, Profile, Quality, Unsupported};

/// Draws with the Godot runtime and the fixed project in `player/`. No script is made for a scene.
pub struct GodotAdapter {
    /// The player program. Its `.pck` file lies beside it.
    pub runtime: PathBuf,
    pub geometry: Box<dyn GeometryProvider>,
}

/// Part of the frame time the shutter is open.
const SHUTTER: f64 = 0.5;

impl GodotAdapter {
    pub fn new(runtime: PathBuf) -> Self {
        Self { runtime, geometry: Box::new(BuiltIn) }
    }
}

impl EngineAdapter for GodotAdapter {
    fn name(&self) -> &'static str {
        "godot"
    }

    fn qualities(&self) -> &'static [Quality] {
        &[Quality::Draft, Quality::Standard, Quality::High, Quality::Cinematic]
    }

    fn check(&self, _: &Project, quality: Quality) -> Vec<Unsupported> {
        if self.qualities().contains(&quality) {
            Vec::new()
        } else {
            vec![Unsupported(format!("quality \"{quality}\" needs a path tracer, which Godot does not have; the best here is cinematic"))]
        }
    }

    fn compile(&self, project: &Project, quality: Quality, folder: &Path) -> Result<Compiled, EngineError> {
        let missing = self.check(project, quality);
        let (Some(p), true) = (Profile::of(quality), missing.is_empty()) else {
            return Err(EngineError::Unsupported(missing));
        };
        let scene = &project.scene;
        // Light is scaled by the exposure here, so the engine never sees large physical numbers.
        let exposure = scene.environment.exposure();

        let mut cache: Vec<(&Shape, Mesh)> = Vec::new();
        for n in &scene.nodes {
            if let Content::Shape { shape, .. } = &n.content
                && !cache.iter().any(|(s, _)| *s == shape)
            {
                cache.push((shape, self.geometry.mesh(shape)));
            }
        }
        let meshes: Vec<(&str, &Mesh, &str)> = scene
            .nodes
            .iter()
            .filter_map(|n| {
                let Content::Shape { shape, material } = &n.content else { return None };
                Some((n.id.as_str(), &cache.iter().find(|(s, _)| *s == shape)?.1, material.as_str()))
            })
            .collect();
        fs::write(folder.join("shapes.glb"), write_glb(&meshes, &scene.materials, exposure))?;

        let motion = motion(scene, p.samples)?;
        let e = &scene.environment;
        let job = json!({
            "width": p.width, "height": p.height, "supersample": p.supersample, "msaa": p.msaa, "shadow_size": p.shadow_size,
            "gi": p.global_illumination, "ao": p.ambient_occlusion, "reflections": p.reflections, "warmup": p.warmup, "samples": p.samples,
            "shapes": folder.join("shapes.glb"),
            "nodes": scene.nodes.iter().map(|n| node(project, n, exposure)).collect::<Result<Vec<_>, _>>()?,
            "sky": {"color": e.sky_color, "energy": e.sky_nits * exposure},
            "tone_curve": match e.tone_curve { ToneCurve::Linear => "linear", ToneCurve::Aces => "aces", ToneCurve::Agx => "agx" },
            "still": motion.still, "moving": motion.moving, "path": motion.path, "cameras": motion.cameras,
        });
        let file = folder.join("job.json");
        fs::write(&file, job.to_string())?;
        Ok(Compiled { job: file, width: p.width, height: p.height, frames: motion.cameras.len() as u64, samples: p.samples })
    }

    fn command(&self, compiled: &Compiled) -> Result<Command, EngineError> {
        if !self.runtime.is_file() || !self.runtime.with_extension("pck").is_file() {
            return Err(EngineError::RuntimeMissing(self.runtime.clone()));
        }
        let mut c = Command::new(&self.runtime);
        c.args(["--audio-driver", "Dummy", "--disable-vsync", "--"]).arg(&compiled.job);
        Ok(c)
    }
}

fn node(project: &Project, n: &rmsf::Node, exposure: f32) -> Result<Value, EngineError> {
    // Godot multiplies a light's energy by pi before shading, so one unit of energy lights a white surface to 1.
    Ok(match &n.content {
        Content::Group {} => json!({"id": n.id, "kind": "group"}),
        Content::Shape { .. } => json!({"id": n.id, "kind": "shape"}),
        Content::Model { asset } => {
            let a = project.scene.assets.get(asset).ok_or_else(|| EngineError::Load(LoadError::AssetChanged(asset.clone())))?;
            json!({"id": n.id, "kind": "model", "file": fs::canonicalize(project.asset_path(&a.file))?})
        }
        Content::Sun { color, lux, angle } => json!({"id": n.id, "kind": "sun", "color": color, "energy": lux / PI * exposure, "angle": angle}),
        Content::Lamp { color, lumen, radius } => {
            let energy = lumen / (4.0 * PI) / PI * exposure;
            // Beyond this distance the light is too weak to see.
            json!({"id": n.id, "kind": "lamp", "color": color, "energy": energy, "radius": radius, "range": (energy / 0.001).sqrt().clamp(0.5, 500.0)})
        }
        Content::Camera { .. } => json!({"id": n.id, "kind": "camera"}),
    })
}

struct Motion<'a> {
    still: BTreeMap<&'a str, Vec<f32>>,
    moving: Vec<&'a str>,
    /// For every image, the poses of the moving nodes.
    path: Vec<Vec<Vec<f32>>>,
    /// For every frame, the camera in use.
    cameras: Vec<&'a str>,
}

fn motion(scene: &Scene, samples: u32) -> Result<Motion<'_>, EngineError> {
    let broken = || EngineError::Load(LoadError::Invalid(rmsf::validate(scene)));
    let sampler = Sampler::new(scene).ok_or_else(broken)?;
    let step = scene.frame_rate.ticks_per_frame().ok_or_else(broken)?;
    let frames = scene.duration / step;
    let mut cameras = Vec::new();
    let mut all: Vec<Vec<Pose>> = Vec::new();
    for f in 0..frames {
        let start = f * step;
        cameras.push(sampler.shot(start).ok_or_else(broken)?.camera.as_str());
        for k in 0..samples {
            let open = SHUTTER * step as f64 * f64::from(k) / f64::from(samples);
            all.push(sampler.poses(start + open as u64));
        }
    }
    let first = all.first().ok_or_else(broken)?.clone();
    let numbers = |p: &Pose| -> Vec<f32> { p.translation.into_iter().chain(p.rotation).chain(p.scale).chain(p.fov).collect() };
    let (moving, still): (Vec<_>, Vec<_>) = scene.nodes.iter().map(|n| n.id.as_str()).enumerate().partition(|(i, _)| all.iter().any(|p| p[*i] != first[*i]));
    Ok(Motion {
        still: still.iter().map(|(i, id)| (*id, numbers(&first[*i]))).collect(),
        path: all.iter().map(|p| moving.iter().map(|(i, _)| numbers(&p[*i])).collect()).collect(),
        moving: moving.iter().map(|(_, id)| *id).collect(),
        cameras,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RenderMindEngineAdapter;

    fn apple() -> Project {
        Project::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/apple"))).unwrap()
    }

    #[test]
    fn the_example_compiles_for_the_player() {
        let folder = std::env::temp_dir().join(format!("rm-engine-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let c = GodotAdapter::new("none".into()).compile(&apple(), Quality::Cinematic, &folder).unwrap();
        assert_eq!((c.width, c.height, c.frames, c.samples), (1920, 1080, 150, 6));
        let job: Value = serde_json::from_slice(&fs::read(&c.job).unwrap()).unwrap();
        assert_eq!(job["moving"], json!(["camera"]));
        assert_eq!(job["path"].as_array().unwrap().len(), 900);
        assert_eq!(job["path"][0][0].as_array().unwrap().len(), 11);
        let glb = fs::read(folder.join("shapes.glb")).unwrap();
        assert_eq!(&glb[..4], b"glTF");
        assert_eq!(u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize, glb.len());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_cannot_be_done_is_said() {
        let godot = GodotAdapter::new("none".into());
        assert!(godot.check(&apple(), Quality::High).is_empty());
        assert_eq!(godot.check(&apple(), Quality::Photoreal).len(), 1);
        assert!(matches!(godot.compile(&apple(), Quality::Photoreal, Path::new("/nowhere")), Err(EngineError::Unsupported(_))));
        for q in Quality::ALL {
            assert!(!RenderMindEngineAdapter.check(&apple(), q).is_empty());
            assert_eq!(Profile::of(q).is_some(), godot.qualities().contains(&q));
        }
    }
}
