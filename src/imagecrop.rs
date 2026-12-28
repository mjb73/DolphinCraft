//! Added feature, asked for: *Crop Image* — the marked pictures cropped to a
//! frame drawn on the picture, each into a new file beside itself.
//!
//! The person's words: "I'd like another tool in the list that will help me
//! crop images before I join them. This should be similar to the feature in the
//! app image processor (rust)".
//!
//! That feature is a picture under a crop frame that can be dragged with the
//! mouse: handles on the corners and the edges, a ratio lock over the frame, and
//! a number line saying what survives. This is the same thing, sized for one
//! picture at a time.
//!
//! The rules, stated plainly, because each one is a decision:
//!
//! * **The frame is in the picture's own pixels, upright.** A phone photograph
//!   is stored sideways with a note saying how to turn it; the Exif note is
//!   applied before the crop, as *Resize Image* and *Rotate Image* do, so the
//!   frame drawn on screen is the frame that is cut out.
//! * **A picture with flat borders opens on its content.** A letterboxed picture
//!   — a screenshot with black bars, a video still with a pillarbox — is the
//!   reason the crop tool was asked for, so the frame starts on the box
//!   `detect_borders` measures: whole rows and columns at the edge that are all
//!   one flat colour (near black or near white) are dropped. `Reset` puts the
//!   frame back on the whole picture; nothing is trimmed that the person did not
//!   see the box for.
//! * **The copy keeps the picture's own format** and its name gains `-cropped`,
//!   stepping aside to `photo-cropped (1).jpg` rather than overwriting.
//! * **The frame can never leave the picture**, and never comes out thinner than
//!   [`MIN_SIDE`] pixels on either side.
//! * **The ratio lock keeps the frame's shape while it is dragged**, and a lock
//!   chosen after the frame was drawn pulls the frame into that shape about its
//!   own centre.
//! * **The marked pictures are cropped one at a time**: the frame means one
//!   picture, so the window shows the first and steps to the next with the
//!   arrows, each keeping its own frame.

use std::path::{Path, PathBuf};

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};

/// The word added to a picture's name when it is cropped, so the copy never
/// takes the name of the original and two crops can sit in one folder.
pub const SUFFIX: &str = "-cropped";

/// The thinnest the frame may be made, in the picture's own pixels. Below this a
/// crop stops being a picture.
pub const MIN_SIDE: u32 = 8;

/// How far off a flat colour a border pixel may be and still count as border.
/// A JPEG's black bar is not quite 0 — it carries a few levels of noise — while a
/// photograph's dark studio background still has a subject in it, so this is a
/// ceiling on the *brightest* pixel of an edge row, not an average.
pub const FLAT_TOLERANCE: u8 = 24;

/// The longest side the on-screen copy of the picture is decoded to. The frame
/// is in source pixels; this only decides how sharp the canvas is.
pub const VIEW_EDGE: u32 = 1400;

/// One shape the frame can be locked to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ratio {
    /// Any shape: the frame follows the pointer.
    Free,
    /// The picture's own shape, so the crop cannot change it.
    Original,
    /// A fixed width ÷ height.
    Fixed(f64),
}

impl Ratio {
    /// The shape this lock asks for, given the picture's own.
    pub fn value(self, own: f64) -> Option<f64> {
        match self {
            Ratio::Free => None,
            Ratio::Original => Some(own),
            Ratio::Fixed(r) => Some(r),
        }
    }
}

/// The ratio locks the window offers, in the order it draws them.
pub const RATIOS: [(&str, Ratio); 6] = [
    ("Free", Ratio::Free),
    ("Original", Ratio::Original),
    ("1:1", Ratio::Fixed(1.0)),
    ("4:3", Ratio::Fixed(4.0 / 3.0)),
    ("3:2", Ratio::Fixed(3.0 / 2.0)),
    ("16:9", Ratio::Fixed(16.0 / 9.0)),
];

/// Read a shape typed as a ratio: `9:16`, `9/16`, or a decimal like `0.5625`.
/// Both sides have to be greater than zero; a ratio is width ÷ height, so `9:16`
/// is the tall shape and `16:9` the wide one — the same reading the Image
/// Processor's ratio field makes. `None` for anything else.
pub fn parse_ratio(text: &str) -> Option<f64> {
    let t = text.trim().replace(' ', "");
    if t.is_empty() {
        return None;
    }
    let value = if let Some((a, b)) = t.split_once(':').or_else(|| t.split_once('/')) {
        let w: f64 = a.parse().ok()?;
        let h: f64 = b.parse().ok()?;
        if h <= 0.0 || w <= 0.0 {
            return None;
        }
        w / h
    } else {
        let v: f64 = t.parse().ok()?;
        if v <= 0.0 {
            return None;
        }
        v
    };
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    Some(value)
}

/// Whether this window can read a picture with that extension — the same list
/// *Resize Image* keeps.
pub fn supported(path: &Path) -> bool {
    crate::imageresize::supported(path)
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

/// The rectangle of the picture that survives, in the picture's own pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CropBox {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl CropBox {
    /// The whole picture.
    pub fn full(size: (u32, u32)) -> Self {
        Self {
            x: 0,
            y: 0,
            w: size.0.max(1),
            h: size.1.max(1),
        }
    }

    /// Whether this is the whole picture, which is the one crop that changes
    /// nothing.
    pub fn is_full(&self, size: (u32, u32)) -> bool {
        *self == Self::full(size)
    }

    pub fn shape(&self) -> f64 {
        self.w as f64 / self.h.max(1) as f64
    }

    pub fn megapixels(&self) -> f64 {
        (self.w as f64 * self.h as f64) / crate::imageresize::PIXELS_PER_MP
    }
}

/// Keep the frame inside the picture and no thinner than [`MIN_SIDE`]. A frame
/// that cannot be kept inside (the picture itself is thinner than the floor)
/// comes back as the whole picture rather than an error.
pub fn clamp(mut b: CropBox, size: (u32, u32)) -> CropBox {
    let (sw, sh) = (size.0.max(1), size.1.max(1));
    let min_w = MIN_SIDE.min(sw);
    let min_h = MIN_SIDE.min(sh);
    b.w = b.w.clamp(min_w, sw);
    b.h = b.h.clamp(min_h, sh);
    b.x = b.x.min(sw - b.w);
    b.y = b.y.min(sh - b.h);
    b
}

/// Give the frame the shape the lock asks for, keeping its top-left corner where
/// it is and the picture in one piece. `own` is the picture's own shape, for
/// [`Ratio::Original`].
pub fn lock_shape(b: CropBox, size: (u32, u32), lock: Ratio, own: f64) -> CropBox {
    let Some(r) = lock.value(own) else {
        return clamp(b, size);
    };
    if r <= 0.0 {
        return clamp(b, size);
    }
    let (sw, sh) = (size.0.max(1) as f64, size.1.max(1) as f64);
    // From the width first; when that is too tall for the picture, come back
    // from the height instead, so the frame ends up at the shape asked for.
    let mut w = b.w as f64;
    let mut h = (w / r).round().max(1.0);
    if h > sh {
        h = sh;
        w = (h * r).round().max(1.0);
    }
    if w > sw {
        w = sw;
        h = (w / r).round().max(1.0);
    }
    clamp(
        CropBox {
            x: b.x,
            y: b.y,
            w: (w.round() as u32).max(1),
            h: (h.round() as u32).max(1),
        },
        size,
    )
}

/// Pull the frame into the shape the lock asks for about its own centre: called
/// when the lock changes, so a frame drawn by hand takes the new shape where it
/// stands.
pub fn refit_shape(b: CropBox, size: (u32, u32), lock: Ratio, own: f64) -> CropBox {
    let Some(r) = lock.value(own) else {
        return clamp(b, size);
    };
    if r <= 0.0 {
        return clamp(b, size);
    }
    let cx = b.x as f64 + b.w as f64 * 0.5;
    let cy = b.y as f64 + b.h as f64 * 0.5;
    let (sw, sh) = (size.0.max(1) as f64, size.1.max(1) as f64);
    // The largest frame of this shape that still fits the picture, capped at
    // what the frame is now along whichever side binds.
    let mut w = b.w as f64;
    let mut h = w / r;
    if h > sh {
        h = sh;
        w = h * r;
    }
    if w > sw {
        w = sw;
        h = w / r;
    }
    if h > b.h as f64 && b.h > 0 {
        h = b.h as f64;
        w = h * r;
    }
    let x = (cx - w * 0.5).round().max(0.0);
    let y = (cy - h * 0.5).round().max(0.0);
    clamp(
        CropBox {
            x: x as u32,
            y: y as u32,
            w: w.round().max(1.0) as u32,
            h: h.round().max(1.0) as u32,
        },
        size,
    )
}

/// Whether a pixel is a border pixel: as dark as black or as bright as white, to
/// within [`FLAT_TOLERANCE`] on its brightest (or darkest) channel. The channels
/// are not compared with each other — a JPEG's edge rows carry a few levels of
/// colour noise on a bar that is black to the eye, and that is exactly the row
/// the trim has to get past.
fn flat_px(p: &[u8]) -> Option<u8> {
    let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
    let lo = r.min(g).min(b);
    let hi = r.max(g).max(b);
    if hi <= FLAT_TOLERANCE as i32 {
        Some(0)
    } else if lo >= (255 - FLAT_TOLERANCE) as i32 {
        Some(1)
    } else {
        None
    }
}

/// Whether the whole of a row is one flat colour, and which.
fn flat_row(img: &RgbaImage, y: u32, step: u32) -> bool {
    let mut kind: Option<u8> = None;
    let mut x = 0;
    while x < img.width() {
        match flat_px(&img.get_pixel(x, y).0) {
            Some(k) => {
                if *kind.get_or_insert(k) != k {
                    return false;
                }
            }
            None => return false,
        }
        x += step;
    }
    kind.is_some()
}

/// Whether the whole of a column is one flat colour.
fn flat_col(img: &RgbaImage, x: u32, step: u32) -> bool {
    let mut kind: Option<u8> = None;
    let mut y = 0;
    while y < img.height() {
        match flat_px(&img.get_pixel(x, y).0) {
            Some(k) => {
                if *kind.get_or_insert(k) != k {
                    return false;
                }
            }
            None => return false,
        }
        y += step;
    }
    kind.is_some()
}

/// The box inside the flat borders of a picture: whole rows and columns at each
/// edge that are all one flat colour are dropped. `None` when there is nothing to
/// drop, or when what is left would be thinner than [`MIN_SIDE`].
///
/// The rows and columns are sampled every few pixels rather than read whole — a
/// border row is at least a few hundred pixels wide and one every twelfth still
/// says whether it is flat, at a cost a 24-megapixel photograph can pay on the
/// drawing thread.
pub fn detect_borders(img: &RgbaImage) -> Option<CropBox> {
    let (w, h) = (img.width(), img.height());
    if w < MIN_SIDE * 2 || h < MIN_SIDE * 2 {
        return None;
    }
    let step = (w / 96).max(1);
    let step_y = (h / 96).max(1);
    let mut top = 0;
    while top < h && flat_row(img, top, step) {
        top += 1;
    }
    let mut bottom = h;
    while bottom > top && flat_row(img, bottom - 1, step) {
        bottom -= 1;
    }
    let mut left = 0;
    while left < w && flat_col(img, left, step_y) {
        left += 1;
    }
    let mut right = w;
    while right > left && flat_col(img, right - 1, step_y) {
        right -= 1;
    }
    let box_ = CropBox {
        x: left,
        y: top,
        w: right.saturating_sub(left),
        h: bottom.saturating_sub(top),
    };
    if box_.w < MIN_SIDE || box_.h < MIN_SIDE {
        return None;
    }
    if box_.is_full((w, h)) {
        None
    } else {
        Some(box_)
    }
}

/// Decode a picture with its Exif note applied, so a sideways phone photograph
/// arrives upright — the same reading the other picture tools make.
pub fn read_upright(src: &Path) -> Result<DynamicImage, String> {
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

/// `<first stem>-cropped.<ext>` beside the picture, stepping aside rather than
/// overwriting anything.
pub fn output_path(src: &Path) -> PathBuf {
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "picture".to_string());
    let ext = src
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_else(|| "png".to_string());
    let want = src.with_file_name(format!("{stem}{SUFFIX}.{ext}"));
    crate::imageresize::step_aside(&want)
}

/// Crop `img` to `b` (already clamped to the picture).
pub fn crop_image(img: &DynamicImage, b: CropBox) -> Result<DynamicImage, String> {
    let (w, h) = (img.width(), img.height());
    if b.x >= w || b.y >= h || b.x + b.w > w || b.y + b.h > h || b.w == 0 || b.h == 0 {
        return Err("The frame lies outside the picture.".into());
    }
    Ok(img.crop_imm(b.x, b.y, b.w, b.h))
}

/// Decode `src` upright, cut the frame out and write it to `out`.
pub fn crop_file(src: &Path, b: CropBox, out: &Path, quality: u8) -> Result<(), String> {
    let img = read_upright(src)?;
    let cut = crop_image(&img, b)?;
    crate::imageresize::write_picture(&cut, out, quality)
}

// ---------------------------------------------------------------------------
// The frame on the screen
// ---------------------------------------------------------------------------

/// Where the picture is drawn inside the canvas: the largest copy of it that
/// fits, centred. Pure geometry, so the mapping between screen and picture
/// pixels can be checked without a window.
pub fn fit_rect(canvas: egui::Rect, size: (u32, u32)) -> egui::Rect {
    let (sw, sh) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let scale = (canvas.width() / sw).min(canvas.height() / sh).max(0.0001);
    let (w, h) = (sw * scale, sh * scale);
    egui::Rect::from_min_size(
        egui::pos2(
            canvas.center().x - w * 0.5,
            canvas.center().y - h * 0.5,
        ),
        egui::vec2(w, h),
    )
}

/// Screen pixels per picture pixel, for a picture drawn in `disp`.
pub fn scale_of(disp: egui::Rect, size: (u32, u32)) -> f32 {
    disp.width() / size.0.max(1) as f32
}

/// The frame in screen coordinates.
pub fn frame_rect(disp: egui::Rect, size: (u32, u32), b: CropBox) -> egui::Rect {
    let s = scale_of(disp, size);
    egui::Rect::from_min_size(
        egui::pos2(disp.min.x + b.x as f32 * s, disp.min.y + b.y as f32 * s),
        egui::vec2(b.w as f32 * s, b.h as f32 * s),
    )
}

/// Which part of the frame a press grabs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Grab {
    Move,
    North,
    South,
    East,
    West,
    NorthWest,
    NorthEast,
    SouthWest,
    SouthEast,
}

/// How close to a handle a press has to be to take it, in screen pixels.
pub const HANDLE_GRAB: f32 = 11.0;

/// Which part of the frame the pointer is on: a corner or an edge within
/// [`HANDLE_GRAB`], else the inside for a move, else nothing.
pub fn grab_at(frame: egui::Rect, pointer: egui::Pos2) -> Option<Grab> {
    let near = |a: f32, b: f32| (a - b).abs() <= HANDLE_GRAB;
    if !frame.expand(HANDLE_GRAB).contains(pointer) {
        return None;
    }
    let left = near(pointer.x, frame.left());
    let right = near(pointer.x, frame.right());
    let top = near(pointer.y, frame.top());
    let bottom = near(pointer.y, frame.bottom());
    let across = pointer.x >= frame.left() - HANDLE_GRAB && pointer.x <= frame.right() + HANDLE_GRAB;
    let down = pointer.y >= frame.top() - HANDLE_GRAB && pointer.y <= frame.bottom() + HANDLE_GRAB;
    match (left && down, right && down, top && across, bottom && across) {
        (true, _, true, _) => Some(Grab::NorthWest),
        (_, true, true, _) => Some(Grab::NorthEast),
        (true, _, _, true) => Some(Grab::SouthWest),
        (_, true, _, true) => Some(Grab::SouthEast),
        _ if left => Some(Grab::West),
        _ if right => Some(Grab::East),
        _ if top => Some(Grab::North),
        _ if bottom => Some(Grab::South),
        _ if frame.contains(pointer) => Some(Grab::Move),
        _ => None,
    }
}

/// The frame after dragging `grab` by `delta` screen pixels, at `scale` screen
/// pixels per picture pixel, clamped to the picture and locked to `lock`'s shape
/// when one is set.
pub fn drag_frame(
    b: CropBox,
    size: (u32, u32),
    grab: Grab,
    delta: egui::Vec2,
    scale: f32,
    lock: Ratio,
) -> CropBox {
    let s = scale.max(0.0001);
    let dx = (delta.x / s).round() as i32;
    let dy = (delta.y / s).round() as i32;
    let (sw, sh) = (size.0.max(1) as i32, size.1.max(1) as i32);
    let (mut x0, mut y0) = (b.x as i32, b.y as i32);
    let (mut x1, mut y1) = (b.x as i32 + b.w as i32, b.y as i32 + b.h as i32);
    match grab {
        Grab::Move => {
            x0 += dx;
            x1 += dx;
            y0 += dy;
            y1 += dy;
        }
        Grab::North | Grab::NorthWest | Grab::NorthEast => y0 += dy,
        Grab::South | Grab::SouthWest | Grab::SouthEast => y1 += dy,
        _ => {}
    }
    match grab {
        Grab::West | Grab::NorthWest | Grab::SouthWest => x0 += dx,
        Grab::East | Grab::NorthEast | Grab::SouthEast => x1 += dx,
        _ => {}
    }
    let min_w = (MIN_SIDE as i32).min(sw);
    let min_h = (MIN_SIDE as i32).min(sh);
    if grab == Grab::Move {
        let w = (x1 - x0).clamp(min_w, sw);
        let h = (y1 - y0).clamp(min_h, sh);
        let x = x0.clamp(0, sw - w);
        let y = y0.clamp(0, sh - h);
        return clamp(
            CropBox {
                x: x as u32,
                y: y as u32,
                w: w as u32,
                h: h as u32,
            },
            size,
        );
    }
    // Edges stay in the picture and do not cross each other.
    x0 = x0.clamp(0, sw - min_w);
    y0 = y0.clamp(0, sh - min_h);
    x1 = x1.clamp(x0 + min_w, sw);
    y1 = y1.clamp(y0 + min_h, sh);
    let out = CropBox {
        x: x0 as u32,
        y: y0 as u32,
        w: (x1 - x0) as u32,
        h: (y1 - y0) as u32,
    };
    // The shape lock keeps the frame's top-left where the drag put it and takes
    // the other side from the shape asked for.
    lock_shape(out, size, lock, b.shape())
}

// ---------------------------------------------------------------------------
// The window's state
// ---------------------------------------------------------------------------

/// One picture in the window: where it is, how big it is, and the frame drawn
/// on it.
pub struct CropItem {
    pub src: PathBuf,
    pub size: Option<(u32, u32)>,
    pub frame: CropBox,
    /// The frame was put on the detected content box when the picture was first
    /// shown, rather than on the whole picture.
    pub trimmed: bool,
    /// Whether the picture has been shown yet, so its frame has not been settled.
    pub shown: bool,
    pub note: Option<String>,
}

impl CropItem {
    fn read(src: PathBuf) -> Self {
        let mut item = Self {
            src,
            size: None,
            frame: CropBox {
                x: 0,
                y: 0,
                w: 1,
                h: 1,
            },
            trimmed: false,
            shown: false,
            note: None,
        };
        if !item.src.is_file() {
            item.note = Some("This is not a file.".into());
            return item;
        }
        if !supported(&item.src) {
            let ext = crate::imageresize::extension(&item.src).to_uppercase();
            item.note = Some(if ext.is_empty() {
                "This file has no picture extension, so its format is unknown.".to_string()
            } else {
                format!("{ext} pictures are not cropped here — PNG, JPEG, WebP, BMP and TIFF are.")
            });
            return item;
        }
        match crate::imageresize::probe(&item.src) {
            Ok(size) => {
                item.size = Some(size);
                item.frame = CropBox::full(size);
            }
            Err(e) => item.note = Some(e),
        }
        item
    }

    pub fn name(&self) -> String {
        name(&self.src)
    }
}

/// The *Crop Image* window's state.
pub struct Crop {
    pub items: Vec<CropItem>,
    pub current: usize,
    pub ratio_idx: usize,
    /// What the person typed into the custom shape field (`9:16`).
    pub custom_text: String,
    /// The custom shape is the lock in force, not the preset at `ratio_idx`.
    pub custom_active: bool,
    /// The picture on screen, decoded for the canvas: its path and its texture.
    pub tex: Option<(PathBuf, egui::TextureHandle)>,
    /// The part of the frame the pointer is dragging.
    pub drag: Option<Grab>,
    pub error: Option<String>,
    pub focus: bool,
}

impl Crop {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        let items: Vec<CropItem> = paths.into_iter().map(CropItem::read).collect();
        Self {
            items,
            current: 0,
            ratio_idx: 0,
            custom_text: String::new(),
            custom_active: false,
            tex: None,
            drag: None,
            error: None,
            focus: true,
        }
    }

    /// The pictures that can be cropped.
    pub fn ready(&self) -> impl Iterator<Item = &CropItem> {
        self.items.iter().filter(|i| i.size.is_some())
    }

    pub fn ready_count(&self) -> usize {
        self.ready().count()
    }

    pub fn item(&self) -> Option<&CropItem> {
        self.items.get(self.current)
    }

    pub fn item_mut(&mut self) -> Option<&mut CropItem> {
        self.items.get_mut(self.current)
    }

    /// The shape typed into the custom field, when it reads as a ratio.
    pub fn custom_ratio(&self) -> Option<f64> {
        parse_ratio(&self.custom_text)
    }

    /// The shape lock in force: the typed ratio while `custom_active` and the
    /// text still reads as one, else the preset at `ratio_idx`.
    pub fn ratio(&self) -> Ratio {
        if self.custom_active {
            if let Some(r) = self.custom_ratio() {
                return Ratio::Fixed(r);
            }
        }
        RATIOS
            .get(self.ratio_idx)
            .map(|r| r.1)
            .unwrap_or(Ratio::Free)
    }

    /// Step to the next (or previous) picture that can be cropped, wrapping at
    /// the ends. The canvas is reloaded for it.
    pub fn step(&mut self, forward: bool) {
        let n = self.items.len();
        if n < 2 {
            return;
        }
        let mut i = self.current;
        for _ in 0..n {
            i = if forward {
                (i + 1) % n
            } else {
                (i + n - 1) % n
            };
            if self.items[i].size.is_some() {
                self.current = i;
                self.tex = None;
                self.drag = None;
                self.error = None;
                return;
            }
        }
    }

    /// Decode the picture on screen for the canvas, once. The first time a
    /// picture is shown its frame is put on the content box if it has flat
    /// borders (see [`detect_borders`]).
    pub fn ensure_texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        let (src, size) = {
            let item = self.item()?;
            (item.src.clone(), item.size?)
        };
        if let Some((path, tex)) = &self.tex {
            if path == &src {
                return Some(tex.clone());
            }
        }
        let img = read_upright(&src).ok()?;
        let rgba = img.to_rgba8();
        let settled = self.item().map(|i| i.shown).unwrap_or(false);
        if !settled {
            let trimmed = detect_borders(&rgba);
            let own = size.0 as f64 / size.1.max(1) as f64;
            let ratio = self.ratio();
            if let Some(item) = self.item_mut() {
                if !item.shown {
                    item.shown = true;
                    if let Some(b) = trimmed {
                        item.frame = lock_shape(b, size, ratio, own);
                        item.trimmed = true;
                    }
                }
            }
        }
        // The canvas is a few hundred pixels wide; a 24-megapixel photograph is
        // not downloaded to the GPU to draw it.
        let (w, h) = (rgba.width(), rgba.height());
        let longest = w.max(h).max(1);
        let color = if longest > VIEW_EDGE {
            let scale = VIEW_EDGE as f64 / longest as f64;
            let (tw, th) = (
                ((w as f64 * scale).round() as u32).max(1),
                ((h as f64 * scale).round() as u32).max(1),
            );
            let small = image::imageops::resize(
                &rgba,
                tw,
                th,
                image::imageops::FilterType::Triangle,
            );
            egui::ColorImage::from_rgba_unmultiplied([tw as usize, th as usize], small.as_raw())
        } else {
            egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw())
        };
        let tex = ctx.load_texture(format!("crop:{}", src.display()), color, egui::TextureOptions::LINEAR);
        self.tex = Some((src, tex.clone()));
        Some(tex)
    }

    /// Put the frame back on the content box the picture's own borders leave, or
    /// on the whole picture when it has none.
    pub fn trim_now(&mut self) {
        let Some(size) = self.item().and_then(|i| i.size) else {
            return;
        };
        let Some(src) = self.item().map(|i| i.src.clone()) else {
            return;
        };
        let found = read_upright(&src)
            .ok()
            .map(|img| img.to_rgba8())
            .and_then(|rgba| detect_borders(&rgba));
        let own = size.0 as f64 / size.1.max(1) as f64;
        let ratio = self.ratio();
        if let Some(item) = self.item_mut() {
            item.frame = match found {
                Some(b) => {
                    item.trimmed = true;
                    lock_shape(b, size, ratio, own)
                }
                None => {
                    item.trimmed = false;
                    CropBox::full(size)
                }
            };
        }
    }

    /// Put the frame back on the whole picture.
    pub fn reset_frame(&mut self) {
        let Some(size) = self.item().and_then(|i| i.size) else {
            return;
        };
        let own = size.0 as f64 / size.1.max(1) as f64;
        let ratio = self.ratio();
        if let Some(item) = self.item_mut() {
            item.trimmed = false;
            item.frame = refit_shape(CropBox::full(size), size, ratio, own);
        }
    }

    /// Write the picture on screen cropped to its frame. Answers the file made.
    pub fn crop_current(&mut self) -> Result<PathBuf, String> {
        let Some(item) = self.item() else {
            return Err("No picture is on show.".into());
        };
        let Some(size) = item.size else {
            return Err(item
                .note
                .clone()
                .unwrap_or_else(|| "This picture cannot be cropped here.".into()));
        };
        let frame = clamp(item.frame, size);
        if frame.is_full(size) {
            return Err("The frame is the whole picture — drag it in first.".into());
        }
        let src = item.src.clone();
        let out = output_path(&src);
        crop_file(&src, frame, &out, crate::imageresize::DEFAULT_QUALITY)?;
        // The frame has been used; the window moves on to the next picture so a
        // batch of them is cropped with one press each.
        if self.ready_count() > 1 {
            self.step(true);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod checks {
    use super::*;

    fn picture(w: u32, h: u32, border: u32) -> RgbaImage {
        let mut img = RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 0, 255]));
        for y in border..h.saturating_sub(border) {
            for x in border..w.saturating_sub(border) {
                img.put_pixel(x, y, image::Rgba([120, 150, 200, 255]));
            }
        }
        img
    }

    #[test]
    fn borders_are_trimmed_to_the_content() {
        let img = picture(200, 120, 30);
        let got = detect_borders(&img).expect("borders should be found");
        assert_eq!(
            got,
            CropBox {
                x: 30,
                y: 30,
                w: 140,
                h: 60
            }
        );
    }

    #[test]
    fn no_border_means_no_frame_change() {
        let img = picture(120, 90, 0);
        assert!(detect_borders(&img).is_none());
        let img2 = picture(120, 90, 2);
        assert!(detect_borders(&img2).is_some());
    }

    #[test]
    fn the_frame_never_leaves_the_picture_or_burns_thin() {
        let size = (200, 150);
        let b = clamp(
            CropBox {
                x: 190,
                y: 140,
                w: 100,
                h: 100,
            },
            size,
        );
        assert!(b.x + b.w <= 200 && b.y + b.h <= 150);
        let thin = clamp(
            CropBox {
                x: 10,
                y: 10,
                w: 1,
                h: 1,
            },
            size,
        );
        assert_eq!((thin.w, thin.h), (MIN_SIDE, MIN_SIDE));
    }

    #[test]
    fn the_lock_gives_the_frame_the_shape_asked_for() {
        let size = (400, 300);
        let b = CropBox {
            x: 0,
            y: 0,
            w: 400,
            h: 100,
        };
        // A 400×100 frame squared inside a 400×300 picture is as big as the
        // picture's height allows: 300×300, still in one piece.
        let square = lock_shape(b, size, Ratio::Fixed(1.0), 0.0);
        assert_eq!((square.w, square.h), (300, 300));
        assert!(square.x + square.w <= 400 && square.y + square.h <= 300);
        let free = lock_shape(b, size, Ratio::Free, 0.0);
        assert_eq!(free, b);
    }

    #[test]
    fn a_typed_shape_reads_as_a_ratio() {
        assert_eq!(parse_ratio("9:16"), Some(9.0 / 16.0));
        assert_eq!(parse_ratio(" 16 : 9 "), Some(16.0 / 9.0));
        assert_eq!(parse_ratio("9/16"), Some(9.0 / 16.0));
        assert_eq!(parse_ratio("0.5625"), Some(0.5625));
        for bad in ["", "9:", ":16", "0:16", "9:0", "-4:3", "wide", "9:16:1"] {
            if parse_ratio(bad).is_some() {
                panic!("{bad:?} was taken for a shape");
            }
        }
    }

    #[test]
    fn the_custom_shape_is_the_lock_while_it_is_active() {
        let mut d = Crop::new(vec![]);
        d.custom_text = "9:16".into();
        // Typed but not locked: the preset (Free) is still in force.
        assert_eq!(d.ratio(), Ratio::Free);
        d.custom_active = true;
        assert_eq!(d.ratio(), Ratio::Fixed(9.0 / 16.0));
        // A preset chosen afterwards clears the custom lock.
        d.ratio_idx = 2;
        d.custom_active = false;
        assert_eq!(d.ratio(), Ratio::Fixed(1.0));
    }

    #[test]
    fn the_frame_maps_onto_the_canvas() {
        let canvas = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 200.0));
        let disp = fit_rect(canvas, (200, 100));
        assert!((disp.width() - 400.0).abs() < 0.01);
        assert!((disp.height() - 200.0).abs() < 0.01);
        let f = frame_rect(
            disp,
            (200, 100),
            CropBox {
                x: 50,
                y: 25,
                w: 100,
                h: 50,
            },
        );
        assert!((f.min.x - 100.0).abs() < 0.01);
        assert!((f.min.y - 50.0).abs() < 0.01);
        assert!((f.width() - 200.0).abs() < 0.01);
        assert!((f.height() - 100.0).abs() < 0.01);
    }

    #[test]
    fn a_press_on_a_corner_grabs_that_corner() {
        let frame = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(200.0, 150.0));
        assert_eq!(
            grab_at(frame, egui::pos2(100.0, 100.0)),
            Some(Grab::NorthWest)
        );
        assert_eq!(
            grab_at(frame, egui::pos2(300.0, 250.0)),
            Some(Grab::SouthEast)
        );
        assert_eq!(grab_at(frame, egui::pos2(200.0, 130.0)), Some(Grab::Move));
        assert_eq!(grab_at(frame, egui::pos2(500.0, 400.0)), None);
    }

    #[test]
    fn dragging_an_edge_moves_only_that_edge() {
        let size = (200, 100);
        let b = CropBox {
            x: 20,
            y: 10,
            w: 100,
            h: 50,
        };
        let out = drag_frame(b, size, Grab::East, egui::vec2(40.0, 0.0), 1.0, Ratio::Free);
        assert_eq!(out, CropBox { x: 20, y: 10, w: 140, h: 50 });
        let moved = drag_frame(b, size, Grab::Move, egui::vec2(500.0, 0.0), 1.0, Ratio::Free);
        assert_eq!(moved.x + moved.w, 200);
    }
}
