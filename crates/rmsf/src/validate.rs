use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::eval::node_order;
use crate::model::*;

/// One problem, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub place: String,
    pub problem: String,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.place, self.problem)
    }
}

const MAX_NODES: usize = 20_000;
const MAX_POINTS: usize = 1_000;
const MAX_SECONDS: u64 = 3_600;
/// Nothing in a scene is further away or larger than this, in metres.
const FAR: f32 = 100_000.0;

struct Check(Vec<Issue>);

impl Check {
    fn need(&mut self, ok: bool, place: &str, problem: impl Into<String>) {
        if !ok {
            self.0.push(Issue { place: place.into(), problem: problem.into() });
        }
    }
    fn range(&mut self, v: f32, lo: f32, hi: f32, place: &str, what: &str) {
        self.need(v >= lo && v <= hi, place, format!("{what} is {v}, allowed is {lo} to {hi}"));
    }
    fn color(&mut self, c: [f32; 3], place: &str, what: &str) {
        self.need(c.iter().all(|v| (0.0..=1.0).contains(v)), place, format!("{what} must have three values from 0 to 1"));
    }
    fn point(&mut self, p: &[f32], place: &str, what: &str) {
        self.need(p.iter().all(|v| v.abs() <= FAR), place, format!("{what} must be finite and within {FAR} m"));
    }
}

/// Everything wrong with a scene. Empty means it can be rendered.
pub fn validate(scene: &Scene) -> Vec<Issue> {
    let mut c = Check(Vec::new());
    timing(scene, &mut c);
    for (id, m) in &scene.materials {
        let at = format!("material {id}");
        c.color(m.color, &at, "color");
        c.range(m.metallic, 0.0, 1.0, &at, "metallic");
        c.range(m.roughness, 0.0, 1.0, &at, "roughness");
        c.need(m.emission.iter().all(|v| (0.0..=1e7).contains(v)), &at, "emission must be 0 to 10000000 nits");
        if let Some(p) = &m.pattern {
            c.color(p.color, &at, "pattern color");
            c.range(p.size, 0.001, 1000.0, &at, "pattern size");
        }
    }
    for (id, a) in &scene.assets {
        let hash = a.file.strip_suffix(".glb").unwrap_or_default();
        let named = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        c.need(named, &format!("asset {id}"), "file must be \"<sha256>.glb\"");
    }
    let e = &scene.environment;
    c.color(e.sky_color, "environment", "sky_color");
    c.range(e.sky_nits, 0.0, 1e6, "environment", "sky_nits");
    c.range(e.ev100, -10.0, 24.0, "environment", "ev100");
    nodes(scene, &mut c);
    tracks(scene, &mut c);
    audio(scene, &mut c);
    c.0
}

fn timing(scene: &Scene, c: &mut Check) {
    let r = scene.frame_rate;
    let Some(step) = r.ticks_per_frame() else {
        c.need(false, "frame_rate", format!("{}/{} is not supported; use 24, 25, 30, 50, 60 or a /1001 variant", r.num, r.den));
        return;
    };
    c.need(step >= TICKS_PER_SECOND / 240, "frame_rate", "more than 240 frames per second");
    c.need(scene.duration >= step, "duration", "shorter than one frame");
    c.need(scene.duration <= MAX_SECONDS * TICKS_PER_SECOND, "duration", format!("longer than {MAX_SECONDS} s"));
    c.need(!scene.shots.is_empty(), "shots", "the scene has no shot");
    let mut at = 0;
    let mut seen = HashSet::new();
    for s in &scene.shots {
        let place = format!("shot {}", s.id);
        c.need(seen.insert(&s.id), &place, "id is used twice");
        c.need(s.start == at, &place, format!("starts at tick {}, but the one before ends at {at}", s.start));
        c.need(s.end > s.start, &place, "has no length");
        let camera = scene.nodes.iter().any(|n| n.id == s.camera && matches!(n.content, Content::Camera { .. }));
        c.need(camera, &place, format!("camera \"{}\" does not exist", s.camera));
        at = s.end;
    }
    c.need(scene.shots.is_empty() || at == scene.duration, "shots", format!("end at tick {at}, the scene at {}", scene.duration));
}

fn nodes(scene: &Scene, c: &mut Check) {
    c.need(scene.nodes.len() <= MAX_NODES, "nodes", format!("more than {MAX_NODES}"));
    let mut by_id = HashMap::new();
    for n in &scene.nodes {
        let at = format!("node {}", n.id);
        let plain = !n.id.is_empty() && n.id.len() <= 64 && n.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
        c.need(plain, &at, "id may only have a-z, 0-9, \"-\" and \"_\", up to 64 characters");
        c.need(by_id.insert(n.id.as_str(), n).is_none(), &at, "id is used twice");
        c.point(&n.transform.translation, &at, "translation");
        scale(&n.transform.scale, &at, c);
        c.need(unit(&n.transform.rotation), &at, "rotation must be a unit quaternion");
        content(scene, &n.content, &at, c);
    }
    let mut parents_known = true;
    for n in &scene.nodes {
        let Some(p) = &n.parent else { continue };
        let at = format!("node {}", n.id);
        let Some(parent) = by_id.get(p.as_str()) else {
            parents_known = false;
            c.need(false, &at, format!("parent \"{p}\" does not exist"));
            continue;
        };
        let even = |s: &[f32]| (s[0] - s[1]).abs() < 1e-5 && (s[1] - s[2]).abs() < 1e-5;
        let mut resized = scene.tracks.iter().filter(|t| t.node == *p && t.property == Property::Scale);
        let ok = even(&parent.transform.scale) && resized.all(|t| t.keys.iter().all(|k| k.value.len() == 3 && even(&k.value)));
        c.need(ok, &at, format!("parent \"{p}\" is scaled unevenly, which would skew its children"));
    }
    if parents_known {
        c.need(node_order(scene).is_some(), "nodes", "some nodes are their own ancestors");
    }
}

fn unit(q: &[f32]) -> bool {
    (q.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 0.01
}

fn scale(s: &[f32], at: &str, c: &mut Check) {
    c.need(s.iter().all(|v| (1e-4..=1e4).contains(v)), at, "scale must be 0.0001 to 10000 on each axis");
}

fn content(scene: &Scene, content: &Content, at: &str, c: &mut Check) {
    match content {
        Content::Group {} => {}
        Content::Shape { shape: s, material } => {
            c.need(scene.materials.contains_key(material), at, format!("material \"{material}\" does not exist"));
            shape(s, at, c);
        }
        Content::Model { asset } => c.need(scene.assets.contains_key(asset), at, format!("asset \"{asset}\" does not exist")),
        Content::Sun { color, lux, angle } => {
            c.color(*color, at, "color");
            c.range(*lux, 0.0, 200_000.0, at, "lux");
            c.range(*angle, 0.0, 90.0, at, "angle");
        }
        Content::Lamp { color, lumen, radius } => {
            c.color(*color, at, "color");
            c.range(*lumen, 0.0, 1e7, at, "lumen");
            c.range(*radius, 0.0, 100.0, at, "radius");
        }
        Content::Camera { fov, look_at } => {
            c.range(*fov, 1.0, 170.0, at, "fov");
            if let Some(p) = look_at {
                c.point(p, at, "look_at");
            }
        }
    }
}

fn shape(shape: &Shape, at: &str, c: &mut Check) {
    const LEAST: f32 = 1e-4;
    match shape {
        Shape::Box { size, bevel } => {
            size.iter().for_each(|v| c.range(*v, LEAST, FAR, at, "size"));
            let most = size.iter().copied().fold(f32::INFINITY, f32::min) / 2.0;
            c.need(*bevel >= 0.0 && *bevel <= most, at, format!("bevel is {bevel}, allowed is 0 to half the smallest side ({most})"));
        }
        Shape::Sphere { radius } => c.range(*radius, LEAST, FAR, at, "radius"),
        Shape::Cylinder { radius, height } => {
            c.range(*radius, LEAST, FAR, at, "radius");
            c.range(*height, LEAST, FAR, at, "height");
        }
        Shape::Lathe { outline, .. } => {
            c.need((2..=MAX_POINTS).contains(&outline.len()), at, format!("outline needs 2 to {MAX_POINTS} points"));
            c.need(outline.iter().all(|p| (0.0..=FAR).contains(&p[0]) && p[1].abs() <= FAR), at, "outline radius must be 0 or more");
            c.need(outline.iter().any(|p| p[0] >= LEAST), at, "outline has no width");
            c.need(outline.windows(2).all(|w| w[0] != w[1]), at, "outline has the same point twice in a row");
        }
        Shape::Sweep { path, radius, end_radius } => {
            c.need((2..=MAX_POINTS).contains(&path.len()), at, format!("path needs 2 to {MAX_POINTS} points"));
            path.iter().for_each(|p| c.point(p, at, "path"));
            c.need(path.windows(2).all(|w| w[0] != w[1]), at, "path has the same point twice in a row");
            c.range(*radius, LEAST, FAR, at, "radius");
            c.range(end_radius.unwrap_or(*radius), LEAST, FAR, at, "end_radius");
        }
    }
}

fn tracks(scene: &Scene, c: &mut Check) {
    let mut seen = HashSet::new();
    for t in &scene.tracks {
        let at = format!("track {}.{}", t.node, format!("{:?}", t.property).to_lowercase());
        c.need(seen.insert((&t.node, t.property)), &at, "the property has two tracks");
        let node = scene.nodes.iter().find(|n| n.id == t.node);
        c.need(node.is_some(), &at, "the node does not exist");
        if matches!(t.property, Property::Fov | Property::LookAt) {
            c.need(node.is_none_or(|n| matches!(n.content, Content::Camera { .. })), &at, "only cameras have this property");
        }
        c.need(!t.keys.is_empty(), &at, "has no keys");
        c.need(t.keys.windows(2).all(|w| w[0].time < w[1].time), &at, "keys must be in order of time, one per moment");
        c.need(t.keys.last().is_none_or(|k| k.time <= scene.duration), &at, "has a key after the end of the scene");
        let width = t.property.width();
        for k in &t.keys {
            if k.value.len() != width {
                c.need(false, &at, format!("the key at tick {} needs {width} value(s)", k.time));
                continue;
            }
            match t.property {
                Property::Translation | Property::LookAt => c.point(&k.value, &at, "value"),
                Property::Scale => scale(&k.value, &at, c),
                Property::Rotation => c.need(unit(&k.value), &at, "rotation must be a unit quaternion"),
                Property::Fov => c.range(k.value[0], 1.0, 170.0, &at, "fov"),
            }
        }
    }
}

fn audio(scene: &Scene, c: &mut Check) {
    let mut seen = HashSet::new();
    for a in &scene.audio {
        let at = format!("audio {}", a.id);
        c.need(seen.insert(&a.id), &at, "id is used twice");
        c.need(a.duration >= TICKS_PER_SECOND / 10, &at, "is shorter than a tenth of a second");
        c.need(a.start.checked_add(a.duration).is_some_and(|end| end <= scene.duration), &at, "ends after the scene");
        c.range(a.gain_db, -60.0, 12.0, &at, "gain_db");
        c.need((1..=32).contains(&a.layers.len()), &at, "needs 1 to 32 layers");
        for l in &a.layers {
            for (v, what) in [(l.level, "level"), (l.pace, "pace"), (l.distance, "distance")] {
                c.range(v, 0.0, 1.0, &at, &format!("{what} of {}", l.kind.name()));
            }
        }
    }
}
