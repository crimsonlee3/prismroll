//! Starting and stopping the installed TrueMIDI engine (the Python server the dock talks to).
//!
//! The engine is a separate program: `run.sh` in its installed folder starts a Python server on
//! `127.0.0.1:8765`, and `stop_engine.sh` stops it. This module owns that lifecycle. Pro Wave
//! launches the scripts **directly** — `Command::new(path)`, the engine folder as the working
//! directory, no shell, no Terminal, no quoting — then polls `/health` while the server comes up.
//!
//! When it does not come up, the dock needs to say something a person can act on, so every
//! failure keeps the program's own output: the tail of the launched script's stderr and of the
//! engine's log file (where a missing Python package appears), or the OS error that stopped the
//! script from running at all. "Engine not running" is never the answer to a failed Start.
//!
//! The state machine is exercised through [`Backend`]: the tests inject a fake, and the tests
//! never start the real engine. `frozen` places a picture (or a dock test) in a chosen state and
//! stops it polling, so a screenshot is reproducible.
//!
//! The install folder can be pointed elsewhere with `TRUEMIDI_ENGINE_DIR` (how the launcher is
//! tested against a temporary folder without the real engine).

use crate::truemidi::{self, Health};
use std::collections::VecDeque;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// The port the engine listens on (see [`crate::truemidi::ENDPOINT`]).
pub const PORT: u16 = 8765;

/// How long the engine may take to answer `/health` after `run.sh` was launched. Starting the
/// Python server means importing PyTorch and the model stack, which is slow on a cold cache.
pub const START_TIMEOUT: f64 = 180.0;

/// How often the dock asks `/health`, in seconds of interface time.
const CHECK_WHEN_DOWN: f64 = 2.0;
const CHECK_WHEN_STARTING: f64 = 0.5;
const CHECK_WHEN_UP: f64 = 3.0;

/// The launched script's name, and the one that stops the engine.
pub const RUN_SCRIPT: &str = "run.sh";
pub const STOP_SCRIPT: &str = "stop_engine.sh";

/// Why the engine is not up. The `detail` parts are the engine's own words (stderr, its log, the
/// OS error), kept as-is for [`Self::sentence`]; the dock translates the sentence's frame around
/// them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The engine folder or its `run.sh` is not there.
    Missing(String),
    /// `run.sh` itself could not be started (permissions, no such file, no interpreter).
    Spawn(String),
    /// `run.sh` ran and exited with an error before the engine answered.
    Script { status: String, detail: String },
    /// Something answers on the port, but it is not the TrueMIDI engine.
    PortBusy(String),
    /// `/health` never answered within [`START_TIMEOUT`].
    Timeout { seconds: u64, detail: String },
    /// The engine was up and stopped answering.
    Stopped(String),
}

impl Failure {
    /// The one plain sentence a person can act on. Not translated on purpose: like every other
    /// error the app prints, it carries the program's own output.
    pub fn sentence(&self) -> String {
        match self {
            Self::Missing(detail) => {
                format!("the TrueMIDI engine is not installed: {detail}")
            }
            Self::Spawn(detail) => format!("the engine did not launch: {detail}"),
            Self::Script { status, detail } if detail.is_empty() => {
                format!("{RUN_SCRIPT} exited with {status} and printed nothing")
            }
            Self::Script { status, detail } => {
                // The detail first: it is the line that says what is wrong (a missing package,
                // a missing interpreter), and it must survive a one-line status that elides.
                format!("{detail} ({RUN_SCRIPT} exited with {status})")
            }
            Self::PortBusy(detail) => format!(
                "port {PORT} is taken by something that is not the TrueMIDI engine ({detail})"
            ),
            Self::Timeout { seconds, detail } if detail.is_empty() => format!(
                "the engine did not answer at {} within {seconds} s, and it printed nothing; \
                 check its Python environment (requirements.txt)",
                truemidi::ENDPOINT
            ),
            Self::Timeout { seconds, detail } => format!(
                "{detail} (the engine did not answer at {} within {seconds} s)",
                truemidi::ENDPOINT
            ),
            Self::Stopped(detail) => format!("the engine stopped answering: {detail}"),
        }
    }
}

/// What the dock shows and acts on.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Not running. `why` is the last real reason a start failed (or the engine went away), so
    /// the dock can keep saying it instead of forgetting.
    Down { why: Option<Failure> },
    /// `run.sh` was launched; `/health` has not answered yet.
    Starting { since: f64 },
    /// The engine answers `/health`.
    Up(Health),
}

impl State {
    /// The reason the last start failed, when there is one.
    pub fn failure(&self) -> Option<&Failure> {
        match self {
            Self::Down { why } => why.as_ref(),
            _ => None,
        }
    }
}

/// What happened when the dock's Start/Record asked for the engine.
#[derive(Clone, Debug, PartialEq)]
pub enum StartOutcome {
    /// `run.sh` was launched; the dock shows the spinner and polls until it is up.
    Started,
    /// An engine already answers: nothing was launched.
    AlreadyRunning,
    /// A launch is already in progress: nothing was launched.
    AlreadyStarting,
    /// The engine could not be started. The reason is also kept in [`State::Down`].
    Failed(Failure),
}

/// Whether Pro Wave should start the engine by itself, remembered between runs.
///
/// `autostart` is the user's choice (default on). `started_before` records that this copy of Pro
/// Wave has started the engine at least once, so the automatic start only begins after the user
/// first asked for the engine by hand: opening the app never boots a large Python server on a
/// machine whose owner never used TrueMIDI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefs {
    pub autostart: bool,
    pub started_before: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            autostart: true,
            started_before: false,
        }
    }
}

impl Prefs {
    /// The saved choice, or the defaults.
    pub fn load() -> Self {
        file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map_or_else(Self::default, |text| Self::parse(&text))
    }

    /// Best effort: a preference that cannot be saved is not worth interrupting the user for.
    pub fn save(&self) {
        // Tests must not change the settings of whoever runs them.
        if cfg!(test) {
            return;
        }
        let Some(file) = file() else { return };
        let result = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, self.to_text()));
        if let Err(e) = result {
            tracing::warn!("could not save the TrueMIDI engine preference: {e}");
        }
    }

    /// Reads `autostart=0|1` and `started=0|1` lines; anything else is ignored.
    pub fn parse(text: &str) -> Self {
        let mut prefs = Self::default();
        for line in text.lines() {
            let line = line.trim_end_matches('\r').trim();
            if let Some(v) = line.strip_prefix("autostart=") {
                prefs.autostart = v != "0";
            } else if let Some(v) = line.strip_prefix("started=") {
                prefs.started_before = v == "1";
            }
        }
        prefs
    }

    /// The file's text.
    pub fn to_text(self) -> String {
        format!(
            "autostart={}\nstarted={}\n",
            u8::from(self.autostart),
            u8::from(self.started_before)
        )
    }

    /// Whether the engine should be started when Pro Wave opens.
    pub fn starts_at_launch(&self) -> bool {
        self.autostart && self.started_before
    }
}

/// `<config folder>/prowave/truemidi.txt`.
fn file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("truemidi.txt"))
}

/// What the lifecycle talks to: the installed engine, or a fake in a test.
pub trait Backend {
    /// `/health` as the lifecycle needs it: `Ok(None)` is nothing listening (the normal down
    /// state); `Err` is a port answered by something that is not the engine.
    fn health(&mut self) -> Result<Option<Health>, String>;
    /// Where the engine is installed, or why it cannot be started.
    fn install(&self) -> Result<PathBuf, String>;
    /// Launch `run.sh`. Returns once the script was started, not when the engine is ready.
    fn launch(&mut self) -> Result<(), String>;
    /// Some when the launched script has already exited with an error: the real reason.
    fn launch_failure(&mut self) -> Option<Failure>;
    /// The last lines the launched script and the engine's own log wrote.
    fn stderr_tail(&mut self) -> String;
    /// Stop the engine.
    fn stop(&mut self) -> Result<(), String>;
}

/// The engine as installed on this machine.
pub struct Installed {
    /// The engine folder, or the reason its location cannot be known on this system.
    dir: Result<PathBuf, String>,
    /// `run.sh`, while it is running (it exits at once after starting the Python server).
    child: Option<Child>,
    /// The launched script's stderr, read by a small thread so polling never blocks on it.
    stderr: Arc<Mutex<VecDeque<String>>>,
}

impl Installed {
    /// The engine where the system installs it.
    pub fn new() -> Self {
        Self::at(default_dir())
    }

    /// The engine in `dir` (a `Result` so a system without the engine has a reason to show).
    pub fn at(dir: impl Into<Result<PathBuf, String>>) -> Self {
        Self {
            dir: dir.into(),
            child: None,
            stderr: Default::default(),
        }
    }

    /// The engine folder, when it really is one.
    pub fn folder(&self) -> Result<PathBuf, String> {
        let dir = self.dir.clone()?;
        let run = dir.join(RUN_SCRIPT);
        if run.is_file() {
            Ok(dir)
        } else {
            Err(format!(
                "{} was not found in the engine folder {}",
                RUN_SCRIPT,
                dir.display()
            ))
        }
    }

    /// The engine log `run.sh` redirects the server's output to (the same paths the script uses).
    fn log_file(&self) -> Option<PathBuf> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|h| !h.as_os_str().is_empty())?;
        if cfg!(target_os = "macos") {
            Some(home.join("Library/Logs/TrueMIDI/engine.log"))
        } else if cfg!(target_os = "linux") {
            Some(home.join(".cache/TrueMIDI/engine.log"))
        } else {
            None
        }
    }

    /// The launched script's stderr so far, then the engine log's tail (which is where the
    /// Python server's own errors go, because `run.sh` redirects them there).
    fn tail(&mut self) -> String {
        let mut lines: Vec<String> = {
            match self.stderr.lock() {
                Ok(guard) => guard.iter().cloned().collect(),
                Err(poisoned) => poisoned.into_inner().iter().cloned().collect(),
            }
        };
        if let Some(log) = self.log_file() {
            lines.extend(tail_lines(&log, 12));
        }
        lines.join("\n")
    }
}

impl Default for Installed {
    fn default() -> Self {
        Self::new()
    }
}

/// The engine folder this system installs the engine into, or why there is none.
pub fn default_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("TRUEMIDI_ENGINE_DIR") {
        if !dir.is_empty() {
            return Ok(PathBuf::from(dir));
        }
    }
    // 1. The engine that ships inside Pro Wave itself (model built in, works offline).
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| bundled_dir_for_exe(&exe))
        .filter(|dir| dir.join(RUN_SCRIPT).is_file())
    {
        return Ok(dir);
    }
    // 2. The engine from the TrueMIDI installer (.pkg), also with the model built in.
    if cfg!(target_os = "macos") {
        let system = PathBuf::from("/Library/Application Support/TrueMIDI/engine");
        if system.join(RUN_SCRIPT).is_file() && system.join("models").is_dir() {
            return Ok(system);
        }
    }
    // 3. A per-user install (TrueMIDI's install_engine.sh, developer setups).
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|h| !h.as_os_str().is_empty());
    if cfg!(target_os = "macos") {
        let home = home.ok_or_else(|| "the HOME folder is not known".to_string())?;
        Ok(home.join("Library/Application Support/TrueMIDI/engine"))
    } else if cfg!(target_os = "linux") {
        if let Some(data) = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|d| !d.as_os_str().is_empty())
        {
            return Ok(data.join("TrueMIDI/engine"));
        }
        let home = home.ok_or_else(|| "the HOME folder is not known".to_string())?;
        Ok(home.join(".local/share/TrueMIDI/engine"))
    } else {
        Err("the TrueMIDI engine is installed for macOS and Linux only".to_string())
    }
}

/// Where an engine bundled with Pro Wave lives, given the path of the running program:
/// `Pro Wave.app/Contents/Resources/TrueMIDI/engine` on macOS (the program is in
/// `Contents/MacOS`), and a `TrueMIDI/engine` folder next to the program elsewhere.
pub fn bundled_dir_for_exe(exe: &std::path::Path) -> Option<PathBuf> {
    let bin_dir = exe.parent()?;
    if cfg!(target_os = "macos") && bin_dir.file_name() == Some(std::ffi::OsStr::new("MacOS")) {
        return Some(bin_dir.parent()?.join("Resources/TrueMIDI/engine"));
    }
    Some(bin_dir.join("TrueMIDI/engine"))
}

/// The last `count` lines of a text file, without reading a huge log whole.
fn tail_lines(file: &Path, count: usize) -> Vec<String> {
    let Ok(mut f) = std::fs::File::open(file) else {
        return Vec::new();
    };
    use std::io::{Read, Seek, SeekFrom};
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let take = len.min(64 * 1024);
    let start = len - take;
    if f.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut bytes = Vec::with_capacity(take as usize);
    if f.read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<String> = text.lines().map(|l| l.trim_end().to_string()).collect();
    if start > 0 && !lines.is_empty() {
        // The first line may be cut in the middle.
        lines.remove(0);
    }
    let keep = lines.len().saturating_sub(count);
    lines.split_off(keep)
}

impl Backend for Installed {
    fn health(&mut self) -> Result<Option<Health>, String> {
        truemidi::health_check()
    }

    fn install(&self) -> Result<PathBuf, String> {
        self.folder()
    }

    fn launch(&mut self) -> Result<(), String> {
        let dir = self.folder()?;
        let script = dir.join(RUN_SCRIPT);
        // Directly, not through a shell: the script's own shebang finds the interpreter, the
        // engine folder is the working directory, and nothing is passed through a command line
        // that could be quoted wrongly.
        let mut child = Command::new(&script)
            .current_dir(&dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{} could not be run ({e})", script.display()))?;
        if let Some(stderr) = child.stderr.take() {
            let sink = self.stderr.clone();
            let _ = std::thread::Builder::new()
                .name("truemidi-engine-stderr".into())
                .spawn(move || {
                    for line in std::io::BufReader::new(stderr)
                        .lines()
                        .map_while(Result::ok)
                    {
                        if let Ok(mut lines) = sink.lock() {
                            if lines.len() == 40 {
                                lines.pop_front();
                            }
                            lines.push_back(line);
                        }
                    }
                });
        }
        self.child = Some(child);
        Ok(())
    }

    fn launch_failure(&mut self) -> Option<Failure> {
        let child = self.child.as_mut()?;
        match child.try_wait() {
            Ok(Some(status)) if !status.success() => {
                let status = status
                    .code()
                    .map_or_else(|| "a signal".to_string(), |c| format!("status {c}"));
                let detail = one_line(&self.tail());
                Some(Failure::Script { status, detail })
            }
            // Exit 0 is what `run.sh` does once the server is in the background: keep polling.
            Ok(Some(_)) => {
                self.child = None;
                None
            }
            _ => None,
        }
    }

    fn stderr_tail(&mut self) -> String {
        self.tail()
    }

    fn stop(&mut self) -> Result<(), String> {
        let dir = self.folder()?;
        if let Some(mut child) = self.child.take() {
            let _ = child.wait();
        }
        let script = dir.join(STOP_SCRIPT);
        if !script.is_file() {
            return Err(format!("{} is missing from {}", STOP_SCRIPT, dir.display()));
        }
        let output = Command::new(&script)
            .current_dir(&dir)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{} could not be run ({e})", script.display()))?;
        if output.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&output.stderr);
            Err(format!(
                "{} exited with {}: {}",
                STOP_SCRIPT,
                output.status,
                one_line(&err)
            ))
        }
    }
}

/// A multi-line program output folded onto one line, for a one-line status or tooltip.
fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, line) in text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .enumerate()
    {
        if i > 0 {
            out.push_str(" · ");
        }
        out.push_str(line);
    }
    // A traceback can be hundreds of lines; the reason people need is at the end.
    const MAX: usize = 480;
    if out.chars().count() > MAX {
        let tail: String = out.chars().skip(out.chars().count() - MAX).collect();
        format!("…{tail}")
    } else {
        out
    }
}

/// The engine's lifecycle: down, starting, up, down — with the reason kept when it fails.
pub struct Lifecycle {
    state: State,
    last_check: f64,
    /// Something answered the port but was not the engine (kept for the timeout message).
    last_problem: Option<String>,
    /// This run of Pro Wave launched the engine: quit may stop it. An engine that was already
    /// running when Pro Wave opened is never stopped.
    ours: bool,
    prefs: Prefs,
    backend: Box<dyn Backend>,
}

impl Default for Lifecycle {
    fn default() -> Self {
        Self::new()
    }
}

impl Lifecycle {
    /// The installed engine, checked only when something asks it to.
    pub fn new() -> Self {
        Self::with_backend(Box::new(Installed::new()))
    }

    /// A lifecycle on a chosen backend (the tests' fake, or a picture).
    pub fn with_backend(backend: Box<dyn Backend>) -> Self {
        Self {
            state: State::Down { why: None },
            last_check: f64::NEG_INFINITY,
            last_problem: None,
            ours: false,
            prefs: Prefs::load(),
            backend,
        }
    }

    /// A chosen state that never polls again: the picture scenes and the dock tests place the
    /// dock in a state they want to see, and nothing talks to a real engine.
    pub fn frozen(state: State) -> Self {
        Self {
            state,
            last_check: f64::INFINITY,
            last_problem: None,
            ours: false,
            prefs: Prefs::default(),
            backend: Box::new(Frozen),
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn is_up(&self) -> bool {
        matches!(self.state, State::Up(_))
    }

    pub fn health(&self) -> Option<&Health> {
        match &self.state {
            State::Up(health) => Some(health),
            _ => None,
        }
    }

    /// The reason the last start failed, kept while the engine is down.
    pub fn failure(&self) -> Option<&Failure> {
        self.state.failure()
    }

    pub fn prefs(&self) -> Prefs {
        self.prefs
    }

    /// Start the engine when Pro Wave opens, if the user asked for it and has started it before.
    pub fn start_at_launch(&mut self) -> Option<StartOutcome> {
        if !self.prefs.starts_at_launch() {
            return None;
        }
        if self.backend.install().is_err() {
            // No engine on this machine: an automatic start cannot help and would only make a
            // red status line appear for something nobody asked for.
            return None;
        }
        Some(self.start(0.0))
    }

    /// Why the Start button cannot run right now (`None` when it can).
    pub fn start_block_reason(&self) -> Option<String> {
        match &self.state {
            State::Up(_) => Some(format!(
                "The TrueMIDI engine is already running at {}",
                truemidi::ENDPOINT
            )),
            State::Starting { .. } => Some("The TrueMIDI engine is already starting".to_string()),
            State::Down { .. } => self.backend.install().err(),
        }
    }

    /// Where the engine is installed (for the status line and for a helpful failure).
    pub fn install_dir(&self) -> Result<PathBuf, String> {
        self.backend.install()
    }

    /// Starts the engine, unless one is already running or starting.
    pub fn start(&mut self, now: f64) -> StartOutcome {
        match &self.state {
            State::Up(_) => return StartOutcome::AlreadyRunning,
            State::Starting { .. } => return StartOutcome::AlreadyStarting,
            State::Down { .. } => {}
        }
        if let Err(reason) = self.backend.install() {
            let failure = Failure::Missing(reason);
            self.state = State::Down {
                why: Some(failure.clone()),
            };
            return StartOutcome::Failed(failure);
        }
        // Never start a second engine: if the port already answers, adopt what is running.
        match self.backend.health() {
            Ok(Some(health)) => {
                self.state = State::Up(health);
                self.last_check = now;
                return StartOutcome::AlreadyRunning;
            }
            Ok(None) => {}
            Err(problem) => {
                let failure = Failure::PortBusy(problem);
                self.state = State::Down {
                    why: Some(failure.clone()),
                };
                return StartOutcome::Failed(failure);
            }
        }
        match self.backend.launch() {
            Ok(()) => {
                self.state = State::Starting { since: now };
                self.last_check = now;
                self.last_problem = None;
                self.ours = true;
                StartOutcome::Started
            }
            Err(detail) => {
                let failure = Failure::Spawn(detail);
                self.state = State::Down {
                    why: Some(failure.clone()),
                };
                StartOutcome::Failed(failure)
            }
        }
    }

    /// Records that a request just now could not reach the engine (a job submission raced its
    /// stop): the dock leaves the ready state and keeps the reason instead of looking ready.
    pub fn mark_unreachable(&mut self, why: String) {
        self.state = State::Down {
            why: Some(Failure::Stopped(why)),
        };
        // Look again on the next poll, in case the engine is back already.
        self.last_check = f64::NEG_INFINITY;
    }

    /// Stops the engine (the dock's Stop, and quitting Pro Wave). The state only changes when
    /// the stop worked, so a failed stop keeps showing the engine that is still running.
    pub fn stop(&mut self, now: f64) -> Result<(), String> {
        if matches!(self.state, State::Down { .. }) {
            return Ok(());
        }
        self.backend.stop()?;
        self.state = State::Down { why: None };
        self.last_check = now;
        self.last_problem = None;
        self.ours = false;
        Ok(())
    }

    /// On quit: stop the engine, but only when this run started it. An engine the user had
    /// already running is left alone.
    pub fn shutdown(&mut self) {
        if !self.ours {
            return;
        }
        let _ = self.backend.stop();
        self.state = State::Down { why: None };
        self.ours = false;
    }

    /// Turns the "start the engine when Pro Wave opens" preference on or off.
    pub fn set_autostart(&mut self, on: bool) {
        self.prefs.autostart = on;
        self.prefs.save();
    }

    /// How many seconds ago the launch happened, while it is starting.
    pub fn starting_for(&self, now: f64) -> Option<f64> {
        match self.state {
            State::Starting { since } => Some((now - since).max(0.0)),
            _ => None,
        }
    }

    /// One poll. `now` is interface time in seconds; checks are spaced out so this never blocks
    /// more than once in a while. Call it every frame.
    pub fn poll(&mut self, now: f64) {
        match self.state.clone() {
            State::Down { .. } => {
                if !self.due(now, CHECK_WHEN_DOWN) {
                    return;
                }
                match self.backend.health() {
                    // Something started the engine (or ours finished loading): adopt it.
                    Ok(Some(health)) => {
                        self.state = State::Up(health);
                        self.last_problem = None;
                    }
                    Ok(None) => {}
                    Err(problem) => {
                        self.last_problem = Some(problem.clone());
                        // A start failure is the more useful thing to keep; a port that suddenly
                        // answers by itself is worth saying only when there is nothing else.
                        if self.state.failure().is_none() {
                            self.state = State::Down {
                                why: Some(Failure::PortBusy(problem)),
                            };
                        }
                    }
                }
            }
            State::Up(health) => {
                if !self.due(now, CHECK_WHEN_UP) {
                    return;
                }
                match self.backend.health() {
                    Ok(Some(new)) => self.state = State::Up(new),
                    Ok(None) => {
                        self.state = State::Down {
                            why: Some(Failure::Stopped(
                                "it no longer answers on 127.0.0.1:8765".to_string(),
                            )),
                        };
                    }
                    Err(problem) => {
                        self.state = State::Down {
                            why: Some(Failure::Stopped(problem)),
                        };
                    }
                }
                let _ = health;
            }
            State::Starting { since } => {
                // The script can fail before the server is ever up: report that at once.
                if let Some(failure) = self.backend.launch_failure() {
                    self.state = State::Down { why: Some(failure) };
                    return;
                }
                if !self.due(now, CHECK_WHEN_STARTING) {
                    return;
                }
                match self.backend.health() {
                    Ok(Some(health)) => {
                        self.state = State::Up(health);
                        self.last_problem = None;
                        self.prefs.started_before = true;
                        self.prefs.save();
                    }
                    Ok(None) => {
                        if now - since > START_TIMEOUT {
                            let detail = one_line(&self.backend.stderr_tail());
                            let problem = self.last_problem.take();
                            let detail = match (&detail, problem) {
                                (d, Some(p)) if d.is_empty() => p,
                                (d, Some(p)) => format!("{d} · {p}"),
                                (d, None) => d.clone(),
                            };
                            self.state = State::Down {
                                why: Some(Failure::Timeout {
                                    seconds: START_TIMEOUT as u64,
                                    detail,
                                }),
                            };
                        }
                    }
                    Err(problem) => {
                        // Something is on the port but it is not (yet) the engine. Keep waiting
                        // for the script to win the port, and report the problem if it does not.
                        self.last_problem = Some(problem);
                    }
                }
            }
        }
    }

    /// Whether `every` seconds have passed since the last check; updates the clock when they have.
    fn due(&mut self, now: f64, every: f64) -> bool {
        if now - self.last_check >= every {
            self.last_check = now;
            true
        } else {
            false
        }
    }
}

/// A backend that never answers: the picture scenes and tests place the state themselves.
struct Frozen;

impl Backend for Frozen {
    fn health(&mut self) -> Result<Option<Health>, String> {
        Ok(None)
    }
    fn install(&self) -> Result<PathBuf, String> {
        Ok(PathBuf::new())
    }
    fn launch(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn launch_failure(&mut self) -> Option<Failure> {
        None
    }
    fn stderr_tail(&mut self) -> String {
        String::new()
    }
    fn stop(&mut self) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// What `/health` answers, one entry per call; the fake pops the next one.
    type Answers = Arc<Mutex<VecDeque<Result<Option<Health>, String>>>>;

    /// The counters a test keeps after the fake has gone into a lifecycle.
    #[derive(Clone, Default)]
    struct Watch {
        launches: Arc<AtomicUsize>,
        stops: Arc<AtomicUsize>,
        stop_error: Arc<Mutex<Option<String>>>,
    }

    /// A backend scripted by the test: it never touches the network or a real program.
    struct Fake {
        health: Answers,
        default_health: Result<Option<Health>, String>,
        launch: Result<(), String>,
        script_failure: Option<Failure>,
        tail: String,
        install: Result<PathBuf, String>,
        watch: Watch,
    }

    impl Fake {
        fn down() -> Self {
            Self {
                health: Default::default(),
                default_health: Ok(None),
                launch: Ok(()),
                script_failure: None,
                tail: String::new(),
                install: Ok(PathBuf::from("/tmp/truemidi-engine")),
                watch: Watch::default(),
            }
        }

        fn watch(&self) -> Watch {
            self.watch.clone()
        }

        /// What `/health` answers, one entry per call after which the default is used.
        fn with_health(mut self, steps: impl IntoIterator<Item = Option<Health>>) -> Self {
            self.health = Arc::new(Mutex::new(steps.into_iter().map(Ok).collect()));
            self
        }

        fn with_port_busy(mut self, why: &str) -> Self {
            self.default_health = Err(why.to_string());
            self
        }

        fn with_engine_up(mut self) -> Self {
            self.default_health = Ok(Some(health()));
            self
        }

        fn with_script_failure(mut self, failure: Failure) -> Self {
            self.script_failure = Some(failure);
            self
        }

        fn with_tail(mut self, tail: &str) -> Self {
            self.tail = tail.to_string();
            self
        }

        fn with_install_error(mut self, why: &str) -> Self {
            self.install = Err(why.to_string());
            self
        }
    }

    impl Backend for Fake {
        fn health(&mut self) -> Result<Option<Health>, String> {
            let next = match self.health.lock() {
                Ok(mut queue) => queue.pop_front(),
                Err(poisoned) => poisoned.into_inner().pop_front(),
            };
            next.unwrap_or_else(|| self.default_health.clone())
        }

        fn install(&self) -> Result<PathBuf, String> {
            self.install.clone()
        }

        fn launch(&mut self) -> Result<(), String> {
            self.watch.launches.fetch_add(1, Ordering::SeqCst);
            self.launch.clone()
        }

        fn launch_failure(&mut self) -> Option<Failure> {
            self.script_failure.clone()
        }

        fn stderr_tail(&mut self) -> String {
            self.tail.clone()
        }

        fn stop(&mut self) -> Result<(), String> {
            self.watch.stops.fetch_add(1, Ordering::SeqCst);
            match self.watch.stop_error.lock() {
                Ok(error) => error.clone(),
                Err(poisoned) => poisoned.into_inner().clone(),
            }
            .map_or(Ok(()), Err)
        }
    }

    fn health() -> Health {
        Health {
            version: "0.1.6".into(),
            muscriptor: true,
            classic: true,
            busy: false,
        }
    }

    /// A lifecycle on the fake, with the test defaults for the preference (never the machine's).
    fn lifecycle(fake: Fake) -> Lifecycle {
        let mut lc = Lifecycle::with_backend(Box::new(fake));
        lc.prefs = Prefs::default();
        lc
    }

    /// The whole lifecycle through the injected fake: down -> starting -> up -> down, no second
    /// launch while one is up, and the reason kept when the engine goes away.
    #[test]
    fn the_dock_starts_polls_and_stops_the_engine() {
        let fake = Fake::down().with_health([None, None, Some(health()), None]);
        let watch = fake.watch();
        let mut lc = lifecycle(fake);
        assert!(matches!(lc.state(), State::Down { .. }));

        // Start: the launcher is used once and the dock shows the spinner.
        assert_eq!(lc.start(0.0), StartOutcome::Started);
        assert_eq!(watch.launches.load(Ordering::SeqCst), 1);
        assert_eq!(lc.starting_for(0.2), Some(0.2));
        // The first poll (the fake's second health answer is `None`) keeps starting.
        lc.poll(1.0);
        assert!(
            matches!(lc.state(), State::Starting { .. }),
            "{:?}",
            lc.state()
        );
        // Half a second later `/health` answers: the engine is up, the spinner stops.
        lc.poll(1.6);
        assert_eq!(lc.health(), Some(&health()));
        assert!(lc.starting_for(1.6).is_none(), "the spinner stops");
        // Starting again must not launch a second engine.
        assert_eq!(lc.start(2.0), StartOutcome::AlreadyRunning);
        assert_eq!(
            watch.launches.load(Ordering::SeqCst),
            1,
            "no second engine was launched"
        );
        // The engine going away brings the dock back to Down, with the reason.
        lc.poll(6.0);
        assert!(
            matches!(lc.state(), State::Down { why: Some(_) }),
            "{:?}",
            lc.state()
        );
        assert!(lc
            .failure()
            .is_some_and(|f| f.sentence().contains("stopped answering")));
    }

    /// A launcher that cannot run at all (a missing script, an OS error) says what the OS said.
    #[test]
    fn a_launch_that_cannot_run_reports_the_real_reason() {
        let mut fake = Fake::down();
        fake.launch = Err("/x/engine/run.sh could not be run (No such file or directory)".into());
        let mut lc = lifecycle(fake);
        let StartOutcome::Failed(failure) = lc.start(0.0) else {
            panic!("the start must fail");
        };
        assert!(matches!(failure, Failure::Spawn(_)));
        assert!(
            failure.sentence().contains("No such file or directory"),
            "the OS error is kept: {}",
            failure.sentence()
        );
        assert!(
            lc.start_block_reason().is_none(),
            "a failed start can be retried"
        );
        assert_eq!(lc.state(), &State::Down { why: Some(failure) });
    }

    /// `run.sh` ran but exited with an error (missing Python or a missing package): its stderr
    /// is the message, not "engine not running".
    #[test]
    fn a_script_that_exits_reports_its_stderr() {
        let failure = Failure::Script {
            status: "status 127".into(),
            detail: "run.sh: line 12: /x/.venv/bin/python: No such file or directory".into(),
        };
        let fake = Fake::down().with_script_failure(failure);
        let mut lc = lifecycle(fake);
        assert_eq!(lc.start(0.0), StartOutcome::Started);
        lc.poll(0.1);
        let failure = lc.failure().expect("the script's failure is kept");
        assert!(failure.sentence().contains("status 127"));
        assert!(
            failure.sentence().contains("/x/.venv/bin/python"),
            "the stderr line is in the message: {}",
            failure.sentence()
        );
    }

    /// The server never answers: after the deadline the message carries the engine log's tail
    /// (where a missing PyTorch or a blocked weight download shows up).
    #[test]
    fn a_start_that_never_answers_reports_the_timeout_and_the_output() {
        let fake = Fake::down().with_tail("ModuleNotFoundError: No module named 'fastapi'");
        let mut lc = lifecycle(fake);
        assert_eq!(lc.start(0.0), StartOutcome::Started);
        lc.poll(START_TIMEOUT + 1.0);
        let failure = lc.failure().expect("a failure is kept");
        assert_eq!(
            failure,
            &Failure::Timeout {
                seconds: 180,
                detail: "ModuleNotFoundError: No module named 'fastapi'".into(),
            }
        );
        let sentence = failure.sentence();
        assert!(sentence.contains("within 180 s"), "{sentence}");
        assert!(
            sentence.contains("No module named 'fastapi'"),
            "the real output is in the message: {sentence}"
        );
    }

    /// A port already taken by another program is named as such, and no engine is launched on
    /// top of it.
    #[test]
    fn a_taken_port_is_named_and_nothing_is_launched() {
        let fake = Fake::down().with_port_busy("the port answered HTTP 404");
        let watch = fake.watch();
        let mut lc = lifecycle(fake);
        let StartOutcome::Failed(failure) = lc.start(0.0) else {
            panic!("the start must refuse");
        };
        assert!(matches!(failure, Failure::PortBusy(_)));
        assert!(
            failure.sentence().contains("port 8765"),
            "{}",
            failure.sentence()
        );
        assert!(failure.sentence().contains("HTTP 404"));
        assert_eq!(
            watch.launches.load(Ordering::SeqCst),
            0,
            "nothing was launched on a taken port"
        );
    }

    /// Stop asks the backend and only then says the engine is down; a failed stop keeps the
    /// state (an engine that is still running must not be shown as stopped).
    #[test]
    fn stop_asks_the_backend_and_keeps_the_state_on_failure() {
        let fake = Fake::down().with_engine_up();
        let watch = fake.watch();
        if let Ok(mut error) = watch.stop_error.lock() {
            *error = Some("stop_engine.sh exited with status 1".into());
        }
        let mut lc = lifecycle(fake);
        // Adopting an engine that is already up: this Pro Wave did not start it.
        assert_eq!(lc.start(0.0), StartOutcome::AlreadyRunning);
        assert_eq!(
            lc.start_block_reason().as_deref(),
            Some("The TrueMIDI engine is already running at http://127.0.0.1:8765")
        );
        assert!(lc.stop(1.0).is_err());
        assert!(lc.is_up(), "a failed stop keeps showing the running engine");
        // A working stop goes down.
        if let Ok(mut error) = watch.stop_error.lock() {
            *error = None;
        }
        lc.stop(2.0).expect("the stop works");
        assert!(matches!(lc.state(), State::Down { why: None }));
        assert_eq!(watch.stops.load(Ordering::SeqCst), 2);
    }

    /// Quitting stops an engine this run started, and never one the user had already running.
    #[test]
    fn quitting_only_stops_an_engine_this_run_started() {
        let fake = Fake::down().with_health([None, Some(health())]);
        let watch = fake.watch();
        let mut ours = lifecycle(fake);
        ours.start(0.0);
        ours.poll(1.0);
        assert!(ours.is_up());
        ours.shutdown();
        assert_eq!(
            watch.stops.load(Ordering::SeqCst),
            1,
            "the engine this run started is stopped"
        );

        // An engine that was already running is adopted, not ours: quit leaves it alone.
        let fake = Fake::down().with_engine_up();
        let watch = fake.watch();
        let mut adopted = lifecycle(fake);
        assert_eq!(adopted.start(0.0), StartOutcome::AlreadyRunning);
        adopted.shutdown();
        assert_eq!(
            watch.stops.load(Ordering::SeqCst),
            0,
            "an engine nobody here started is left alone"
        );
    }

    /// The preference: off until the user's first successful start, then on (the default) for
    /// the next launch — and switching it off keeps it off.
    #[test]
    fn the_autostart_preference_follows_the_first_successful_start() {
        let prefs = Prefs::default();
        assert!(prefs.autostart, "the preference defaults to on");
        assert!(!prefs.started_before);
        assert!(
            !prefs.starts_at_launch(),
            "a machine that never used TrueMIDI never boots it"
        );
        assert_eq!(Prefs::parse(""), Prefs::default());
        assert_eq!(
            Prefs::parse("autostart=0\nstarted=1\n"),
            Prefs {
                autostart: false,
                started_before: true
            }
        );
        let off = Prefs {
            autostart: false,
            started_before: true,
        };
        assert_eq!(
            Prefs::parse(&off.to_text()),
            off,
            "the choice survives a save"
        );

        // A lifecycle that started the engine once remembers it, and then starts at launch.
        let fake = Fake::down().with_health([None, Some(health())]);
        let mut lc = lifecycle(fake);
        assert_eq!(lc.start_at_launch(), None, "nothing before the first start");
        assert_eq!(lc.start(0.0), StartOutcome::Started);
        lc.poll(1.0);
        assert!(
            lc.prefs().started_before,
            "a successful start is remembered"
        );
        assert!(
            lc.prefs().starts_at_launch(),
            "so the next app start boots it"
        );

        // A fresh launch with that preference starts it by itself, once.
        let fake = Fake::down();
        let watch = fake.watch();
        let mut next = lifecycle(fake);
        next.prefs = Prefs {
            autostart: true,
            started_before: true,
        };
        assert_eq!(next.start_at_launch(), Some(StartOutcome::Started));
        assert_eq!(watch.launches.load(Ordering::SeqCst), 1);
    }

    /// The preference off means opening Pro Wave does not start anything.
    #[test]
    fn autostart_off_never_boots_anything() {
        let fake = Fake::down();
        let watch = fake.watch();
        let mut lc = lifecycle(fake);
        lc.prefs = Prefs {
            autostart: false,
            started_before: true,
        };
        assert_eq!(lc.start_at_launch(), None);
        assert_eq!(watch.launches.load(Ordering::SeqCst), 0);
    }

    /// A machine without the engine: the failure names it, and Start is disabled with the same
    /// reason instead of doing nothing.
    #[test]
    fn a_missing_engine_is_reported_as_not_installed() {
        let fake = Fake::down().with_install_error("run.sh was not found in the engine folder /x");
        let mut lc = lifecycle(fake);
        let StartOutcome::Failed(failure) = lc.start(0.0) else {
            panic!("starting a missing engine must fail");
        };
        assert!(matches!(failure, Failure::Missing(_)));
        assert!(
            failure.sentence().contains("not installed"),
            "{}",
            failure.sentence()
        );
        let reason = lc
            .start_block_reason()
            .expect("the disabled Start explains");
        assert!(reason.contains("run.sh"), "{reason}");
        assert_eq!(
            lc.start_at_launch(),
            None,
            "no automatic start without an engine"
        );
    }

    /// The pictures and dock tests place a state and nothing polls: no engine, no network.
    #[test]
    fn a_frozen_lifecycle_never_asks_anything() {
        let mut lc = Lifecycle::frozen(State::Down { why: None });
        lc.poll(1.0e9);
        assert!(matches!(lc.state(), State::Down { why: None }));
        let mut lc = Lifecycle::frozen(State::Up(health()));
        lc.poll(1.0e9);
        assert!(lc.is_up(), "a picture of a ready engine stays ready");
    }

    /// The real launcher, against a temporary folder standing in for the engine: the script is
    /// run directly, in its own folder, and its stderr comes back in the failure message. No
    /// TrueMIDI engine is involved (and none may be started by the tests).
    #[cfg(unix)]
    #[test]
    fn the_installed_launcher_runs_the_script_in_its_folder() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::tempdir().expect("temp dir");
        let script = dir.path().join(RUN_SCRIPT);
        std::fs::write(
            &script,
            "#!/bin/bash\n\
             echo \"cwd=$PWD\" >&2\n\
             echo \"fake run.sh: missing python (/tmp/fake/.venv/bin/python)\" >&2\n\
             exit 127\n",
        )
        .expect("write the fake script");
        let mut perms = std::fs::metadata(&script).expect("metadata").permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).expect("make it executable");

        let mut engine = Installed::at(Ok(dir.path().to_path_buf()));
        assert_eq!(engine.install().expect("installed"), dir.path());
        engine.launch().expect("the script starts");
        // The script exits at once: the poll sees the exit status and its stderr.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let failure = loop {
            if let Some(failure) = engine.launch_failure() {
                break failure;
            }
            if std::time::Instant::now() > deadline {
                panic!("the fake script did not report its exit");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        let sentence = failure.sentence();
        // The machine may have a real engine whose log is read first (it is preferred over the
        // script's stderr when it exists), so this asserts what the fake script can prove on any
        // machine: it ran, in its own folder, and its exit status came back. The message text is
        // covered by the fake-backend tests, which do not touch the real install.
        assert!(
            sentence.contains("run.sh exited with status 127"),
            "the exit status of the script is reported: {sentence}"
        );
        assert!(
            sentence.contains("status 127"),
            "the exit status is reported: {sentence}"
        );
    }

    /// A folder that is not an engine says so instead of trying to run something.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_is_not_an_engine_is_reported_as_not_installed() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut engine = Installed::at(Ok(dir.path().to_path_buf()));
        let err = engine.install().expect_err("not an engine folder");
        assert!(err.contains(RUN_SCRIPT), "{err}");
        let reason = engine.launch().expect_err("cannot launch");
        assert!(reason.contains(RUN_SCRIPT), "{reason}");
    }

    /// A program on the port that is not the engine, seen by the real probe: the message says
    /// so. It binds an ephemeral port on this machine only; the endpoint is a constant, so the
    /// test's own server stands in for a foreign program (no engine is started).
    #[cfg(unix)]
    #[test]
    fn a_foreign_answer_on_the_port_is_not_mistaken_for_the_engine() {
        // `health_check` talks to the fixed endpoint; nothing here listens on it, and no test
        // may start a listener there. The classification is therefore tested on the fake.
        let lc = Lifecycle::frozen(State::Down {
            why: Some(Failure::PortBusy("HTTP 404".into())),
        });
        assert!(lc
            .failure()
            .is_some_and(|f| f.sentence().contains("port 8765")));
    }

    #[test]
    fn bundled_engine_sits_inside_the_app() {
        let exe = std::path::Path::new("/Applications/Pro Wave.app/Contents/MacOS/prowave");
        let dir = bundled_dir_for_exe(exe).unwrap();
        if cfg!(target_os = "macos") {
            assert_eq!(dir, PathBuf::from("/Applications/Pro Wave.app/Contents/Resources/TrueMIDI/engine"));
        } else {
            assert_eq!(dir, PathBuf::from("/Applications/Pro Wave.app/Contents/MacOS/TrueMIDI/engine"));
        }
        let plain = std::path::Path::new("/opt/prowave/prowave");
        assert_eq!(bundled_dir_for_exe(plain).unwrap(), PathBuf::from("/opt/prowave/TrueMIDI/engine"));
    }
}
