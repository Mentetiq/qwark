//! Local neural text-to-speech: Piper voices rendered by a persistent Python worker.
//!
//! The project ships `tts/piper_worker.py` and uses the Python environment in
//! `.venv` (package `piper-tts`, GPL-3.0-or-later) with the voice models under
//! `models/vits-piper-*`. The worker is started lazily on the first utterance,
//! keeps up to three voice models loaded and answers with JSON lines carrying
//! base64 PCM; this module wraps that PCM in a WAV container. When the runtime
//! or a model is missing, synthesis returns `TtsError::Unavailable` and the UI
//! says so instead of pretending a voice exists.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use serde_json::{Value, json};

use crate::voices;

/// How long one utterance may take before the worker is discarded and restarted.
const SYNTH_TIMEOUT: Duration = Duration::from_secs(60);
/// Spoken replies are clipped to this many characters (the chat shows the full text).
pub const MAX_SPEAK_CHARS: usize = 1500;
const CACHE_ENTRIES: usize = 16;
const WORKER_SCRIPT: &str = "piper_worker.py";

#[derive(Debug, Clone)]
pub struct TtsSetup {
    pub python: PathBuf,
    pub script: PathBuf,
    pub models: PathBuf,
    pub root: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum TtsError {
    #[error("neural voices are not installed: {0}")]
    Unavailable(String),
    #[error("there is nothing to speak")]
    InvalidText,
    #[error("speech synthesis failed: {0}")]
    Synth(String),
}

pub struct TtsEngine {
    setup: Option<TtsSetup>,
    worker: Mutex<Option<Worker>>,
    cache: Mutex<VecDeque<(String, Vec<u8>)>>,
}

impl TtsEngine {
    /// Engine with no Piper runtime (tests, or an install without voices).
    pub fn disabled() -> Self {
        Self {
            setup: None,
            worker: Mutex::new(None),
            cache: Mutex::new(VecDeque::new()),
        }
    }

    /// Locate `tts/piper_worker.py`, `models/` and the Python environment next to
    /// the exe (walking up from `target/debug` or `target/release`), the current
    /// directory, `QWARK_HOME`, or the compile-time project folder for dev builds.
    pub fn discover() -> Self {
        let python_override = std::env::var_os("QWARK_TTS_PYTHON")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        Self::from_roots(&candidate_roots(), python_override.as_deref())
    }

    fn from_roots(roots: &[PathBuf], python_override: Option<&Path>) -> Self {
        let mut setup = None;
        for root in roots {
            let script = root.join("tts").join(WORKER_SCRIPT);
            let models = root.join("models");
            if !script.is_file() || !models.is_dir() {
                continue;
            }
            let python = python_override
                .filter(|path| path.is_file())
                .map(Path::to_path_buf)
                .or_else(|| find_python(root));
            if let Some(python) = python {
                setup = Some(TtsSetup {
                    python,
                    script,
                    models,
                    root: root.clone(),
                });
                break;
            }
        }
        Self {
            setup,
            worker: Mutex::new(None),
            cache: Mutex::new(VecDeque::new()),
        }
    }

    pub fn available(&self) -> bool {
        self.setup.is_some()
    }

    /// Synthesize `text` with the profile `voice_id` and return a WAV file.
    pub fn synthesize(&self, voice_id: &str, text: &str) -> Result<Vec<u8>, TtsError> {
        let setup = self.setup.as_ref().ok_or_else(|| {
            TtsError::Unavailable("the Piper runtime was not found next to Qwark".to_string())
        })?;
        let clean = clean_text(text);
        if clean.is_empty() {
            return Err(TtsError::InvalidText);
        }
        let (dir, file) = voices::model_for(voice_id)
            .ok_or_else(|| TtsError::Unavailable(format!("unknown voice: {voice_id}")))?;
        let model_path = setup.models.join(dir).join(file);
        if !model_path.is_file() {
            return Err(TtsError::Unavailable(format!(
                "the voice model is missing: {file}"
            )));
        }
        let cache_key = format!("{voice_id}\u{1}{clean}");
        if let Ok(cache) = self.cache.lock()
            && let Some((_, audio)) = cache.iter().find(|(key, _)| key == &cache_key)
        {
            return Ok(audio.clone());
        }

        let mut guard = self.worker.lock().unwrap_or_else(|p| p.into_inner());
        if !guard.as_mut().is_some_and(Worker::is_alive) {
            *guard = None;
            *guard = Some(spawn_worker(setup)?);
        }
        let request = json!({
            "id": 1,
            "text": clean,
            "model": model_path.to_string_lossy().replace('\\', "/"),
        })
        .to_string();
        let response = match guard.as_mut() {
            Some(worker) => worker.request(&request),
            None => Err(TtsError::Synth("voice worker is not running".to_string())),
        };
        let response = match response {
            Ok(response) => response,
            Err(err) => {
                // A broken pipe or a timeout leaves the worker in an unknown state.
                *guard = None;
                return Err(err);
            }
        };
        drop(guard);

        if response.get("ok").and_then(Value::as_bool) != Some(true) {
            let message = response
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("the voice worker returned an error")
                .to_string();
            return if response.get("id").is_none_or(Value::is_null) {
                Err(TtsError::Unavailable(message))
            } else {
                Err(TtsError::Synth(message))
            };
        }
        let sample_rate = response
            .get("sample_rate")
            .and_then(Value::as_u64)
            .unwrap_or(22_050) as u32;
        let pcm = decode_base64(
            response
                .get("pcm")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        )?;
        if pcm.len() < 2 {
            return Err(TtsError::Synth(
                "the voice worker produced no audio".to_string(),
            ));
        }
        let wav = wav_from_pcm(&pcm, sample_rate);
        if let Ok(mut cache) = self.cache.lock() {
            cache.push_front((cache_key, wav.clone()));
            cache.truncate(CACHE_ENTRIES);
        }
        Ok(wav)
    }
}

fn clean_text(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(MAX_SPEAK_CHARS).collect()
}

fn candidate_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut push = |path: PathBuf| {
        if path.is_dir() && !roots.contains(&path) {
            roots.push(path);
        }
    };
    if let Some(home) = std::env::var_os("QWARK_HOME").filter(|value| !value.is_empty()) {
        push(PathBuf::from(home));
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(Path::to_path_buf);
        for _ in 0..3 {
            let Some(current) = dir else { break };
            push(current.clone());
            dir = current.parent().map(Path::to_path_buf);
        }
    }
    // Development convenience only: the compile-time project folder would otherwise
    // embed the builder's absolute path (user name / directory layout) into release
    // binaries. Release builds rely on the exe ancestors, QWARK_HOME and the cwd.
    #[cfg(debug_assertions)]
    push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    if let Ok(cwd) = std::env::current_dir() {
        push(cwd);
    }
    roots
}

#[cfg(windows)]
fn find_python(root: &Path) -> Option<PathBuf> {
    [
        root.join(".venv").join("Scripts").join("python.exe"),
        root.join("tts").join("python").join("python.exe"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

#[cfg(not(windows))]
fn find_python(root: &Path) -> Option<PathBuf> {
    [
        root.join(".venv").join("bin").join("python"),
        root.join(".venv").join("bin").join("python3"),
        root.join("tts").join("python").join("bin").join("python3"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

struct Worker {
    child: Child,
    stdin: ChildStdin,
    stdout: Receiver<String>,
}

impl Worker {
    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn request(&mut self, line: &str) -> Result<Value, TtsError> {
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.write_all(b"\n"))
            .and_then(|_| self.stdin.flush())
            .map_err(|err| TtsError::Synth(format!("could not reach the voice worker: {err}")))?;
        match self.stdout.recv_timeout(SYNTH_TIMEOUT) {
            Ok(line) => serde_json::from_str(&line)
                .map_err(|err| TtsError::Synth(format!("voice worker sent invalid JSON: {err}"))),
            Err(_) => Err(TtsError::Synth(
                "the voice worker timed out or exited".to_string(),
            )),
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn_worker(setup: &TtsSetup) -> Result<Worker, TtsError> {
    let mut command = Command::new(&setup.python);
    command
        .arg(&setup.script)
        .current_dir(&setup.root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|err| TtsError::Unavailable(format!("could not start the voice worker: {err}")))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| TtsError::Synth("voice worker stdin is unavailable".to_string()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| TtsError::Synth("voice worker stdout is unavailable".to_string()))?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            match line {
                Ok(text) => {
                    if tx.send(text).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    Ok(Worker {
        child,
        stdin,
        stdout: rx,
    })
}

/// Wrap mono 16-bit little-endian PCM in a RIFF/WAVE container.
pub fn wav_from_pcm(pcm: &[u8], sample_rate: u32) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(pcm);
    wav
}

fn decode_base64(input: &str) -> Result<Vec<u8>, TtsError> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => return Err(TtsError::Synth("invalid base64 audio".to_string())),
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_describes_mono_16_bit_pcm() {
        let wav = wav_from_pcm(&[1, 2, 3, 4, 5, 6], 22_050);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 42);
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 6);
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 22_050);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(wav.len(), 50);
    }

    #[test]
    fn base64_decoder_handles_padding_and_whitespace() {
        assert_eq!(decode_base64("SGVsbG8=").unwrap(), b"Hello");
        assert_eq!(decode_base64("aGk=").unwrap(), b"hi");
        assert_eq!(decode_base64("").unwrap(), b"");
        assert_eq!(decode_base64("YQ==").unwrap(), b"a");
        assert!(decode_base64("not base64!!").is_err());
    }

    #[test]
    fn disabled_engine_reports_unavailable_instead_of_silently_failing() {
        let engine = TtsEngine::disabled();
        assert!(!engine.available());
        match engine.synthesize("en-ryan", "Hello") {
            Err(TtsError::Unavailable(_)) => {}
            other => panic!("expected Unavailable, got {other:?}"),
        }
    }

    #[test]
    fn discovery_requires_script_models_and_python() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::create_dir_all(root.join("tts")).unwrap();
        std::fs::create_dir_all(root.join("models")).unwrap();
        std::fs::write(root.join("tts").join(WORKER_SCRIPT), "# worker").unwrap();
        // No Python next to the project yet.
        let engine = TtsEngine::from_roots(std::slice::from_ref(&root.to_path_buf()), None);
        assert!(!engine.available());
        // A python override that exists makes the engine available.
        let python = root.join("fake-python.exe");
        std::fs::write(&python, b"stub").unwrap();
        let engine =
            TtsEngine::from_roots(std::slice::from_ref(&root.to_path_buf()), Some(&python));
        assert!(engine.available());
        assert_eq!(engine.setup.as_ref().unwrap().models, root.join("models"));
    }

    #[test]
    fn text_is_collapsed_and_clipped() {
        assert_eq!(clean_text("  hello \n  world  "), "hello world");
        let long = "я".repeat(MAX_SPEAK_CHARS + 50);
        assert_eq!(clean_text(&long).chars().count(), MAX_SPEAK_CHARS);
        assert_eq!(clean_text("   "), "");
    }
}
