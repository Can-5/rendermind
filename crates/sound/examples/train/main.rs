//! Trains the network on made-up sentences and writes `src/model.bin`.
//! Usage: cargo run --release -p sound --example train [steps]
//!        cargo run --release -p sound --example train eval <prompts.tsv>

mod sentences;

use std::error::Error;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Instant;

use rmsf::SoundKind;
use sentences::Dice;
use sound::net::{Net, PARAMETERS};

const BATCH: usize = 256;
const THREADS: usize = 8;

fn main() -> Result<(), Box<dyn Error>> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [mode, file] = args.as_slice()
        && mode == "eval"
    {
        let net = Net::from_bytes(&fs::read(here.join("src/model.bin"))?).ok_or("damaged model")?;
        return evaluate(&net, Path::new(file), true);
    }
    let steps: usize = args.first().map_or(Ok(3500), |s| s.parse())?;
    let mut dice = Dice::new(1);
    let mut net = Net::random(|| dice.unit());
    let (mut m, mut v) = (vec![0.0_f32; PARAMETERS], vec![0.0_f32; PARAMETERS]);
    let begun = Instant::now();
    let mut shown = 0.0;
    for step in 1..=steps {
        let parts: Vec<(Vec<f32>, f32)> = thread::scope(|s| {
            let run = |i: usize| {
                let net = &net;
                s.spawn(move || {
                    let mut dice = Dice::new((step * THREADS + i) as u64 + 1000);
                    let mut grad = vec![0.0; PARAMETERS];
                    let loss = (0..BATCH / THREADS).map(|_| net.learn(&sentences::example(&mut dice), &mut grad)).sum::<f32>();
                    (grad, loss)
                })
            };
            let all: Vec<_> = (0..THREADS).map(run).collect();
            all.into_iter().map(|t| t.join().expect("a training thread")).collect()
        });
        // Adam, with a warm start and a slow end.
        let t = step as f32 / steps as f32;
        let rate = 0.004 * (step as f32 / 100.0).min(1.0) * (0.5 + 0.5 * (t * std::f32::consts::PI).cos()).max(0.01);
        let (fix1, fix2) = (1.0 - 0.9_f32.powi(step as i32), 1.0 - 0.999_f32.powi(step as i32));
        for i in 0..PARAMETERS {
            let g = parts.iter().map(|p| p.0[i]).sum::<f32>() / BATCH as f32;
            m[i] += 0.1 * (g - m[i]);
            v[i] += 0.001 * (g * g - v[i]);
            net.p[i] -= rate * (m[i] / fix1 / ((v[i] / fix2).sqrt() + 1e-8) + 0.01 * net.p[i]);
        }
        shown += parts.iter().map(|p| p.1).sum::<f32>() / BATCH as f32;
        if step % 500 == 0 {
            println!("step {step}: error {:.4}, {:.0} s", shown / 500.0, begun.elapsed().as_secs_f32());
            shown = 0.0;
        }
    }
    let bytes = net.to_bytes();
    fs::write(here.join("src/model.bin"), &bytes)?;
    println!("{PARAMETERS} parameters, {} KB", bytes.len() / 1024);
    let net = Net::from_bytes(&bytes).ok_or("damaged model")?;
    evaluate(&net, &here.join("tests/prompts-dev.tsv"), true)
}

/// Lines are: text, tab, wanted sounds, tab, sounds that are fine either way.
/// A sound may carry checks such as `rain:level>0.6:distance<0.4`.
fn evaluate(net: &Net, file: &Path, show: bool) -> Result<(), Box<dyn Error>> {
    let (mut right, mut lines, mut found, mut missed, mut extra, mut checks, mut held) = (0, 0, 0, 0, 0, 0, 0);
    for line in fs::read_to_string(file)?.lines().filter(|l| !l.trim().is_empty()) {
        let mut cells = line.split('\t');
        let (text, wanted, fine) = (cells.next().unwrap_or(""), cells.next().unwrap_or(""), cells.next().unwrap_or(""));
        let got = sound::layers(net, text);
        let mut problems = Vec::new();
        let mut names = Vec::new();
        for w in wanted.split_whitespace() {
            let mut p = w.split(':');
            let name = p.next().unwrap_or("");
            if !SoundKind::ALL.iter().any(|k| k.name() == name) {
                return Err(format!("unknown sound {name}").into());
            }
            names.push(name);
            let Some(l) = got.iter().find(|l| l.kind.name() == name) else {
                missed += 1;
                problems.push(format!("no {name}"));
                continue;
            };
            found += 1;
            for c in p {
                let at = c.find(['<', '>']).ok_or("a check needs < or >")?;
                let value = match &c[..at] {
                    "level" => l.level,
                    "pace" => l.pace,
                    "distance" => l.distance,
                    other => return Err(format!("unknown check {other}").into()),
                };
                let limit: f32 = c[at + 1..].parse()?;
                checks += 1;
                if (c.as_bytes()[at] == b'<') == (value < limit) {
                    held += 1;
                } else {
                    problems.push(format!("{name} {c} is {value:.2}"));
                }
            }
        }
        for l in &got {
            let name = l.kind.name();
            if !names.contains(&name.as_str()) && !fine.split_whitespace().any(|f| f == name) {
                extra += 1;
                problems.push(format!("extra {name}"));
            }
        }
        lines += 1;
        right += usize::from(problems.is_empty());
        if show && !problems.is_empty() {
            println!("  {text}: {}", problems.join(", "));
        }
    }
    println!("{}: {right}/{lines} texts fully right. Sounds found {found}/{}, extra {extra}. Strength, pace and distance {held}/{checks}", file.display(), found + missed);
    Ok(())
}
