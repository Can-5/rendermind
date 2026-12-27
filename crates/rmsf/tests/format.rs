use rmsf::*;
use serde_json::{Value, json};

const APPLE: &str = include_str!("../../../examples/apple/scene.rmsf.json");

fn apple() -> Value {
    serde_json::from_str(APPLE).unwrap()
}

fn node<'a>(v: &'a mut Value, id: &str) -> &'a mut Value {
    v["nodes"].as_array_mut().unwrap().iter_mut().find(|n| n["id"] == id).unwrap()
}

#[test]
fn the_example_survives_a_round_trip() {
    let scene = from_json(APPLE).unwrap();
    assert_eq!(from_json(&to_json(&scene)).unwrap(), scene);
}

/// Each broken scene must name the place that is wrong.
#[test]
fn problems_are_found_and_named() {
    type Break = fn(&mut Value);
    let cases: &[(&str, Break)] = &[
        ("node apple: material \"gold\" does not exist", |v| node(v, "apple")["content"]["material"] = json!("gold")),
        ("node apple: parent \"nobody\" does not exist", |v| node(v, "apple")["parent"] = json!("nobody")),
        ("nodes: some nodes are their own ancestors", |v| node(v, "apple")["parent"] = json!("apple-stem")),
        ("node Apple 2: id may only have", |v| node(v, "floor")["id"] = json!("Apple 2")),
        ("node apple: id is used twice", |v| node(v, "floor")["id"] = json!("apple")),
        ("node table-top: bevel is 0.5", |v| node(v, "table-top")["content"]["shape"]["bevel"] = json!(0.5)),
        ("node table-top: size is -1", |v| node(v, "table-top")["content"]["shape"]["size"] = json!([-1, 1, 1])),
        ("node apple-stem: parent \"apple\" is scaled unevenly", |v| node(v, "apple")["transform"]["scale"] = json!([1, 2, 1])),
        ("node sun: rotation must be a unit quaternion", |v| node(v, "sun")["transform"]["rotation"] = json!([0, 0, 0, 0])),
        ("node sun: lux is -5", |v| node(v, "sun")["content"]["lux"] = json!(-5)),
        ("node camera: fov is 0", |v| node(v, "camera")["content"]["fov"] = json!(0)),
        ("shot push-in: camera \"apple\" does not exist", |v| v["shots"][0]["camera"] = json!("apple")),
        ("shot push-in: starts at tick 5", |v| v["shots"][0]["start"] = json!(5)),
        ("shots: the scene has no shot", |v| v["shots"] = json!([])),
        ("shots: end at tick 600000", |v| v["duration"] = json!(720000)),
        ("frame_rate: 7/1 is not supported", |v| v["frame_rate"] = json!({"num": 7, "den": 1})),
        ("track camera.translation: needs", |v| v["tracks"][0]["keys"][0]["value"] = json!([1])),
        ("track camera.translation: keys must be in order", |v| v["tracks"][0]["keys"][1]["time"] = json!(0)),
        ("track camera.translation: has a key after the end", |v| v["tracks"][0]["keys"][1]["time"] = json!(999999)),
        ("track ghost.translation: the node does not exist", |v| v["tracks"][0]["node"] = json!("ghost")),
        ("track apple.lookat: only cameras", |v| v["tracks"][1]["node"] = json!("apple")),
        ("material oak: roughness is 3", |v| v["materials"]["oak"]["roughness"] = json!(3)),
        ("environment: ev100 is 99", |v| v["environment"]["ev100"] = json!(99)),
        ("audio a: ends after the scene", |v| v["audio"] = json!([{"id": "a", "start": 1, "duration": 600000, "layers": [{"kind": "rain"}]}])),
        ("audio a: level of rain is 2", |v| v["audio"] = json!([{"id": "a", "start": 0, "duration": 600000, "layers": [{"kind": "rain", "level": 2}]}])),
        ("asset a: file must be", |v| v["assets"] = json!({"a": {"file": "../../etc/passwd", "source": "", "license": ""}})),
    ];
    for (want, change) in cases {
        let mut v = apple();
        change(&mut v);
        let got = from_json(&v.to_string()).expect_err(want).to_string();
        let (place, problem) = want.split_once(": ").unwrap();
        assert!(got.lines().any(|l| l.trim().starts_with(place) && l.contains(problem)), "wanted: {want}\ngot: {got}");
    }
}

#[test]
fn unknown_fields_and_other_files_are_refused() {
    let mut v = apple();
    node(&mut v, "apple")["content"]["colour"] = json!(1);
    assert!(from_json(&v.to_string()).unwrap_err().to_string().contains("colour"));
    assert!(matches!(from_json("{}"), Err(LoadError::NotRmsf)));
    assert!(matches!(from_json("[1"), Err(LoadError::Json(_))));
}

#[test]
fn versions() {
    for (version, ok) in [("1.0", true), ("1.1", true), ("1.99", false), ("2.0", false)] {
        let mut v = apple();
        v["version"] = json!(version);
        v["something_new"] = if ok { v["something_new"].take() } else { json!(1) };
        if ok {
            v.as_object_mut().unwrap().remove("something_new");
            from_json(&v.to_string()).unwrap();
        } else {
            assert!(matches!(from_json(&v.to_string()), Err(LoadError::Newer(_))), "{version}");
        }
    }
    let mut v = apple();
    v["version"] = json!("one");
    assert!(matches!(from_json(&v.to_string()), Err(LoadError::BadVersion(_))));
}

#[test]
fn common_frame_rates_are_exact() {
    for (num, den, ticks) in [(24, 1, 5000), (25, 1, 4800), (30, 1, 4000), (60, 1, 2000), (24000, 1001, 5005), (30000, 1001, 4004)] {
        assert_eq!(FrameRate { num, den }.ticks_per_frame(), Some(ticks));
    }
    assert_eq!(FrameRate { num: 0, den: 0 }.ticks_per_frame(), None);
}

#[test]
fn motion_and_parents() {
    let mut v = apple();
    node(&mut v, "apple")["transform"]["rotation"] = json!([0.0, 0.0, 0.70710677, 0.70710677]);
    node(&mut v, "apple-stem")["transform"] = json!({"translation": [1, 0, 0]});
    let scene = from_json(&v.to_string()).unwrap();
    let sampler = Sampler::new(&scene).unwrap();
    let at = |id: &str, t| sampler.poses(t)[scene.nodes.iter().position(|n| n.id == id).unwrap()];
    let near = |a: V3, b: V3| assert!(length(sub(a, b)) < 1e-4, "{a:?} is not {b:?}");
    // The apple lies on its side, so what was to the right of it is now above.
    near(at("apple-stem", 0).translation, [0.0, 1.75, 0.0]);
    near(at("camera", 0).translation, [0.55, 1.12, 1.45]);
    near(at("camera", 300_000).translation, [0.345, 1.0, 0.935]);
    near(at("camera", 600_000).translation, [0.14, 0.88, 0.42]);
    assert_eq!(at("camera", 0).fov, Some(38.0));
    assert_eq!(sampler.shot(599_999).unwrap().id, "push-in");
    assert!(sampler.shot(600_000).is_none());
}

#[test]
fn projects_check_their_assets() {
    let folder = std::env::temp_dir().join(format!("rmsf-test-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("assets")).unwrap();
    let file = asset_name(b"model", "glb");
    let mut v = apple();
    v["assets"] = json!({"m": {"file": file, "source": "test", "license": "CC0-1.0"}});
    std::fs::write(folder.join(SCENE_FILE), v.to_string()).unwrap();
    assert!(matches!(Project::open(&folder), Err(LoadError::Io(..))));
    std::fs::write(folder.join("assets").join(&file), b"changed").unwrap();
    assert!(matches!(Project::open(&folder), Err(LoadError::AssetChanged(_))));
    std::fs::write(folder.join("assets").join(&file), b"model").unwrap();
    assert_eq!(Project::open(&folder).unwrap().scene.assets.len(), 1);
    std::fs::remove_dir_all(folder).unwrap();
}
