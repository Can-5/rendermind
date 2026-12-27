use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use engine::Compiled;

use crate::temp::random_hex;
use crate::{RenderError, tail};

/// Where the renderer opens its window. It needs one, even though nobody looks at it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Display {
    /// An invisible one if Gamescope is installed, otherwise the desktop.
    #[default]
    Auto,
    Hidden,
    Desktop,
}

/// Looks for a program the way a shell does.
pub fn find_program(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|p| p.join(name)).find(|p| p.is_file())
}

/// Time to start and load the scene.
const CONNECT: Duration = Duration::from_secs(60);
/// Longest time without any data. The first image comes after the warm-up, so it cannot be short.
const SILENCE: Duration = Duration::from_secs(45);
const POLL: Duration = Duration::from_millis(100);

/// The render process. Dropping it ends the process and everything it started.
pub(crate) struct Worker {
    child: Child,
    listener: TcpListener,
    token: String,
    log: PathBuf,
    stream: Option<BufReader<TcpStream>>,
}

impl Worker {
    pub fn start(player: Command, display: Display, temp: &Path) -> Result<Self, RenderError> {
        let hidden = match display {
            Display::Desktop => None,
            Display::Hidden => Some(find_program("gamescope").ok_or_else(|| RenderError::Worker("gamescope is not installed".into()))?),
            Display::Auto => find_program("gamescope"),
        };
        let mut c = match hidden {
            None => player,
            Some(gamescope) => {
                let mut c = Command::new(gamescope);
                c.args(["--backend", "headless", "-W", "640", "-H", "360", "--"]).arg(player.get_program()).args(player.get_args());
                c
            }
        };
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let token = random_hex()?;
        let log = temp.join("player.log");
        let out = File::create(&log)?;
        // The environment, unlike the arguments, cannot be read by other users.
        c.env("RM_PORT", listener.local_addr()?.port().to_string()).env("RM_TOKEN", &token);
        c.stdin(Stdio::null()).stdout(out.try_clone()?).stderr(out);
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        Ok(Self { child: c.spawn()?, listener, token, log, stream: None })
    }

    fn failed(&self, what: &str) -> RenderError {
        RenderError::Worker(format!("{what}\n  {}", tail(&self.log)))
    }

    pub fn connect(&mut self, compiled: &Compiled, cancel: &AtomicBool) -> Result<(), RenderError> {
        let hello = format!("RM1 {} {} {}\n", self.token, compiled.width, compiled.height);
        let end = Instant::now() + CONNECT;
        while Instant::now() < end {
            if cancel.load(Ordering::Relaxed) {
                return Err(RenderError::Cancelled);
            }
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false)?;
                    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                    let mut got = vec![0; hello.len()];
                    let mut reader = BufReader::with_capacity(1 << 20, stream);
                    // Anyone on this machine can connect, so whoever does not know the token is ignored.
                    if reader.read_exact(&mut got).is_ok() && got == hello.as_bytes() {
                        reader.get_ref().set_read_timeout(Some(POLL))?;
                        self.stream = Some(reader);
                        return Ok(());
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if self.child.try_wait()?.is_some() {
                        return Err(self.failed("it stopped before it was ready"));
                    }
                    sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(self.failed("it did not start in time"))
    }

    /// Fills `buffer` with the next image.
    pub fn image(&mut self, buffer: &mut [u8], cancel: &AtomicBool) -> Result<(), RenderError> {
        let mut at = 0;
        let mut heard = Instant::now();
        while at < buffer.len() {
            if cancel.load(Ordering::Relaxed) {
                return Err(RenderError::Cancelled);
            }
            let Some(stream) = self.stream.as_mut() else { return Err(self.failed("it is not connected")) };
            match stream.read(&mut buffer[at..]) {
                Ok(0) => return Err(self.failed("it stopped early")),
                Ok(n) => {
                    at += n;
                    heard = Instant::now();
                }
                Err(e) if waiting(&e) => {
                    if heard.elapsed() > SILENCE {
                        return Err(self.failed("it hangs"));
                    }
                }
                Err(e) => return Err(self.failed(&e.to_string())),
            }
        }
        Ok(())
    }

    /// Reads the closing statistics.
    pub fn finish(mut self) -> Result<serde_json::Value, RenderError> {
        let mut line = String::new();
        if let Some(stream) = self.stream.as_mut() {
            stream.get_ref().set_read_timeout(Some(Duration::from_secs(5)))?;
            // All images have arrived, so a missing last line is no reason to fail.
            let _ = stream.take(4096).read_line(&mut line);
        }
        Ok(serde_json::from_str(&line).unwrap_or_default())
    }
}

fn waiting(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted)
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Gives it a moment to close by itself, then ends the whole group, because Gamescope starts more processes.
        self.stream = None;
        #[cfg(unix)]
        {
            use rustix::process::{Pid, Signal, kill_process_group};
            let group = Pid::from_child(&self.child);
            let _ = kill_process_group(group, Signal::TERM);
            for _ in 0..100 {
                if matches!(self.child.try_wait(), Ok(Some(_))) {
                    break;
                }
                sleep(Duration::from_millis(10));
            }
            let _ = kill_process_group(group, Signal::KILL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
