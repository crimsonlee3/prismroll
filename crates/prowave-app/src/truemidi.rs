//! TrueMIDI: the local transcription engine (design v4's dock).
//!
//! TrueMIDI runs as a Python server on the machine (`127.0.0.1:8765`), so Pro Wave talks to it
//! over HTTP: `GET /health`, `POST /jobs` with the input file, then poll `GET /jobs/{id}` until
//! the job is done. The result names one MIDI file per detected instrument plus the time
//! signature, tempo and key it worked out.
//!
//! Everything here is a thin client: no model runs inside Pro Wave, and a missing engine is a
//! normal state (the dock says so) rather than an error path that could block the UI.

use std::path::Path;
use std::time::Duration;

/// Where the engine listens unless it is told otherwise.
pub const ENDPOINT: &str = "http://127.0.0.1:8765";

/// How long a health check may take. The engine answers instantly when it is up.
const TIMEOUT: Duration = Duration::from_secs(2);

/// What the engine says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Health {
    pub version: String,
    /// Which engines are installed (`muscriptor` is the good one; `classic` always works).
    pub muscriptor: bool,
    pub classic: bool,
    /// The engine is busy with another job.
    pub busy: bool,
}

/// One detected instrument and the MIDI file written for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    /// MIDI program number the engine suggests.
    pub program: u32,
    pub is_drum: bool,
    pub notes: usize,
    /// The `.mid` file this part was written to.
    pub midi: String,
    /// Lowest and highest pitch, when the part has notes.
    pub range: Option<(u8, u8)>,
}

/// A finished job.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JobResult {
    pub output_dir: String,
    pub bpm: f64,
    pub key: String,
    pub parts: Vec<Part>,
    pub all_parts_midi: String,
}

/// How far a job has got.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Queued,
    Running { fraction: f32, message: String },
    Done(JobResult),
    Failed(String),
}

/// Why a request did not work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The engine is not running, or the machine refused the connection.
    Unreachable(String),
    /// The engine answered with something this client does not understand.
    BadAnswer(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(why) => write!(f, "the TrueMIDI engine is not reachable ({why})"),
            Self::BadAnswer(why) => write!(f, "the TrueMIDI engine's answer made no sense: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// `GET /health`, with the three answers the engine's lifecycle has to tell apart: nothing is
/// listening (`Ok(None)`, the normal "not started" state), the engine answered, or something
/// answered that is not the engine (`Err` with what it said — another program on the port, a
/// timeout). The dock's Start button uses that difference to report the real reason.
pub fn health_check() -> Result<Option<Health>, String> {
    let url = format!("{ENDPOINT}/health");
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .new_agent();
    match agent.get(&url).call() {
        Ok(mut response) => match response.body_mut().read_to_string() {
            Ok(body) => parse_health(&body).map(Some).map_err(|e| e.to_string()),
            Err(e) => Err(format!("its answer could not be read ({e})")),
        },
        // Nothing is listening: that is the normal down state, not a failure.
        Err(ureq::Error::Io(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => Ok(None),
        Err(ureq::Error::StatusCode(code)) => Err(format!("the port answered HTTP {code}")),
        Err(e) => Err(e.to_string()),
    }
}

/// `POST /jobs`. Returns the job id to poll.
pub fn submit(input: &Path, options: Options) -> Result<String, Error> {
    let body = format!(
        r#"{{"input_path":{},"align_to_daw":{},"quantize":{},"estimate_velocity":{},"bpm_hint":{} }}"#,
        json_string(&input.to_string_lossy()),
        options.align_to_daw,
        options.quantize,
        options.estimate_velocity,
        options
            .bpm_hint
            .map_or("null".to_string(), |b| format!("{b}")),
    );
    let answer = request("POST", "/jobs", Some(&body))?;
    let parsed: serde_json::Value =
        serde_json::from_str(&answer).map_err(|e| Error::BadAnswer(format!("{e}: {answer}")))?;
    parsed
        .get("job_id")
        .and_then(|id| id.as_str())
        .map(str::to_string)
        .ok_or_else(|| Error::BadAnswer(format!("no job_id in {answer}")))
}

/// `GET /jobs/{id}`.
pub fn progress(job: &str) -> Result<Progress, Error> {
    let answer = request("GET", &format!("/jobs/{job}"), None)?;
    parse_progress(&answer)
}

/// A recording from the machine's input, for the dock's Record button.
pub struct Recorder {
    capture: prowave_engine::Capture,
    id: u32,
    path: std::path::PathBuf,
    started: f64,
}

/// Starts recording the input to a file the dock can hand to the engine.
pub fn start_recording(
    device: Option<&str>,
    source: prowave_engine::InputSource,
    now: f64,
) -> Result<Recorder, String> {
    let mut capture = prowave_engine::Capture::open(device).map_err(|e| e.to_string())?;
    let dir = crate::project_io::recordings_dir().join("TrueMIDI");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("truemidi take.wav");
    let id = capture.start(&path, source, 0).map_err(|e| e.to_string())?;
    Ok(Recorder {
        capture,
        id,
        path,
        started: now,
    })
}

impl Recorder {
    /// Seconds recorded so far.
    pub fn elapsed(&self, now: f64) -> f64 {
        (now - self.started).max(0.0)
    }

    /// Stops and returns the file to transcribe.
    pub fn finish(mut self) -> Result<std::path::PathBuf, String> {
        self.capture.stop(self.id).map_err(|e| e.to_string())?;
        Ok(self.path)
    }
}

/// A job this client started and is watching.
#[derive(Clone, Debug, PartialEq)]
pub struct Tracking {
    pub id: String,
    pub input: std::path::PathBuf,
    pub progress: Option<Progress>,
    /// When `/jobs/{id}` was last asked, so the dock polls a few times a second.
    pub checked: f64,
}

/// Submits `input` and returns the job to watch.
pub fn start(input: &Path, options: Options, now: f64) -> Result<Tracking, Error> {
    let id = submit(input, options)?;
    Ok(Tracking {
        id,
        input: input.to_path_buf(),
        progress: None,
        checked: now,
    })
}

/// What to ask the engine for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub quantize: f32,
    pub align_to_daw: bool,
    pub estimate_velocity: bool,
    pub bpm_hint: Option<f64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            quantize: 0.0,
            align_to_daw: true,
            estimate_velocity: true,
            bpm_hint: None,
        }
    }
}

fn parse_health(body: &str) -> Result<Health, Error> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|e| Error::BadAnswer(format!("{e}: {body}")))?;
    let engines = v.get("engines");
    Ok(Health {
        version: v
            .get("version")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        muscriptor: engines
            .and_then(|e| e.get("muscriptor"))
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        classic: engines
            .and_then(|e| e.get("classic"))
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        busy: v.get("busy").and_then(|x| x.as_bool()).unwrap_or(false),
    })
}

fn parse_progress(body: &str) -> Result<Progress, Error> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|e| Error::BadAnswer(format!("{e}: {body}")))?;
    let status = v.get("status").and_then(|x| x.as_str()).unwrap_or_default();
    Ok(match status {
        "queued" => Progress::Queued,
        "running" => Progress::Running {
            fraction: v.get("progress").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
            message: v
                .get("message")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
        },
        "error" => Progress::Failed(
            v.get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("unknown error")
                .to_string(),
        ),
        "done" => Progress::Done(parse_result(v.get("result").unwrap_or(&v))?),
        other => return Err(Error::BadAnswer(format!("unknown status {other}"))),
    })
}

fn parse_result(v: &serde_json::Value) -> Result<JobResult, Error> {
    let bpm = v.get("bpm").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let key = v
        .get("key")
        .map(|k| {
            let name = k.get("name").and_then(|x| x.as_str());
            let tonic = k.get("tonic").and_then(|x| x.as_str());
            let mode = k.get("mode").and_then(|x| x.as_str());
            match (name, tonic, mode) {
                (Some(n), _, _) => n.to_string(),
                (None, Some(t), Some(m)) => format!("{t} {m}"),
                _ => k.to_string(),
            }
        })
        .unwrap_or_default();
    let mut parts = Vec::new();
    for p in v
        .get("parts")
        .and_then(|x| x.as_array())
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        parts.push(Part {
            name: p
                .get("name")
                .and_then(|x| x.as_str())
                .unwrap_or("Part")
                .to_string(),
            program: p.get("program").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            is_drum: p.get("is_drum").and_then(|x| x.as_bool()).unwrap_or(false),
            notes: p.get("notes").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
            midi: p
                .get("midi")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            range: p
                .get("range")
                .and_then(|x| x.as_array())
                .filter(|r| r.len() == 2)
                .map(|r| {
                    (
                        r[0].as_u64().unwrap_or(0) as u8,
                        r[1].as_u64().unwrap_or(0) as u8,
                    )
                }),
        });
    }
    Ok(JobResult {
        output_dir: v
            .get("output_dir")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        bpm,
        key,
        parts,
        all_parts_midi: v
            .get("all_parts_midi")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
    })
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One HTTP request against the local engine.
fn request(method: &str, path: &str, body: Option<&str>) -> Result<String, Error> {
    let url = format!("{ENDPOINT}{path}");
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .new_agent();
    let mut response = match method {
        "POST" => agent
            .post(&url)
            .header("Content-Type", "application/json")
            .send(body.unwrap_or("{}")),
        _ => agent.get(&url).call(),
    }
    .map_err(|e| Error::Unreachable(e.to_string()))?;
    response
        .body_mut()
        .read_to_string()
        .map_err(|e| Error::BadAnswer(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_is_read_from_the_engine_s_answer() {
        let body = r#"{"ok":true,"version":"0.1.6","engines":{"muscriptor":true,"classic":false},"busy":true}"#;
        let health = parse_health(body).expect("parses");
        assert_eq!(health.version, "0.1.6");
        assert!(health.muscriptor);
        assert!(!health.classic);
        assert!(health.busy);
    }

    #[test]
    fn a_running_job_reports_its_progress() {
        let body = r#"{"id":"abc","status":"running","progress":0.42,"message":"Transcribing"}"#;
        assert_eq!(
            parse_progress(body).expect("parses"),
            Progress::Running {
                fraction: 0.42,
                message: "Transcribing".into()
            }
        );
    }

    #[test]
    fn a_finished_job_lists_the_parts_it_wrote() {
        let body = r#"{"id":"abc","status":"done","result":{
            "output_dir":"/tmp/tm","bpm":140.0,"key":{"tonic":"F","mode":"minor"},
            "all_parts_midi":"/tmp/tm/All Parts.mid",
            "parts":[
              {"name":"Lead vocal","program":53,"is_drum":false,"notes":42,"midi":"/tmp/tm/Lead vocal.mid","range":[60,79]},
              {"name":"Drums","program":0,"is_drum":true,"notes":29,"midi":"/tmp/tm/Drums.mid","range":null}
            ]}}"#;
        let Progress::Done(result) = parse_progress(body).expect("parses") else {
            panic!("expected a finished job");
        };
        assert_eq!(result.bpm, 140.0);
        assert_eq!(result.key, "F minor");
        assert_eq!(result.parts.len(), 2);
        assert_eq!(result.parts[0].name, "Lead vocal");
        assert_eq!(result.parts[0].range, Some((60, 79)));
        assert!(result.parts[1].is_drum);
        assert_eq!(result.parts[1].range, None);
    }

    #[test]
    fn a_failed_job_carries_its_reason() {
        let body = r#"{"id":"abc","status":"error","error":"no weights"}"#;
        assert_eq!(
            parse_progress(body).expect("parses"),
            Progress::Failed("no weights".into())
        );
    }

    #[test]
    fn paths_are_escaped_for_the_json_body() {
        assert_eq!(json_string(r#"a"b\c"#), r#""a\"b\\c""#);
    }
}
