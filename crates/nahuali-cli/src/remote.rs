//! The way to the keeper: the one process that has the database open.
//!
//! A database on disk is opened by one process at a time, and a memory is
//! used by several at once: the board stays open while agents write. So the
//! first command that needs the memory starts a keeper (`nahuali serve`),
//! every command talks to it over a socket only this user can reach, and
//! the keeper leaves when nobody has spoken to it for a while. Nothing is
//! installed and nothing asks for a password.

use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use nahuali_core::Journal;
use serde_json::{Value, json};

/// How long a command waits for a keeper to answer before giving up.
const PATIENCE: Duration = Duration::from_secs(20);
const STEP: Duration = Duration::from_millis(50);
/// Steps between two starts of a keeper by one command.
const RESTART: u32 = 10;

/// The longest path a socket can have everywhere, with room for its end.
const LONGEST: usize = 100;

/// Where the keeper of a memory listens: beside the memory, so that every
/// command that finds one finds the other. Socket paths are short by law: a
/// memory whose own path is long has it in a directory of this user in
/// `/tmp`. Never in `TMPDIR`: two commands with a different one would not
/// meet, and the second could not open the database either.
pub fn socket(home: &Path) -> PathBuf {
    let full = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let beside = full.join("local").join("keeper.sock");
    if beside.as_os_str().len() <= LONGEST {
        return beside;
    }
    apart(&full).join(format!("{}.sock", named_after(&full)))
}

/// The directory in `/tmp` for the sockets of whoever owns this memory.
fn apart(home: &Path) -> PathBuf {
    let owner = std::fs::metadata(home).map(|m| m.uid()).unwrap_or(0);
    PathBuf::from(format!("/tmp/nahuali-{owner}"))
}

/// Make the place of a socket ready, for its keeper. A directory in `/tmp`
/// can be anyone's: one that is not this user's alone is refused.
pub fn ready_socket(home: &Path) -> io::Result<PathBuf> {
    let socket = socket(home);
    let dir = socket.parent().expect("a socket is in a directory");
    if dir.starts_with("/tmp") && !dir.starts_with(home) {
        let _ = std::fs::DirBuilder::new().mode(0o700).create(dir);
        let made = std::fs::symlink_metadata(dir)?;
        if !made.is_dir() || made.uid() != std::fs::metadata(home)?.uid() || made.mode() & 0o077 != 0 {
            return Err(io::Error::other(format!("{} is not only this user's", dir.display())));
        }
    }
    let _ = std::fs::remove_file(&socket);
    Ok(socket)
}

/// Where a keeper from before 0.3.0 listens.
fn old_socket(home: &Path) -> PathBuf {
    let full = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    std::env::temp_dir().join(format!("nahuali-{}.sock", named_after(&full)))
}

fn named_after(full: &Path) -> String {
    // FNV-1a: the same in every build, which a keeper and a newer command need.
    let hash = full
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// Whether this process had to start a keeper: the first command after a
/// quiet while pays for opening the database, and its use says so.
pub static STARTED: AtomicBool = AtomicBool::new(false);

/// Which build this is: a keeper started by an older build steps aside.
pub fn stamp() -> u64 {
    std::env::current_exe()
        .and_then(std::fs::metadata)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

#[derive(Clone, Debug)]
pub struct Remote {
    home: PathBuf,
    patience: Duration,
    hasty: bool,
    /// Read only the showings of this session: `Some("")` is none of them.
    shown_in: Option<String>,
}

impl Remote {
    pub fn at(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into(), patience: PATIENCE, hasty: false, shown_in: None }
    }

    /// Never wait for a keeper to start: when none answers, start one and
    /// give up at once, so that the next call finds it. For a hook, which
    /// runs before what an agent does and must not hold it up.
    pub fn hasty(mut self) -> Self {
        self.hasty = true;
        self
    }

    /// Leave out the lessons shown in any other session than this one.
    pub fn shown_in(mut self, session: Option<&str>) -> Self {
        self.shown_in = Some(session.unwrap_or_default().to_string());
        self
    }

    /// Every showing again, of any session.
    pub fn shown_anywhere(mut self) -> Self {
        self.shown_in = None;
        self
    }

    /// Wait at most this long for a keeper: for callers that must not hold
    /// anyone up.
    pub fn patient(mut self, patience: Duration) -> Self {
        self.patience = patience;
        self
    }

    /// What is closest in meaning to `asked`, each with how alike it is,
    /// and whether this memory has a model to tell at all.
    pub fn near(
        &self,
        asked: &str,
        scope: &str,
        project: &str,
        kind: Option<&str>,
        limit: u64,
        line: Option<f64>,
    ) -> io::Result<(Vec<(String, f64)>, bool)> {
        if !self.exists() {
            return Ok((Vec::new(), false));
        }
        let mut request = json!({ "q": asked, "scope": scope, "project": project, "limit": limit });
        if let Some(kind) = kind {
            request["kind"] = json!(kind);
        }
        if let Some(line) = line {
            request["line"] = json!(line);
        }
        let answer = self.call("near", request)?;
        let near = answer["near"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|pair| Some((pair[0].as_str()?.to_string(), pair[1].as_f64()?)))
            .collect();
        Ok((near, answer["meaning"] == true))
    }

    /// The lessons alike to each other, two by two; None without a model.
    pub fn alike(
        &self,
        scope: &str,
        project: &str,
        line: f64,
    ) -> io::Result<Option<Vec<(String, String, f64)>>> {
        let answer = self.call("alike", json!({ "scope": scope, "project": project, "line": line }))?;
        let pair = |p: &Value| Some((p[0].as_str()?.to_string(), p[1].as_str()?.to_string(), p[2].as_f64()?));
        let pairs = answer["alike"].as_array().into_iter().flatten().filter_map(pair).collect();
        Ok((answer["meaning"] == true).then_some(pairs))
    }

    /// A memory nobody has written to has no database and needs no keeper.
    pub fn exists(&self) -> bool {
        // A memory kept on a team's server exists even before this machine wrote to it.
        self.home.join("db").exists()
            || self.home.join(crate::keeper::BEFORE).exists()
            || self.home.join("log").exists()
            || self.home.join("local").join("server.json").exists()
    }

    /// The file whose lock a keeper started by a command has while it lives.
    fn turn(&self) -> std::path::PathBuf {
        self.home.join("local").join("keeper.lock")
    }

    /// Whether a keeper that a command started is alive: starting, answering
    /// or leaving.
    fn alive(&self) -> bool {
        std::fs::File::open(self.turn()).is_ok_and(|turn| turn.try_lock_shared().is_err())
    }

    /// Start a keeper, or nothing when there is one alive: it will answer, or
    /// it is leaving and the next try starts another. Of several commands that
    /// find the memory asleep, one starts it. A second keeper would wait for
    /// the database, and take it when the first was told to leave.
    fn start(&self) -> io::Result<Option<Child>> {
        std::fs::create_dir_all(self.home.join("local"))?;
        let turn = std::fs::OpenOptions::new().create(true).append(true).open(self.turn())?;
        if turn.try_lock().is_err() {
            return Ok(None);
        }
        STARTED.store(true, Ordering::Relaxed);
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.home.join("local").join("keeper.log"))?;
        // Whatever else is open here is of whoever ran this command: a pipe
        // that the keeper held would not end until the keeper left, minutes
        // later, and somebody may be reading it.
        close_fds::set_fds_cloexec_threadsafe(3, &[]);
        Command::new(std::env::current_exe()?)
            .arg("serve")
            .arg("--home")
            .arg(&self.home)
            // The lock goes with the open file, and the keeper has it open
            // until its process ends, however it ends.
            .stdin(turn)
            .stdout(Stdio::null())
            .stderr(log)
            // Its own group: closing the command that started it does not stop it.
            .process_group(0)
            .spawn()
            .map(Some)
    }

    fn once(&self, request: &Value) -> io::Result<Value> {
        // A keeper from before 0.3.0 listens elsewhere. Spoken to, it sees a
        // newer build and steps aside, as any older keeper does.
        let mut stream = UnixStream::connect(socket(&self.home))
            .or_else(|e| UnixStream::connect(old_socket(&self.home)).map_err(|_| e))?;
        stream.set_read_timeout(Some(self.patience))?;
        stream.write_all(format!("{request}\n").as_bytes())?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line)?;
        serde_json::from_str(&line)
            .map_err(|e| io::Error::other(format!("the keeper answered something else: {e}")))
    }

    /// Ask the keeper, starting one if none answers.
    pub fn call(&self, op: &str, mut request: Value) -> io::Result<Value> {
        request["op"] = json!(op);
        request["stamp"] = json!(stamp());
        let tries = (self.patience.as_millis() / STEP.as_millis()).max(1) as u32;
        let mut started: Option<(Child, u32)> = None;
        for attempt in 0..tries {
            match self.once(&request) {
                // An older keeper is leaving; a hook does not wait for it.
                Ok(answer) if answer["stale"] == true && self.hasty => return Err(waking()),
                Ok(answer) if answer["stale"] == true => {}
                Ok(answer) if answer["ok"] == true => return Ok(answer),
                Ok(answer) => {
                    return Err(io::Error::other(
                        answer["error"].as_str().unwrap_or("the keeper refused").to_string(),
                    ));
                }
                // Nobody there, or it is still opening the database. The
                // keeper started here is started again once it has left,
                // as it does when the database is still held by one that is
                // leaving, and at most every half second.
                Err(_) => {
                    let again = started.as_mut().is_none_or(|(child, at)| {
                        attempt - *at >= RESTART && child.try_wait().ok().flatten().is_some()
                    });
                    if again {
                        started = self.start()?.map(|child| (child, attempt));
                    }
                    if self.hasty {
                        return Err(waking());
                    }
                }
            }
            std::thread::sleep(STEP);
        }
        let log = self.home.join("local").join("keeper.log");
        // A keeper from before 0.3.0 started with another TMPDIR has the
        // memory and cannot be spoken to.
        Err(io::Error::other(match self.holder() {
            Some(pid) if !pid.is_empty() => format!(
                "process {pid} has this memory open and does not answer here. If it is a nahuali from before \
                 an upgrade, `kill {pid}` ends it, and it would leave by itself after ten quiet minutes; what \
                 was said is in {}",
                log.display()
            ),
            _ => format!("no keeper answered for this memory; what it said is in {}", log.display()),
        }))
    }

    /// The process that has the database open, as the database says it: its
    /// number, or nothing when it does not say. None when nobody has it.
    pub fn holder(&self) -> Option<String> {
        let path = self.home.join("db").join("LOCK");
        std::fs::File::open(&path).ok()?.try_lock().err()?;
        let pid = std::fs::read_to_string(&path).unwrap_or_default().trim().to_string();
        Some(if pid.bytes().all(|b| b.is_ascii_digit()) { pid } else { String::new() })
    }

    /// Whether a keeper answers for this memory now.
    pub fn answers(&self) -> bool {
        UnixStream::connect(socket(&self.home)).is_ok()
    }

    /// Tell the keeper to leave, if there is one, and wait until it has.
    /// It answers before it goes: without the wait, what is asked next can
    /// reach the keeper that is leaving, which still reads the memory as it
    /// was set up before, instead of a new one.
    pub fn stop(&self) -> bool {
        let deadline = Instant::now() + self.patience;
        // One that is still starting is told as soon as it can hear.
        while self.once(&json!({ "op": "stop", "stamp": stamp() })).is_err() {
            if !self.alive() || Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(STEP);
        }
        // It has left when the database is closed, not when it stops
        // answering: whoever copies or moves the memory next needs it whole.
        while (self.answers() || self.holder().is_some() || self.alive()) && Instant::now() < deadline {
            std::thread::sleep(STEP);
        }
        true
    }
}

/// What a hasty call says when it started a keeper instead of waiting.
fn waking() -> io::Error {
    io::Error::new(io::ErrorKind::WouldBlock, "the keeper is starting")
}

impl Journal for Remote {
    fn read(&self) -> io::Result<Vec<String>> {
        if !self.exists() {
            return Ok(Vec::new());
        }
        // What was shown to other sessions is most of a memory, and nothing
        // to a hook.
        let answer = self.call("read", json!({ "shown_in": self.shown_in }))?;
        let lines = answer["lines"].as_array().ok_or_else(|| io::Error::other("the keeper sent no lines"))?;
        Ok(lines.iter().filter_map(|l| l.as_str().map(str::to_string)).collect())
    }

    fn append(&mut self, line: &str) -> io::Result<()> {
        self.call("append", json!({ "line": line })).map(|_| ())
    }
}
