//! Runs the tools the app carries: arguments as a list (never a shell), bounded
//! output, a time limit, and a way to stop. Raw output is not logged or shown.
use crate::{Failure, Job, Kind, Outcome, failure::classify};
use std::{
    ffi::OsStr,
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

/// A listing of every app on a phone is far below this.
const LIMIT: usize = 8 * 1024 * 1024;
/// The longest between two looks at the tool; the first ones are quicker.
const TICK: Duration = Duration::from_millis(100);

#[cfg(test)]
thread_local! {
    static TEST_TOOLS: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}
#[cfg(test)]
pub(crate) fn use_test_tools(dir: &std::path::Path) {
    TEST_TOOLS.with(|p| *p.borrow_mut() = Some(dir.to_owned()));
}
#[cfg(test)]
pub(crate) fn path(name: &str) -> Outcome<PathBuf> {
    let dir = TEST_TOOLS.with(|p| p.borrow().clone()).expect("tests never run the real tools");
    Ok(dir.join(name))
}

/// Only the copies inside the app are used: `IPA Desk.app/Contents/Helpers`,
/// or `vendor/bin` of the source tree in a debug build.
#[cfg(not(test))]
pub(crate) fn path(name: &str) -> Outcome<PathBuf> {
    // Lets a development run use stand-in tools; not in released builds.
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("IPA_DESK_TOOLS") {
        return Ok(PathBuf::from(dir).join(name));
    }
    if name == "curl" {
        return Ok("/usr/bin/curl".into());
    }
    let mut places = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let exe = exe.canonicalize().unwrap_or(exe);
        if let Some(contents) = exe.parent().and_then(|p| p.parent()) {
            places.push(contents.join("Helpers").join(name));
        }
    }
    #[cfg(debug_assertions)]
    places.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../vendor/bin")).join(name));
    places.into_iter().find(|p| p.is_file()).ok_or_else(|| Failure::new(Kind::ToolMissing, name))
}

type Buffer = Arc<Mutex<Vec<u8>>>;

fn drain(mut pipe: impl Read + Send + 'static, into: Buffer) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut chunk = [0; 8192];
        while let Ok(n) = pipe.read(&mut chunk) {
            if n == 0 {
                break;
            }
            let mut out = into.lock().unwrap_or_else(|e| e.into_inner());
            out.extend_from_slice(&chunk[..n]);
            if out.len() > LIMIT {
                let extra = out.len() - LIMIT;
                out.drain(..extra);
            }
        }
    })
}

pub(crate) struct Tool<'a> {
    pub name: &'a str,
    pub args: Vec<&'a OsStr>,
    /// `None`: never stopped, neither by time nor by the user.
    pub seconds: Option<u64>,
}

impl<'a> Tool<'a> {
    pub fn new(name: &'a str, args: &[&'a str], seconds: u64) -> Self {
        Self { name, args: args.iter().map(|a| OsStr::new(*a)).collect(), seconds: Some(seconds) }
    }

    pub fn run(&self, job: &Job) -> Outcome<Vec<u8>> {
        self.watch(job, |_| {})
    }

    /// Runs the tool, handing `tick` its standard output so far while it does.
    pub fn watch(&self, job: &Job, mut tick: impl FnMut(&[u8])) -> Outcome<Vec<u8>> {
        if self.seconds.is_some() {
            job.check()?;
        }
        let mut child = Command::new(path(self.name)?)
            .args(&self.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| Failure::new(Kind::ToolMissing, self.name))?;
        let (out, err) = (Buffer::default(), Buffer::default());
        let readers = [
            drain(child.stdout.take().expect("piped"), out.clone()),
            drain(child.stderr.take().expect("piped"), err.clone()),
        ];
        let until = self.seconds.map(|s| Instant::now() + Duration::from_secs(s));
        let stop = |mut child: std::process::Child, kind: Kind| {
            let _ = child.kill();
            let _ = child.wait();
            Err(Failure::new(kind, self.name))
        };
        let mut pause = Duration::from_millis(5);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(_) => return stop(child, Kind::Timeout),
            }
            if let Some(until) = until {
                if job.cancelled() {
                    return stop(child, Kind::Cancelled);
                }
                if Instant::now() >= until {
                    return stop(child, Kind::Timeout);
                }
            }
            tick(&out.lock().unwrap_or_else(|e| e.into_inner()));
            thread::sleep(pause);
            pause = (pause * 2).min(TICK);
        };
        for reader in readers {
            let _ = reader.join();
        }
        let output = std::mem::take(&mut *out.lock().unwrap_or_else(|e| e.into_inner()));
        if status.success() {
            return Ok(output);
        }
        let mut all = output;
        all.push(b'\n');
        all.extend_from_slice(&err.lock().unwrap_or_else(|e| e.into_inner()));
        Err(classify(self.name, &all))
    }
}
