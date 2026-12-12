//! Added feature, asked for: *Join Images* — the marked pictures put together
//! in one new file beside the first picture, either **horizontally** (*Join
//! Images (H)*, left to right) or **vertically** (*Join Images (V)*, one above
//! the other).
//!
//! The person's words: "Join image - based on selected images join them together
//! horizontally and save as a new file in the same folder", and then: "add a
//! second version for vertical joins".
//!
//! Nothing here is copied from Dolphin: the original has no join action at all
//! (see MECHANICS.md — the same `strings` probe that found no *Resize Image* has
//! no *Join* row either). What is taken from the window is the surroundings of
//! the row: the selection, the formats *Resize Image* already reads and writes,
//! and the same "step aside rather than overwrite" naming.
//!
//! The rules, stated plainly, because each one is a decision:
//!
//! * **The selection's own order is the order across the picture.** The marks
//!   live in a `BTreeSet` of the view's own row indices, so `selected_paths`
//!   answers in the order the rows are drawn — left to right in the icon grid,
//!   top to bottom in a list. Sorting by name would be a second opinion nobody
//!   asked for.
//! * **The pictures are scaled to one another before they are put together.**
//!   Across the join they are made to match: (H) every picture is scaled so its
//!   height is the tallest picture's height, (V) every picture is scaled so its
//!   width is the widest picture's width, both keeping the picture's own aspect
//!   ratio. So a row of pictures is one clean band with no letterboxing, and a
//!   little photograph beside a big one is brought up to meet it instead of
//!   sitting in a white trough. The canvas is then the scaled widths (or
//!   heights) added up by the common other side.
//! * **The gaps are white**, not transparent and not black: the result is
//!   readable in any viewer, and a JPEG (which has no alpha) would flatten
//!   transparency to whatever the encoder chose instead of what this window
//!   chose. What is left white is the sub-pixel rounding either side of a
//!   centred piece when a scaled width lands on a fraction.
//! * **The copy keeps the first picture's format** — `a.png` and `b.jpg` joined
//!   make a PNG, because the name is `a-joined.png`; a name already taken steps
//!   aside to `a-joined (1).png`. The two directions name their copies
//!   differently (`-joined` and `-joined-v`), so a row of pictures and a stack
//!   of the same ones can sit in one folder without either stepping aside.

use std::path::{Path, PathBuf};

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgba, RgbaImage};

/// The fewest pictures a join can be made of: one picture has nothing to be
/// joined to.
pub const MIN_PICTURES: usize = 2;

/// The word added to the first picture's name for a horizontal join.
pub const SUFFIX: &str = "-joined";

/// The word added for a vertical join, so the two directions never collide in
/// one folder.
pub const SUFFIX_VERTICAL: &str = "-joined-v";

/// Which way the pictures are put together.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Left to right: the widths added up, as tall as the tallest.
    Horizontal,
    /// One above the other: the heights added up, as wide as the widest.
    Vertical,
}

impl Direction {
    /// The word the copy's name carries.
    pub fn suffix(self) -> &'static str {
        match self {
            Direction::Horizontal => SUFFIX,
            Direction::Vertical => SUFFIX_VERTICAL,
        }
    }

    /// What the rows are called in the menus.
    pub fn label(self) -> &'static str {
        match self {
            Direction::Horizontal => "Join Images (H)",
            Direction::Vertical => "Join Images (V)",
        }
    }

    /// How the join is described in a sentence: "side by side" / "one above the
    /// other".
    pub fn phrase(self) -> &'static str {
        match self {
            Direction::Horizontal => "side by side",
            Direction::Vertical => "one above the other",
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

/// Decode a picture with its Exif note applied, so a sideways phone photograph
/// goes in upright — the same reading `imageresize::resize_file` makes.
fn read_upright(src: &Path) -> Result<DynamicImage, String> {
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
    img.apply_orientation(orientation);
    Ok(img)
}

/// One picture's place on the joined canvas.
pub struct Piece {
    pub src: PathBuf,
    /// The picture's own size, upright.
    pub from: (u32, u32),
    /// The size it is drawn at on the canvas: its height scaled to the tallest
    /// (horizontal) or its width scaled to the widest (vertical), the other
    /// side following the picture's own aspect ratio.
    pub to: (u32, u32),
    /// Its top-left corner on the canvas.
    pub at: (u32, u32),
}

impl Piece {
    /// Whether this piece has to be resampled on the way in.
    pub fn scaled(&self) -> bool {
        self.to != self.from
    }
}

/// The length of the side the other one follows, kept in proportion: `along`
/// is the picture's own reading on the axis that runs along the join, `across`
/// its reading on the axis the join matches, and `target` the length that axis
/// is being brought to. Rounded, never below one pixel.
fn keep_ratio(along: u32, across: u32, target: u32) -> u32 {
    if across == 0 {
        return 1;
    }
    let scaled = along as f64 * target as f64 / across as f64;
    (scaled.round() as u32).max(1)
}

/// The width a piece is drawn at, given the direction it is being joined in.
fn drawn_size(from: (u32, u32), dir: Direction, across: u32) -> (u32, u32) {
    match dir {
        Direction::Horizontal => (keep_ratio(from.0, from.1, across), across),
        Direction::Vertical => (across, keep_ratio(from.1, from.0, across)),
    }
}

/// What one join will make, decided before a single pixel is read.
pub struct Plan {
    pub pieces: Vec<Piece>,
    /// The joined picture's size: the widths added up, the tallest height.
    pub size: (u32, u32),
    pub out: PathBuf,
}

/// `<first stem>-joined.<first extension>` (or `-joined-v` for a vertical join)
/// beside the first picture, stepping aside rather than overwriting anything.
pub fn output_path(first: &Path, dir: Direction) -> PathBuf {
    let stem = first
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "picture".to_string());
    let ext = first
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_else(|| "png".to_string());
    let want = first.with_file_name(format!("{stem}{}.{ext}", dir.suffix()));
    crate::imageresize::step_aside(&want)
}

/// Work out the canvas and the name without decoding any picture.
pub fn plan(paths: &[PathBuf], dir: Direction) -> Result<Plan, String> {
    if paths.len() < MIN_PICTURES {
        return Err(format!("Mark at least {MIN_PICTURES} pictures to join them."));
    }
    // First the pictures' own sizes: the longest reading across the join is the
    // length every other picture is brought to.
    let mut own: Vec<(PathBuf, (u32, u32))> = Vec::with_capacity(paths.len());
    let mut across: u32 = 0;
    for src in paths {
        if !src.is_file() {
            return Err(format!("{} is not a file.", name(src)));
        }
        if !supported(src) {
            return Err(format!(
                "{} is not a picture this window can join — PNG, JPEG, WebP, BMP and TIFF are.",
                name(src)
            ));
        }
        let (w, h) = crate::imageresize::probe(src).map_err(|e| format!("{}: {e}", name(src)))?;
        across = across.max(match dir {
            Direction::Horizontal => h,
            Direction::Vertical => w,
        });
        own.push((src.clone(), (w, h)));
    }
    // Then each picture's place: scaled across the join to that length, added up
    // along it.
    let mut pieces = Vec::with_capacity(own.len());
    let mut along: u64 = 0;
    for (src, from) in own {
        let to = drawn_size(from, dir, across);
        let at = match dir {
            Direction::Horizontal => (along as u32, 0),
            Direction::Vertical => (0, along as u32),
        };
        pieces.push(Piece {
            src,
            from,
            to,
            at,
        });
        along += match dir {
            Direction::Horizontal => to.0 as u64,
            Direction::Vertical => to.1 as u64,
        };
    }
    let (width, height) = match dir {
        Direction::Horizontal => (along, across as u64),
        Direction::Vertical => (across as u64, along),
    };
    // The same ceiling *Resize Image* enforces: past it the canvas would fail on
    // memory rather than be joined.
    let ceiling = crate::imageresize::MAX_MP * crate::imageresize::PIXELS_PER_MP;
    if (width as f64) * (height as f64) > ceiling {
        return Err(format!(
            "The joined picture would be larger than {} MP.",
            crate::imageresize::format_mp(crate::imageresize::MAX_MP)
        ));
    }
    if width == 0 || height == 0 {
        return Err("The joined picture came out as nothing.".into());
    }
    // Centred across the join: down the canvas for a horizontal join, across
    // it for a vertical one. Every picture is drawn at the canvas's own length
    // there, so this is zero unless a drawing is a pixel short.
    for piece in pieces.iter_mut() {
        match dir {
            Direction::Horizontal => piece.at.1 = (height as u32).saturating_sub(piece.to.1) / 2,
            Direction::Vertical => piece.at.0 = (width as u32).saturating_sub(piece.to.0) / 2,
        }
    }
    Ok(Plan {
        pieces,
        size: (width as u32, height as u32),
        out: output_path(&paths[0], dir),
    })
}

/// Decode every picture, scale it across the join to the height (or width) the
/// plan asked for, lay them side by side (or one above the other) on one canvas
/// and write it out. Answers the file's real path.
pub fn join(paths: &[PathBuf], dir: Direction) -> Result<PathBuf, String> {
    let plan = plan(paths, dir)?;
    let mut canvas = RgbaImage::from_pixel(plan.size.0, plan.size.1, Rgba([255, 255, 255, 255]));
    for piece in &plan.pieces {
        let img = read_upright(&piece.src)?;
        let rgba = img.to_rgba8();
        // The plan's size was read from the header a moment ago; a file that
        // changed in between would be scaled from the wrong shape, so it is
        // refused rather than smeared across its neighbour.
        if (rgba.width(), rgba.height()) != piece.from {
            return Err(format!(
                "{} changed size while it was being joined.",
                name(&piece.src)
            ));
        }
        // The common length across the join is fixed by the plan; the side along
        // it is the picture's own aspect ratio, so nothing is squashed. Catmull-
        // Rom is the middle ground: no Lanczos ringing on a photograph brought
        // up to a bigger one, and no blocky edges on one brought down.
        let drawn = if piece.scaled() {
            image::imageops::resize(
                &rgba,
                piece.to.0,
                piece.to.1,
                image::imageops::FilterType::CatmullRom,
            )
        } else {
            rgba
        };
        image::imageops::overlay(&mut canvas, &drawn, piece.at.0 as i64, piece.at.1 as i64);
    }
    crate::imageresize::write_picture(
        &DynamicImage::ImageRgba8(canvas),
        &plan.out,
        crate::imageresize::DEFAULT_QUALITY,
    )?;
    Ok(plan.out)
}
