//! Added feature, asked for: *Rotate Image (CW)* and *Rotate Image (CCW)* —
//! the marked pictures turned a quarter turn clockwise, or the other way, and
//! written to a new file beside each source.
//!
//! The person's words: "I'd like a clockwise rotate tool and an anti-clockwise
//! tool for images".
//!
//! Nothing here is copied from Dolphin: the original has no rotate action (see
//! MECHANICS.md — the same `strings` probe that found no *Resize* or *Join* row
//! has no *Rotate* one either). What is taken from the window is the
//! surroundings of the row: the formats *Resize Image* already reads and writes
//! (`imageresize::SUPPORTED`), the same Exif-upright reading, the same writer
//! (`imageresize::write_picture`) and the same "step aside rather than
//! overwrite" naming.
//!
//! The rules, stated plainly, because each one is a decision:
//!
//! * **One quarter turn, not a free angle.** Both rows turn the picture a
//!   right angle the way the person asked, so no pixels are invented: a 90°
//!   rotation on a grid is an exact remapping, and a lossless turn of a JPEG's
//!   pixels is possible even though the file itself is re-encoded.
//! * **The two directions name their copies differently** (`-rotated-cw`,
//!   `-rotated-ccw`), so turning a picture both ways in one folder does not make
//!   the second copy fight the first over a `(1)` slot.
//! * **The copy keeps the picture's own format** — `a.jpg` turned is a JPEG
//!   named `a-rotated-cw.jpg`, written at the same quality *Resize Image* uses.
//! * **The Exif note is applied before the turn and not carried into the copy**:
//!   a sideways phone photograph is turned upright first, so what the copy shows
//!   is what the viewer showed plus a quarter turn — never a double turn.
//! * **The whole selection is turned in one go**, one file per picture, and the
//!   run reports how many were written and how many could not be — the same
//!   shape as *Convert to MP3*, because a turn has nothing to ask about.

use std::path::{Path, PathBuf};

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader};

/// The word added to a picture's name when it is turned clockwise.
pub const SUFFIX_CW: &str = "-rotated-cw";

/// The word added when it is turned anti-clockwise, so the two directions never
/// collide in one folder.
pub const SUFFIX_CCW: &str = "-rotated-ccw";

/// Which way the quarter turn goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// Clockwise: what was along the top edge runs down the right side.
    Clockwise,
    /// Anti-clockwise: what was along the top edge runs down the left side.
    AntiClockwise,
}

impl Turn {
    /// The word the copy's name carries.
    pub fn suffix(self) -> &'static str {
        match self {
            Turn::Clockwise => SUFFIX_CW,
            Turn::AntiClockwise => SUFFIX_CCW,
        }
    }

    /// What the rows are called in the menus — the same `(H)` / `(V)` shape the
    /// join rows use, so the two variants of one tool read as one pair.
    pub fn label(self) -> &'static str {
        match self {
            Turn::Clockwise => "Rotate Image (CW)",
            Turn::AntiClockwise => "Rotate Image (CCW)",
        }
    }

    /// How the turn is described in a sentence.
    pub fn phrase(self) -> &'static str {
        match self {
            Turn::Clockwise => "a quarter turn clockwise",
            Turn::AntiClockwise => "a quarter turn anti-clockwise",
        }
    }

    /// The turn itself. The `image` crate's `rotate90` runs the top edge to the
    /// right, which is clockwise, and `rotate270` does the opposite.
    pub fn apply(self, img: &DynamicImage) -> DynamicImage {
        match self {
            Turn::Clockwise => img.rotate90(),
            Turn::AntiClockwise => img.rotate270(),
        }
    }
}

/// Whether this window can read a picture with that extension. The same list
/// *Resize Image* uses, so a file either tool accepts is accepted by both.
pub fn supported(path: &Path) -> bool {
    crate::imageresize::supported(path)
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

/// `photo-rotated-cw.jpg` beside the original; a name already taken steps aside
/// to `photo-rotated-cw (1).jpg` rather than overwrite anything.
pub fn output_path(src: &Path, turn: Turn) -> PathBuf {
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "picture".to_string());
    let ext = src
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_else(|| "png".to_string());
    let want = src.with_file_name(format!("{stem}{}.{ext}", turn.suffix()));
    crate::imageresize::step_aside(&want)
}

/// Decode `src` upright, turn it a quarter turn and write the result to `out`.
pub fn rotate_file(src: &Path, turn: Turn, out: &Path, quality: u8) -> Result<(), String> {
    let reader = ImageReader::open(src).map_err(|e| format!("The picture could not be opened: {e}"))?;
    let reader = reader
        .with_guessed_format()
        .map_err(|e| format!("The picture could not be read: {e}"))?;
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("The picture could not be read: {e}"))?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder)
        .map_err(|e| format!("The picture could not be decoded: {e}"))?;
    // A phone photograph is stored sideways with a note saying how to turn it;
    // turning it upright here means the copy is the picture as it was seen, plus
    // one quarter turn — never the note applied on top of the turn.
    img.apply_orientation(orientation);
    let turned = turn.apply(&img);
    crate::imageresize::write_picture(&turned, out, quality)
}

/// What one run did: the pictures written, the ones that failed and why, and how
/// many were asked for.
pub struct Outcome {
    pub written: Vec<PathBuf>,
    pub failures: Vec<(PathBuf, String)>,
    pub total: usize,
}

impl Outcome {
    /// The sentence the toast shows afterwards.
    pub fn message(&self, turn: Turn) -> String {
        let n = self.written.len();
        if n == 0 {
            let why = self
                .failures
                .first()
                .map(|(p, e)| format!("{}: {e}", name(p)))
                .unwrap_or_else(|| "nothing could be written".into());
            return format!("No picture was turned — {why}");
        }
        if self.failures.is_empty() {
            if n == 1 {
                format!("Picture turned {}.", turn.phrase())
            } else {
                format!("{n} pictures turned {}.", turn.phrase())
            }
        } else {
            format!(
                "{} of {} pictures turned {}; {} could not be.",
                n,
                self.total,
                turn.phrase(),
                self.failures.len()
            )
        }
    }
}

/// Turn every picture in `paths`, one after another, and report what happened.
/// Nothing is asked about, so this runs where it is called.
pub fn rotate_all(paths: &[PathBuf], turn: Turn) -> Outcome {
    let mut out = Outcome {
        written: Vec::new(),
        failures: Vec::new(),
        total: paths.len(),
    };
    for src in paths {
        if !src.is_file() {
            out.failures.push((src.clone(), "This is not a file.".into()));
            continue;
        }
        if !supported(src) {
            let ext = crate::imageresize::extension(src).to_uppercase();
            let why = if ext.is_empty() {
                "This file has no picture extension, so its format is unknown.".to_string()
            } else {
                format!("{ext} pictures are not turned here — PNG, JPEG, WebP, BMP and TIFF are.")
            };
            out.failures.push((src.clone(), why));
            continue;
        }
        let dest = output_path(src, turn);
        match rotate_file(src, turn, &dest, crate::imageresize::DEFAULT_QUALITY) {
            Ok(()) => out.written.push(dest),
            Err(e) => out.failures.push((src.clone(), e)),
        }
    }
    out
}
