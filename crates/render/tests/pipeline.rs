//! Runs the whole path with a stand-in for the renderer: a small shell script that speaks the same protocol.
#![cfg(target_os = "linux")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use engine::{Compiled, EngineAdapter, EngineError, Quality, Unsupported};
use render::{Display, Progress, RenderError, Request, render};
use rmsf::Project;

const HELLO: &str = "exec 3<>/dev/tcp/127.0.0.1/$RM_PORT; printf 'RM1 %s 320 240\\n' $RM_TOKEN >&3; ";

struct Script(String);

impl EngineAdapter for Script {
    fn name(&self) -> &'static str {
        "script"
    }
    fn qualities(&self) -> &'static [Quality] {
        &[Quality::Draft]
    }
    fn check(&self, _: &Project, _: Quality) -> Vec<Unsupported> {
        Vec::new()
    }
    fn compile(&self, _: &Project, _: Quality, folder: &Path) -> Result<Compiled, EngineError> {
        Ok(Compiled { job: folder.join("job"), width: 320, height: 240, frames: 10, samples: 2 })
    }
    fn command(&self, _: &Compiled) -> Result<Command, EngineError> {
        let mut c = Command::new("bash");
        c.args(["-c", &self.0]);
        Ok(c)
    }
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("rm-test-{name}-{}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn files(&self) -> Vec<String> {
        fs::read_dir(&self.0).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(script: &str, output: &Path, cancel_at: Option<u64>) -> (Result<render::Report, RenderError>, u32) {
    let project = Project::open(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/apple"))).unwrap();
    let cancel = AtomicBool::new(false);
    let mut attempts = 0;
    let request = Request { project: &project, engine: &Script(script.into()), quality: Quality::Draft, output, display: Display::Desktop, cancel: &cancel };
    let result = render(&request, |p| match p {
        Progress::Starting { attempt } => attempts = attempt,
        Progress::Frame { done, .. } => cancel.store(cancel_at == Some(done), Ordering::Relaxed),
    });
    (result, attempts)
}

#[test]
fn images_become_a_video() {
    let f = Folder::new("video");
    let out = f.0.join("a.mp4");
    let send = format!("{HELLO} head -c $((320*240*4*20)) /dev/zero >&3; echo '{{\"gpu\":\"test\",\"video_memory\":5}}' >&3");
    let (r, attempts) = run(&send, &out, None);
    let r = r.unwrap();
    assert_eq!((r.frames, r.gpu.as_str(), r.video_memory, attempts), (10, "test", 5, 1));
    assert_eq!(f.files(), ["a.mp4"]);
    let probe =
        Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=nb_frames,color_space,color_primaries,color_transfer", "-of", "csv=p=0"]).arg(&out).output().unwrap();
    assert_eq!(String::from_utf8(probe.stdout).unwrap().lines().next().unwrap(), "bt709,bt709,bt709,10");
    let probe = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=codec_name,channels,sample_rate", "-of", "csv=p=0"])
        .arg(&out)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(probe.stdout).unwrap().trim(), "aac,48000,2");
    // PNG images go to a folder, which must be new.
    let images = f.0.join("images");
    run(&send, &images, None).0.unwrap();
    // Ten images and the sound of the scene.
    assert_eq!(fs::read_dir(&images).unwrap().count(), 11);
    assert!(images.join("audio.wav").is_file());
    assert!(matches!(run(&send, &images, None).0, Err(RenderError::OutputExists(_))));
}

#[test]
fn a_renderer_that_dies_is_restarted_and_leaves_nothing() {
    let f = Folder::new("dies");
    let (r, attempts) = run(&format!("{HELLO} head -c 700000 /dev/zero >&3; echo broken pipe dream >&2"), &f.0.join("a.mp4"), None);
    let text = r.unwrap_err().to_string();
    assert!(text.contains("stopped early") && text.contains("broken pipe dream"), "{text}");
    assert_eq!(attempts, 3);
    assert!(f.files().is_empty(), "{:?}", f.files());
}

#[test]
fn strangers_are_ignored() {
    let f = Folder::new("token");
    let (r, _) = run("exec 3<>/dev/tcp/127.0.0.1/$RM_PORT; printf 'RM1 00000000000000000000000000000000 320 240\\n' >&3", &f.0.join("a.mp4"), None);
    assert!(r.unwrap_err().to_string().contains("before it was ready"));
}

#[test]
fn cancelling_ends_the_processes_and_removes_the_file() {
    let f = Folder::new("cancel");
    let mark = f.0.join("mark").display().to_string();
    let (r, _) = run(&format!("{HELLO} head -c 700000 /dev/zero >&3; (sleep 2; touch {mark}) & sleep 60"), &f.0.join("a.webm"), Some(1));
    assert!(matches!(r, Err(RenderError::Cancelled)));
    std::thread::sleep(std::time::Duration::from_millis(2300));
    // The child of the child is gone too, or it would have left its mark.
    assert!(f.files().is_empty(), "{:?}", f.files());
}
