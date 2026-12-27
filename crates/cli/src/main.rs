use std::error::Error;
use std::fs;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::{Parser, Subcommand, ValueEnum};
use engine::{EngineAdapter, GodotAdapter, Quality, RenderMindEngineAdapter};
use render::{Display, Format, Progress, Request, find_encoder, find_program};
use rmsf::{Project, SCENE_FILE};

const EXAMPLE: &str = include_str!("../../../examples/apple/scene.rmsf.json");

/// Renders RMSF scenes to video.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Make a project folder with an example scene: an apple on a table in a sunny room
    New { folder: PathBuf },
    /// Look for mistakes in a scene
    Check {
        /// Project folder or scene file
        project: PathBuf,
    },
    /// Render a scene
    Render {
        /// Project folder or scene file
        project: PathBuf,
        /// video.mp4, video.webm, or a new folder name for PNG images
        #[arg(short, long, default_value = "video.mp4")]
        output: PathBuf,
        #[arg(short, long, value_enum, default_value = "high")]
        quality: QualityArg,
        /// Where the renderer opens its window
        #[arg(long, value_enum, default_value = "auto")]
        display: DisplayArg,
        /// The rm-player program, if it is not in its usual place
        #[arg(long, env = "RENDERMIND_PLAYER")]
        player: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "godot")]
        engine: EngineArg,
    },
    /// Print the JSON Schema of the scene format
    Schema,
    /// Check that everything needed for rendering is there
    Doctor,
}

#[derive(Clone, Copy, ValueEnum)]
enum QualityArg {
    Draft,
    Standard,
    High,
    Cinematic,
    /// Not available yet
    Photoreal,
}

#[derive(Clone, Copy, ValueEnum)]
enum DisplayArg {
    /// Hidden if Gamescope is installed, otherwise the desktop
    Auto,
    /// Invisible, through Gamescope
    Hidden,
    /// A tiny window on the desktop
    Desktop,
}

#[derive(Clone, Copy, ValueEnum)]
enum EngineArg {
    Godot,
    /// Not available yet
    Rendermind,
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command) -> Result<(), Box<dyn Error>> {
    match command {
        Command::New { folder } => {
            let file = folder.join(SCENE_FILE);
            if file.exists() {
                return Err(format!("{} already exists", file.display()).into());
            }
            fs::create_dir_all(folder.join("assets"))?;
            fs::write(&file, EXAMPLE)?;
            println!("Made {}\nRender it with: rendermind render \"{}\"", file.display(), folder.display());
        }
        Command::Check { project } => {
            let s = Project::open(&project)?.scene;
            let seconds = s.duration as f64 / rmsf::TICKS_PER_SECOND as f64;
            println!("{}: no problems. {seconds} s, {} nodes, {} materials, {} shot(s)", s.name, s.nodes.len(), s.materials.len(), s.shots.len());
        }
        Command::Render { project, output, quality, display, player, engine } => {
            let engine: Box<dyn EngineAdapter> = match engine {
                EngineArg::Godot => Box::new(GodotAdapter::new(player.or_else(find_player).unwrap_or_else(|| "rm-player".into()))),
                EngineArg::Rendermind => Box::new(RenderMindEngineAdapter),
            };
            render_video(&Project::open(&project)?, engine.as_ref(), quality, display, &output)?;
        }
        Command::Schema => println!("{}", serde_json::to_string_pretty(&rmsf::json_schema())?),
        Command::Doctor => return doctor(),
    }
    Ok(())
}

fn render_video(project: &Project, engine: &dyn EngineAdapter, quality: QualityArg, display: DisplayArg, output: &Path) -> Result<(), Box<dyn Error>> {
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    ctrlc::set_handler(move || flag.store(true, Ordering::Relaxed))?;
    let request = Request {
        project,
        engine,
        quality: match quality {
            QualityArg::Draft => Quality::Draft,
            QualityArg::Standard => Quality::Standard,
            QualityArg::High => Quality::High,
            QualityArg::Cinematic => Quality::Cinematic,
            QualityArg::Photoreal => Quality::Photoreal,
        },
        output,
        display: match display {
            DisplayArg::Auto => Display::Auto,
            DisplayArg::Hidden => Display::Hidden,
            DisplayArg::Desktop => Display::Desktop,
        },
        cancel: &cancel,
    };
    let live = std::io::stderr().is_terminal();
    let result = render::render(&request, |p| match p {
        Progress::Starting { attempt: 1 } => eprintln!("Rendering \"{}\" at {} quality", project.scene.name, request.quality),
        Progress::Starting { attempt } => eprintln!("\nThe renderer stopped responding. Attempt {attempt}"),
        Progress::Frame { done, total } if live => {
            eprint!("\r{done}/{total} frames, {}%", done * 100 / total);
            let _ = std::io::stderr().flush();
        }
        Progress::Frame { .. } => {}
    });
    if live {
        eprintln!();
    }
    let r = result?;
    println!("{}: {} frames in {:.1} s ({}, {} MB video memory, {})", output.display(), r.frames, r.took.as_secs_f32(), r.gpu, r.video_memory >> 20, r.encoder);
    Ok(())
}

/// Beside this program, or in `dist` when it runs from the build folder.
fn find_player() -> Option<PathBuf> {
    let name = if cfg!(windows) { "rm-player.exe" } else { "rm-player" };
    let me = std::env::current_exe().ok()?.canonicalize().ok()?;
    me.ancestors().skip(1).take(4).flat_map(|d| [d.join("player").join(name), d.join("dist/rendermind/player").join(name)]).find(|p| p.is_file())
}

fn doctor() -> Result<(), Box<dyn Error>> {
    let mut missing = 0;
    let mut line = |ok: bool, name: &str, text: String| {
        println!("{} {name}: {text}", if ok { "ok     " } else { "MISSING" });
        missing += u32::from(!ok);
    };
    let player = find_player();
    line(player.is_some(), "player", player.map_or("not found; keep the \"player\" folder beside this program".into(), |p| p.display().to_string()));
    for (name, format) in [("MP4", Format::Mp4), ("WebM", Format::WebM)] {
        let codec = find_encoder(format);
        line(codec.is_ok(), name, codec.map_or_else(|e| e.to_string(), |c| c.name.to_owned()));
    }
    match find_program("gamescope") {
        Some(p) => println!("ok      hidden display: {}", p.display()),
        None => println!("note    hidden display: gamescope is not installed, so a tiny window will open while rendering"),
    }
    if missing > 0 { Err(format!("{missing} thing(s) missing").into()) } else { Ok(()) }
}
