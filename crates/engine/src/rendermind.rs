use std::path::Path;
use std::process::Command;

use rmsf::Project;

use crate::{Compiled, EngineAdapter, EngineError, Quality, Unsupported};

/// Holds the place of RenderMind's own path tracer. **It is not written yet**, so it offers no quality and refuses every scene.
#[derive(Debug, Default, Clone, Copy)]
pub struct RenderMindEngineAdapter;

impl RenderMindEngineAdapter {
    fn missing() -> Vec<Unsupported> {
        vec![Unsupported("RenderMind Engine is planned and does not exist yet".into())]
    }
}

impl EngineAdapter for RenderMindEngineAdapter {
    fn name(&self) -> &'static str {
        "rendermind"
    }
    fn qualities(&self) -> &'static [Quality] {
        &[]
    }
    fn check(&self, _: &Project, _: Quality) -> Vec<Unsupported> {
        Self::missing()
    }
    fn compile(&self, _: &Project, _: Quality, _: &Path) -> Result<Compiled, EngineError> {
        Err(EngineError::Unsupported(Self::missing()))
    }
    fn command(&self, _: &Compiled) -> Result<Command, EngineError> {
        Err(EngineError::Unsupported(Self::missing()))
    }
}
