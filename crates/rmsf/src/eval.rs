//! What the scene looks like at one moment. Every engine uses this, so motion is the same in all of them.

use std::collections::HashMap;

use crate::math::{Quat, V3, add, look_rotation, quat_mul, quat_normalize, quat_rotate, slerp, sub};
use crate::model::*;

/// A node's place in the world. Scale is per axis; a rotated child of an unevenly scaled parent is refused by validation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub translation: V3,
    pub rotation: Quat,
    pub scale: V3,
    /// Vertical field of view, for cameras.
    pub fov: Option<f32>,
}

/// Node indices with every parent before its children. None if there is a loop or an unknown parent.
pub fn node_order(scene: &Scene) -> Option<Vec<usize>> {
    let index: HashMap<&str, usize> = scene.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let mut children = vec![Vec::new(); scene.nodes.len()];
    let mut order = Vec::with_capacity(scene.nodes.len());
    for (i, n) in scene.nodes.iter().enumerate() {
        match &n.parent {
            Some(p) => children[*index.get(p.as_str())?].push(i),
            None => order.push(i),
        }
    }
    let mut next = 0;
    while next < order.len() {
        order.extend_from_slice(&children[order[next]]);
        next += 1;
    }
    (order.len() == scene.nodes.len()).then_some(order)
}

pub struct Sampler<'a> {
    scene: &'a Scene,
    order: Vec<usize>,
    parents: Vec<Option<usize>>,
    tracks: HashMap<(&'a str, Property), &'a Track>,
}

impl<'a> Sampler<'a> {
    /// None if the node tree is broken; a validated scene always works.
    pub fn new(scene: &'a Scene) -> Option<Self> {
        let parents = scene.nodes.iter().map(|n| n.parent.as_ref().and_then(|p| scene.nodes.iter().position(|m| m.id == *p))).collect();
        let tracks = scene.tracks.iter().map(|t| ((t.node.as_str(), t.property), t)).collect();
        Some(Self { scene, order: node_order(scene)?, parents, tracks })
    }

    /// World pose of every node, in the order of `scene.nodes`.
    pub fn poses(&self, time: Ticks) -> Vec<Pose> {
        let still = Pose { translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], fov: None };
        let mut out = vec![still; self.scene.nodes.len()];
        for &i in &self.order {
            let n = &self.scene.nodes[i];
            let v3 = |p, or: V3| self.value(&n.id, p, time).map_or(or, |v| [v[0], v[1], v[2]]);
            let mut pose = Pose {
                translation: v3(Property::Translation, n.transform.translation),
                rotation: quat_normalize(self.value(&n.id, Property::Rotation, time).unwrap_or(n.transform.rotation)),
                scale: v3(Property::Scale, n.transform.scale),
                fov: None,
            };
            if let Some(p) = self.parents[i] {
                let p = out[p];
                let mul = |a: V3, b: V3| [a[0] * b[0], a[1] * b[1], a[2] * b[2]];
                pose.translation = add(p.translation, quat_rotate(p.rotation, mul(p.scale, pose.translation)));
                pose.rotation = quat_normalize(quat_mul(p.rotation, pose.rotation));
                pose.scale = mul(p.scale, pose.scale);
            }
            if let Content::Camera { fov, look_at } = &n.content {
                pose.fov = Some(self.value(&n.id, Property::Fov, time).map_or(*fov, |v| v[0]));
                let target = self.value(&n.id, Property::LookAt, time).map(|v| [v[0], v[1], v[2]]).or(*look_at);
                if let Some(t) = target {
                    pose.rotation = look_rotation(sub(t, pose.translation));
                }
            }
            out[i] = pose;
        }
        out
    }

    pub fn shot(&self, time: Ticks) -> Option<&'a Shot> {
        self.scene.shots.iter().find(|s| s.start <= time && time < s.end)
    }

    fn value(&self, node: &str, property: Property, time: Ticks) -> Option<[f32; 4]> {
        let track = self.tracks.get(&(node, property))?;
        let four = |k: &Key| [0, 1, 2, 3].map(|i| k.value.get(i).copied().unwrap_or(0.0));
        let after = track.keys.partition_point(|k| k.time <= time);
        if after == 0 {
            return track.keys.first().map(four);
        }
        let a = &track.keys[after - 1];
        let Some(b) = track.keys.get(after) else { return Some(four(a)) };
        let t = (time - a.time) as f32 / (b.time - a.time) as f32;
        let t = match track.interpolation {
            Interpolation::Step => 0.0,
            Interpolation::Linear => t,
            Interpolation::Ease => t * t * (3.0 - 2.0 * t),
        };
        let (a, b) = (four(a), four(b));
        Some(if property == Property::Rotation { slerp(quat_normalize(a), quat_normalize(b), t) } else { [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t) })
    }
}
