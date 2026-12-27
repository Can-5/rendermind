use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::math::{Quat, V3};

/// Ticks per second. 24, 25, 30 and 60 fps and their NTSC variants all have a whole number of ticks per frame.
pub const TICKS_PER_SECOND: u64 = 120_000;
pub type Ticks = u64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// Always "rmsf".
    pub format: String,
    /// "major.minor"
    pub version: String,
    pub name: String,
    pub frame_rate: FrameRate,
    pub duration: Ticks,
    #[serde(default)]
    pub assets: BTreeMap<String, Asset>,
    #[serde(default)]
    pub materials: BTreeMap<String, Material>,
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub environment: Environment,
    #[serde(default)]
    pub tracks: Vec<Track>,
    /// In order, without gaps, covering the whole duration.
    pub shots: Vec<Shot>,
    /// Since 1.1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioClip>,
    /// Hints for one engine, by engine name. A scene must stay correct without them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

/// Frames per second as a fraction, so 30000/1001 is exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FrameRate {
    pub num: u32,
    pub den: u32,
}

impl FrameRate {
    /// None if a frame is not a whole number of ticks.
    pub fn ticks_per_frame(self) -> Option<Ticks> {
        let t = TICKS_PER_SECOND * u64::from(self.den);
        (self.num > 0 && self.den > 0 && t.is_multiple_of(u64::from(self.num))).then(|| t / u64::from(self.num))
    }
}

/// A file in the project's `assets` folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    /// "<sha256>.glb"
    pub file: String,
    /// Where it came from: an address, or the tool that made it.
    pub source: String,
    /// SPDX name, or a short description.
    pub license: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub color: V3,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    /// Emitted light in nits.
    #[serde(default)]
    pub emission: V3,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<Pattern>,
}

fn default_roughness() -> f32 {
    0.6
}

/// Blends the material's colour with a second one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pattern {
    pub kind: PatternKind,
    pub color: V3,
    /// Size of one repeat, in metres.
    pub size: f32,
    #[serde(default)]
    pub seed: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PatternKind {
    /// Grain along the longest side of a box.
    Wood,
    /// Soft irregular patches.
    Mottle,
    /// Floor boards along X.
    Planks,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// Lower-case letters, digits, "-" and "_".
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default)]
    pub transform: Transform,
    pub content: Content,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Transform {
    pub translation: V3,
    /// Quaternion x, y, z, w.
    pub rotation: Quat,
    pub scale: V3,
}

impl Default for Transform {
    fn default() -> Self {
        Self { translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Content {
    Group {},
    Shape {
        shape: Shape,
        material: String,
    },
    /// A GLB file with its own materials.
    Model {
        asset: String,
    },
    /// Parallel light along the node's -Z.
    Sun {
        color: V3,
        /// On a surface that faces the light.
        lux: f32,
        /// Apparent size in degrees; the real sun is about 0.53. Larger is softer.
        #[serde(default = "default_sun_angle")]
        angle: f32,
    },
    /// Light in all directions.
    Lamp {
        color: V3,
        lumen: f32,
        /// Radius of the glowing ball in metres.
        #[serde(default)]
        radius: f32,
    },
    Camera {
        /// Vertical field of view in degrees.
        fov: f32,
        /// A point in world space to look at. Overrides the node's rotation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        look_at: Option<V3>,
    },
}

fn default_sun_angle() -> f32 {
    0.53
}

/// Shapes stand on y = 0 around the origin, except `sweep`, which follows its path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shape {
    Box {
        size: V3,
        /// Radius of the rounded edges.
        #[serde(default)]
        bevel: f32,
    },
    Sphere {
        radius: f32,
    },
    Cylinder {
        radius: f32,
        height: f32,
    },
    /// An outline of [radius, height] points turned around Y, from bottom to top.
    Lathe {
        outline: Vec<[f32; 2]>,
        /// Draw a smooth curve through the points.
        #[serde(default)]
        smooth: bool,
    },
    /// A round tube along a smooth curve through the points.
    Sweep {
        path: Vec<V3>,
        radius: f32,
        /// Radius at the far end. Same as `radius` if left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_radius: Option<f32>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Environment {
    pub sky_color: V3,
    /// Brightness of the sky in nits.
    pub sky_nits: f32,
    /// Exposure value at ISO 100. Sunny outdoors is about 15, a bright room about 11.
    pub ev100: f32,
    pub tone_curve: ToneCurve,
}

impl Default for Environment {
    fn default() -> Self {
        Self { sky_color: [0.6, 0.75, 1.0], sky_nits: 5000.0, ev100: 13.0, tone_curve: ToneCurve::Agx }
    }
}

impl Environment {
    /// Multiply nits by this to get a scene-linear value where 1.0 is the sensor's limit.
    pub fn exposure(&self) -> f32 {
        1.0 / (1.2 * self.ev100.exp2())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToneCurve {
    Linear,
    Aces,
    Agx,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub node: String,
    pub property: Property,
    #[serde(default)]
    pub interpolation: Interpolation,
    pub keys: Vec<Key>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Property {
    Translation,
    Rotation,
    Scale,
    /// Cameras only.
    Fov,
    /// Cameras only.
    LookAt,
}

impl Property {
    pub fn width(self) -> usize {
        match self {
            Self::Rotation => 4,
            Self::Fov => 1,
            Self::Translation | Self::Scale | Self::LookAt => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    Step,
    Linear,
    /// Starts and stops gently at each key.
    #[default]
    Ease,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub time: Ticks,
    pub value: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub id: String,
    pub camera: String,
    pub start: Ticks,
    pub end: Ticks,
}

/// Synthesised sound. Holds the recipe and not the recording, so it stays small and can be edited.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AudioClip {
    pub id: String,
    pub start: Ticks,
    pub duration: Ticks,
    #[serde(default)]
    pub gain_db: f32,
    /// The same number gives the same sound.
    #[serde(default)]
    pub seed: u32,
    pub layers: Vec<SoundLayer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SoundLayer {
    pub kind: SoundKind,
    /// From faint (0) to strong (1).
    #[serde(default = "half")]
    pub level: f32,
    /// From slow or rare (0) to fast or frequent (1).
    #[serde(default = "half")]
    pub pace: f32,
    /// From close (0) to far away (1).
    #[serde(default = "near")]
    pub distance: f32,
}

fn half() -> f32 {
    0.5
}

fn near() -> f32 {
    0.3
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    Rain,
    Thunder,
    Wind,
    Sea,
    Stream,
    Fire,
    Birds,
    Crickets,
    Footsteps,
    Engine,
    Traffic,
    Crowd,
    Clock,
    Bell,
    Knock,
    Whoosh,
    Hum,
    Music,
}

impl SoundKind {
    pub const ALL: [Self; 18] = [
        Self::Rain,
        Self::Thunder,
        Self::Wind,
        Self::Sea,
        Self::Stream,
        Self::Fire,
        Self::Birds,
        Self::Crickets,
        Self::Footsteps,
        Self::Engine,
        Self::Traffic,
        Self::Crowd,
        Self::Clock,
        Self::Bell,
        Self::Knock,
        Self::Whoosh,
        Self::Hum,
        Self::Music,
    ];

    pub fn name(self) -> String {
        format!("{self:?}").to_lowercase()
    }
}
