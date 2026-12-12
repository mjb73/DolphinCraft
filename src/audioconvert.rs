//! Added feature, asked for: *Convert to MP3…* in the Tools menu.
//!
//! The person's words: "for dolphincraft in the tool section, I'd like to add a
//! tool for conversion from m4a to mp3".
//!
//! The work is done by **ffmpeg**, the program the machine already has for
//! audio and video (the video previews use it too, see `video.rs`), encoding
//! with `libmp3lame`. Nothing is decoded here: an m4a is AAC inside an MP4
//! container, and a Rust decoder for every input this window accepts would be
//! far more code than one argument list.
//!
//! Dolphin has no audio conversion action at all, so the wording, the bitrates
//! and the file naming are this build's own. What is kept from the original is
//! the way it names a second file: a name already taken steps aside to
//! `song (1).mp3` rather than overwriting anything, exactly as the resize and
//! duplicate rows do.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// The bitrate a fresh window starts on. 192 kbps is the rate a converted
/// album is usually wanted at: transparent for most ears, and smaller than the
/// 256–320 kbps an m4a from a store often carries.
pub const DEFAULT_BITRATE: u32 = 192;

/// The bitrates the window offers, one click each. They are the four the MP3
/// format itself is normally written at.
pub const BITRATES: [u32; 4] = [128, 192, 256, 320];

/// The bitrates the field accepts, so a value typed by hand cannot ask ffmpeg
/// for a rate libmp3lame would refuse. MPEG-1 layer 3 spans 32–320 kbps.
pub const MIN_BITRATE: u32 = 32;
pub const MAX_BITRATE: u32 = 320;

/// What this window reads: the audio formats a person actually has beside the
/// one they want. An `mp4` is left out on purpose — it is a video container, and
/// stripping the picture out of it is not what a row called *Convert to MP3*
/// should do to a film.
pub const INPUTS: [&str; 8] = ["m4a", "m4b", "aac", "wav", "flac", "ogg", "opus", "wma"];

pub fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Whether this window takes that file as something to convert.
pub fn supported(path: &Path) -> bool {
    INPUTS.contains(&extension(path).as_str())
}

/// Where ffmpeg is, if this machine has it — the same lookup the previews use.
pub fn ffmpeg() -> Option<PathBuf> {
    crate::video::ffmpeg()
}

/// The name the MP3 gets: the source's own stem with `.mp3`, beside it, stepped
/// aside to `song (1).mp3` when that name is taken. The source is never
/// overwritten — a converted copy is an addition, not a replacement.
pub fn output_path(src: &Path) -> PathBuf {
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "audio".to_string());
    step_aside(&src.with_file_name(format!("{stem}.mp3")))
}

/// The first free name of the same shape: `x.mp3`, `x (1).mp3`, `x (2).mp3`…
fn step_aside(want: &Path) -> PathBuf {
    if !want.exists() {
        return want.to_path_buf();
    }
    let stem = want
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "audio".to_string());
    for n in 1..1000 {
        let candidate = want.with_file_name(format!("{stem} ({n}).mp3"));
        if !candidate.exists() {
            return candidate;
        }
    }
    want.to_path_buf()
}

/// A half-written MP3 never takes the place of a good one: ffmpeg writes a
/// `part` file beside the target and it is renamed over it only once ffmpeg has
/// finished.
fn part_path(out: &Path) -> PathBuf {
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "audio.mp3".to_string());
    out.with_file_name(format!(".{name}.part-{}", std::process::id()))
}

/// The arguments that turn `src` into an MP3 at `out`.
///
/// `-nostdin` keeps ffmpeg from reading the window's own input; `-vn` drops a
/// cover picture or a video track (an m4b audiobook usually carries one); the
/// metadata is copied over and the ID3 tag is written as 2.3, which every player
/// reads.
pub fn convert_args(src: &Path, out: &Path, bitrate: u32) -> Vec<String> {
    let rate = bitrate.clamp(MIN_BITRATE, MAX_BITRATE);
    vec![
        "-v".to_string(),
        "error".to_string(),
        "-nostdin".to_string(),
        "-y".to_string(),
        "-i".to_string(),
        src.to_string_lossy().to_string(),
        "-vn".to_string(),
        "-map_metadata".to_string(),
        "0".to_string(),
        "-c:a".to_string(),
        "libmp3lame".to_string(),
        "-b:a".to_string(),
        format!("{rate}k"),
        "-id3v2_version".to_string(),
        "3".to_string(),
        "-f".to_string(),
        "mp3".to_string(),
        out.to_string_lossy().to_string(),
    ]
}

/// Convert one file. The MP3 has to exist and hold something afterwards: an
/// exit 0 that wrote nothing is a failure, and ffmpeg's own first error line is
/// the sentence the person is shown.
pub fn convert_file(src: &Path, out: &Path, bitrate: u32) -> Result<(), String> {
    let Some(exe) = ffmpeg() else {
        return Err("ffmpeg was not found, so nothing can be converted here.".into());
    };
    let part = part_path(out);
    let result = Command::new(exe)
        .args(convert_args(src, &part, bitrate))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    let output = match result {
        Ok(o) => o,
        Err(e) => {
            let _ = fs::remove_file(&part);
            return Err(format!("ffmpeg could not be started: {e}"));
        }
    };
    if !output.status.success() {
        let _ = fs::remove_file(&part);
        let why = String::from_utf8_lossy(&output.stderr)
            .lines()
            .map(|l| l.trim())
            .find(|l| !l.is_empty())
            .unwrap_or("ffmpeg gave no reason")
            .to_string();
        return Err(why);
    }
    let bytes = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if bytes == 0 {
        let _ = fs::remove_file(&part);
        return Err("ffmpeg wrote an empty file.".into());
    }
    fs::rename(&part, out).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("The MP3 was made but could not be put in place: {e}")
    })
}

/// One file in the window: where it is, how big it is, and — when it cannot be
/// converted — the sentence saying why.
pub struct Item {
    pub src: PathBuf,
    pub bytes: Option<u64>,
    pub note: Option<String>,
}

impl Item {
    fn read(src: PathBuf) -> Self {
        if !src.is_file() {
            return Self {
                src,
                bytes: None,
                note: Some("This is not a file.".into()),
            };
        }
        let ext = extension(&src);
        if !supported(&src) {
            let note = if ext.is_empty() {
                "This file has no extension, so its format is unknown.".to_string()
            } else if ext == "mp3" {
                "This is already an MP3.".to_string()
            } else if matches!(ext.as_str(), "mp4" | "mkv" | "mov" | "webm" | "avi") {
                format!("{ext} is a video container, so its sound is not extracted here.")
            } else {
                format!("{} files are not read here — m4a, m4b, aac, wav, FLAC, Ogg, Opus and WMA are.", ext.to_uppercase())
            };
            return Self {
                src,
                bytes: None,
                note: Some(note),
            };
        }
        let bytes = fs::metadata(&src).ok().map(|m| m.len());
        Self {
            src,
            bytes,
            note: None,
        }
    }

    pub fn name(&self) -> String {
        self.src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| self.src.display().to_string())
    }
}

/// What one run will do to one file, decided when the button is pressed.
pub struct Plan {
    pub src: PathBuf,
    pub out: PathBuf,
}

/// A finished run: the MP3s written, the files that failed, and why.
pub struct Outcome {
    pub written: Vec<PathBuf>,
    pub failures: Vec<(PathBuf, String)>,
    pub total: usize,
}

impl Outcome {
    /// The sentence the toast shows afterwards.
    pub fn message(&self, bitrate: u32) -> String {
        let n = self.written.len();
        if n == 0 {
            let why = self
                .failures
                .first()
                .map(|(p, e)| {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    format!("{name}: {e}")
                })
                .unwrap_or_else(|| "nothing could be written".into());
            return format!("No file was converted — {why}");
        }
        if self.failures.is_empty() {
            if n == 1 {
                format!("Converted to MP3 at {bitrate} kbps.")
            } else {
                format!("{n} files converted to MP3 at {bitrate} kbps each.")
            }
        } else {
            format!(
                "{} of {} files converted to MP3; {} could not be.",
                n,
                self.total,
                self.failures.len()
            )
        }
    }
}

/// The work handed to a worker thread: one file after another, so a folder of
/// thirty tracks does not start thirty ffmpeg processes at once.
pub struct Work {
    pub total: usize,
    pub done: usize,
    pub written: Vec<PathBuf>,
    pub failures: Vec<(PathBuf, String)>,
    pub finished: bool,
    rx: Receiver<(PathBuf, Result<PathBuf, String>)>,
}

/// The *Convert to MP3* window's state.
pub struct Convert {
    pub items: Vec<Item>,
    pub bitrate: u32,
    pub error: Option<String>,
    pub work: Option<Work>,
    /// The bitrate the run was started with, for the sentence afterwards.
    pub last_bitrate: u32,
}

impl Convert {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        let items: Vec<Item> = paths.into_iter().map(Item::read).collect();
        Self {
            items,
            bitrate: DEFAULT_BITRATE,
            error: None,
            work: None,
            last_bitrate: DEFAULT_BITRATE,
        }
    }

    /// The files that can be converted.
    pub fn ready(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.note.is_none())
    }

    pub fn running(&self) -> bool {
        self.work.as_ref().map(|w| !w.finished).unwrap_or(false)
    }

    /// Every file the button will write, with its name.
    pub fn plan(&self) -> Result<Vec<Plan>, String> {
        if ffmpeg().is_none() {
            return Err("ffmpeg was not found, so nothing can be converted here.".into());
        }
        let mut out = Vec::new();
        for item in self.ready() {
            out.push(Plan {
                src: item.src.clone(),
                out: output_path(&item.src),
            });
        }
        if out.is_empty() {
            return Err("No file in this selection can be converted here.".into());
        }
        Ok(out)
    }

    pub fn begin(&mut self) -> bool {
        if self.running() {
            return false;
        }
        self.error = None;
        let plans = match self.plan() {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(e);
                return false;
            }
        };
        self.last_bitrate = self.bitrate;
        let total = plans.len();
        let bitrate = self.bitrate;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for plan in plans {
                let result = convert_file(&plan.src, &plan.out, bitrate);
                if tx.send((plan.src.clone(), result.map(|_| plan.out.clone()))).is_err() {
                    return;
                }
            }
        });
        self.work = Some(Work {
            total,
            done: 0,
            written: Vec::new(),
            failures: Vec::new(),
            finished: false,
            rx,
        });
        true
    }

    /// Take what the worker thread has sent since the last frame. `Some` once
    /// every file has been through it.
    pub fn poll(&mut self) -> Option<Outcome> {
        let work = self.work.as_mut()?;
        loop {
            match work.rx.try_recv() {
                Ok((src, result)) => {
                    work.done += 1;
                    match result {
                        Ok(path) => work.written.push(path),
                        Err(e) => work.failures.push((src, e)),
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    work.done = work.total;
                    break;
                }
            }
        }
        if work.done >= work.total && !work.finished {
            work.finished = true;
        }
        if work.finished {
            Some(Outcome {
                written: work.written.clone(),
                failures: work.failures.clone(),
                total: work.total,
            })
        } else {
            None
        }
    }
}
