use std::collections::BTreeMap;

use rmsf::Material;
use serde_json::{Value, json};

use crate::mesh::Mesh;
use crate::texture::paint;

/// Writes one GLB with a node for each mesh. Materials without a mesh are left out.
///
/// `exposure` scales emitted light, because glTF has no unit for it that all engines read alike.
pub fn write_glb(meshes: &[(&str, &Mesh, &str)], materials: &BTreeMap<String, Material>, exposure: f32) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut views: Vec<Value> = Vec::new();
    let mut accessors: Vec<Value> = Vec::new();
    let mut view = |bytes: &[u8], target: Option<u32>| {
        bin.resize(bin.len().next_multiple_of(4), 0);
        let mut v = json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len()});
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        bin.extend_from_slice(bytes);
        views.push(v);
        views.len() - 1
    };

    let used: Vec<(&String, &Material)> = materials.iter().filter(|(id, _)| meshes.iter().any(|m| m.2 == id.as_str())).collect();
    let (mut images, mut textures, mut mats) = (Vec::new(), Vec::new(), Vec::new());
    let mut extensions: Vec<&str> = Vec::new();
    for (id, m) in &used {
        let mut pbr = json!({"metallicFactor": m.metallic, "roughnessFactor": m.roughness});
        if let Some(image) = paint(m) {
            images.push(json!({"bufferView": view(&image.png(), None), "mimeType": "image/png"}));
            textures.push(json!({"source": images.len() - 1, "sampler": 0}));
            pbr["baseColorTexture"] = json!({"index": textures.len() - 1});
        } else {
            pbr["baseColorFactor"] = json!([m.color[0], m.color[1], m.color[2], 1.0]);
        }
        let mut out = json!({"name": id, "pbrMetallicRoughness": pbr});
        let glow = m.emission.map(|v| v * exposure);
        let peak = glow.iter().copied().fold(0.0, f32::max);
        if peak > 0.0 {
            // Factors stop at 1, so brightness goes in the extension.
            out["emissiveFactor"] = json!(glow.map(|v| v / peak));
            out["extensions"] = json!({"KHR_materials_emissive_strength": {"emissiveStrength": peak}});
            extensions = vec!["KHR_materials_emissive_strength"];
        }
        mats.push(out);
    }

    let (mut gl_meshes, mut nodes) = (Vec::new(), Vec::new());
    for (name, m, material) in meshes {
        let size = materials.get(*material).and_then(|m| m.pattern.as_ref()).map_or(1.0, |p| p.size);
        let floats = |it: &mut dyn Iterator<Item = f32>| it.flat_map(f32::to_le_bytes).collect::<Vec<u8>>();
        let bound = |f: fn(f32, f32) -> f32, from: f32| [0, 1, 2].map(|i| m.positions.iter().fold(from, |a, p| f(a, p[i])));
        let mut accessor = |v: usize, kind: &str, component: u32, count: usize| {
            accessors.push(json!({"bufferView": v, "componentType": component, "count": count, "type": kind}));
            accessors.len() - 1
        };
        let position = accessor(view(&floats(&mut m.positions.iter().flatten().copied()), Some(34962)), "VEC3", 5126, m.positions.len());
        let normal = accessor(view(&floats(&mut m.normals.iter().flatten().copied()), Some(34962)), "VEC3", 5126, m.normals.len());
        let uv = accessor(view(&floats(&mut m.uvs.iter().flatten().map(|v| v / size)), Some(34962)), "VEC2", 5126, m.uvs.len());
        let index = accessor(view(&m.indices.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>(), Some(34963)), "SCALAR", 5125, m.indices.len());
        accessors[position]["min"] = json!(bound(f32::min, f32::INFINITY));
        accessors[position]["max"] = json!(bound(f32::max, f32::NEG_INFINITY));
        let mut primitive = json!({"attributes": {"POSITION": position, "NORMAL": normal, "TEXCOORD_0": uv}, "indices": index});
        if let Some(i) = used.iter().position(|(id, _)| id.as_str() == *material) {
            primitive["material"] = json!(i);
        }
        gl_meshes.push(json!({"name": name, "primitives": [primitive]}));
        nodes.push(json!({"name": name, "mesh": gl_meshes.len() - 1}));
    }

    bin.resize(bin.len().next_multiple_of(4), 0);
    let mut doc = json!({
        "asset": {"version": "2.0", "generator": "RenderMind"},
        "scene": 0,
        "scenes": [{"nodes": (0..nodes.len()).collect::<Vec<_>>()}],
        "nodes": nodes, "meshes": gl_meshes, "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": bin.len()}],
        "materials": mats, "extensionsUsed": extensions, "images": images, "textures": textures,
        "samplers": [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}],
    });
    // glTF does not allow empty lists.
    doc.as_object_mut().expect("an object").retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
    let mut text = doc.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');

    let mut out = Vec::with_capacity(28 + text.len() + bin.len());
    out.extend(b"glTF");
    for n in [2, 28 + text.len() + bin.len(), text.len()] {
        out.extend((n as u32).to_le_bytes());
    }
    out.extend(b"JSON");
    out.extend(text);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(bin);
    out
}
