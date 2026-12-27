//! RMSF, the RenderMind Scene Format. Knows nothing about any engine.
//!
//! Metres, right-handed, Y up, cameras look along -Z. Colours are linear Rec.709.
//! Light is physical: lux, lumen, nit. Time is counted in ticks.

mod eval;
mod load;
mod math;
mod model;
mod validate;

pub use eval::{Pose, Sampler, node_order};
pub use load::{LoadError, Project, SCENE_FILE, asset_name, from_json, to_json};
pub use math::{Quat, V3, add, cross, dot, length, normalize, scale, sub};
pub use model::*;
pub use validate::{Issue, validate};

/// JSON Schema of a scene file.
pub fn json_schema() -> serde_json::Value {
    schemars::schema_for!(Scene).to_value()
}
