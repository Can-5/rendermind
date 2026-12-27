//! Turns RMSF shapes and materials into meshes, textures and GLB files.

mod glb;
mod mesh;
mod texture;

pub use glb::write_glb;
pub use mesh::Mesh;
pub use texture::{Image, paint};

use rmsf::Shape;

/// Makes a mesh from a shape. The built-in one covers all of RMSF; another kernel can take its place.
pub trait GeometryProvider {
    fn mesh(&self, shape: &Shape) -> Mesh;
}

/// Written here in Rust, without outside code.
#[derive(Debug, Default, Clone, Copy)]
pub struct BuiltIn;

impl GeometryProvider for BuiltIn {
    fn mesh(&self, shape: &Shape) -> Mesh {
        mesh::build(shape)
    }
}
