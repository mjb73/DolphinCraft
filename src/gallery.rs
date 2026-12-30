//! Added feature: the picture gallery, its full-window viewer, the slideshow and
//! the picture comparison — all adopted from the person's image browser
//! (`~/personal-files/python-projects/image-browser-styled`).
//!
//! The values here are that browser's own, read from its sources:
//!
//! | what | value | where it comes from |
//! | --- | --- | --- |
//! | thumbnail size slider | 50..400 px, 200 px at first | `templates/browser.html` (`#sizeSlider` min/max/value), `static/js/browser.js` `updateImageSize` |
//! | grid gap / cell padding | 12 px gap, 8 px cell padding, 10 px picture corner | `static/css/browser.css` `.images`, `.image`, `.image img` |
//! | dimension caption | `W×H:AR a.bc:MP d.ef` | `templates/browser.html`, the `show_dims` block |
//! | viewer zoom range | 0.1 .. 20 | `static/js/browser.js` `stepCompareZoom` |
//! | zoom buttons | ×1.25 / ÷1.25 | `compareZoomIn` / `compareZoomOut` |
//! | wheel zoom | ×1.1 in, ×0.9 out | `initCompareZoomWheel` |
//! | slideshow interval | 1.5 s first (the person's choice), 0.5 s steps | the person asked for 1.5 s; the browser's `#slide-interval` starts at 1 s (`min="0.5" value="1" step="0.5"`) |
//! | slide fade | 300 ms | `startSlideshow` (`setTimeout(..., 300)`) |
//! | compare modes | side, split, overlay | `#compare-modal` toolbar |
//! | overlay opacity | 50 % first | `#compareOpacitySlider value="50"` |
//!
//! Nothing is drawn from the original browser's code: only these numbers and the
//! behaviour they describe were taken over.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Id, Layout, Pos2, Rect, Sense, Stroke,
    Vec2,
};

use crate::fsutil::{self, Entry, Kind};
use crate::search::probe_image_size;
use crate::state::{Pane, Request};
use crate::theme;
use crate::views::ViewCtx;

// ---------------------------------------------------------------------------
// The browser's numbers
// ---------------------------------------------------------------------------

/// Thumbnail edge range and first value of the browser's size slider.
pub const THUMB_MIN: f32 = 50.0;
pub const THUMB_MAX: f32 = 400.0;
pub const THUMB_DEFAULT: f32 = 200.0;
/// Gap between two cards and padding inside one, from the browser's CSS.
pub const THUMB_GAP: f32 = 12.0;
pub const PICTURE_CORNER: u8 = 10;
/// Padding around the whole grid.
pub const GRID_PAD: f32 = 16.0;

/// Viewer zoom limits and steps.
pub const ZOOM_MIN: f32 = 0.1;
pub const ZOOM_MAX: f32 = 20.0;
/// One click of the + or − button (or key) moves the real on-screen scale by
/// one percentage point of the picture's own pixels — 100 % to 101 %, not a
/// 25 % leap — so any value can be reached by clicking. The wheel still makes
/// the bigger leaps.
pub const ZOOM_POINT_STEP: f32 = 0.01;
pub const ZOOM_WHEEL_IN: f32 = 1.1;
pub const ZOOM_WHEEL_OUT: f32 = 0.9;

/// Slideshow: first interval, smallest step, fade length. The browser starts
/// its own show at 1 s; the person asked for 1.5 s here, and a fresh window (or
/// one whose settings file predates the interval) uses that.
pub const SLIDE_DEFAULT: f32 = 1.5;
pub const SLIDE_MIN: f32 = 0.5;
pub const SLIDE_STEP: f32 = 0.5;
pub const SLIDE_MAX: f32 = 30.0;
pub const FADE_MS: u64 = 300;

/// Compare overlay's first opacity, in percent.
pub const OPACITY_DEFAULT: u8 = 50;

pub fn clamp_thumb(px: f32) -> f32 {
    px.clamp(THUMB_MIN, THUMB_MAX)
}

pub fn clamp_zoom(z: f32) -> f32 {
    z.clamp(ZOOM_MIN, ZOOM_MAX)
}

/// One zoom step, clamped to the viewer's range.
pub fn zoom_step(z: f32, factor: f32) -> f32 {
    clamp_zoom(z * factor)
}

pub fn clamp_slide(secs: f32) -> f32 {
    secs.clamp(SLIDE_MIN, SLIDE_MAX)
}

/// Bring a details-panel scale into range, whatever wrote it: a settings file
/// from before the panel could scale has no value for it and lands on 1.0.
pub fn clamp_info_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale.clamp(INFO_SCALE_MIN, INFO_SCALE_MAX)
    } else {
        INFO_SCALE_DEFAULT
    }
}

/// Zoom by `factor` about `anchor` — a point measured from the middle of the
/// pane the picture is drawn in — so whatever sits under the pointer stays
/// under it. Without the anchor the picture slides away from the cursor, which
/// is what made zooming feel like it was jumping.
pub fn zoom_about(zoom: f32, pan: Vec2, anchor: Vec2, factor: f32) -> (f32, Vec2) {
    let z = zoom_step(zoom, factor);
    let ratio = z / zoom.max(0.0001);
    (z, anchor - (anchor - pan) * ratio)
}

/// Keep a picture inside its pane: while it is bigger than the pane it may be
/// pushed until an edge reaches the pane's edge, and while it still fits it
/// does not move at all. Before this a drag could throw a picture right out of
/// the window with no way back but Fit.
pub fn clamp_pan(pan: Vec2, size: Vec2, pane: Vec2) -> Vec2 {
    let max = Vec2::new(
        ((size.x - pane.x) * 0.5).max(0.0),
        ((size.y - pane.y) * 0.5).max(0.0),
    );
    Vec2::new(pan.x.clamp(-max.x, max.x), pan.y.clamp(-max.y, max.y))
}

/// The size a picture is drawn at: its own pixels scaled to fit the pane, then
/// by the zoom. The same fit rule as `KPixmapModifier::scale` in the original.
pub fn fitted_size(src: [usize; 2], zoom: f32, pane: Vec2) -> Vec2 {
    if src[0] == 0 || src[1] == 0 || pane.x <= 0.0 || pane.y <= 0.0 {
        return Vec2::ZERO;
    }
    let fit = (pane.x / src[0] as f32).min(pane.y / src[1] as f32);
    Vec2::new(src[0] as f32, src[1] as f32) * fit * zoom.max(0.01)
}

/// The percentage the viewer's bar shows: the size the picture is actually
/// drawn at as a percentage of its own pixels. A fitted 4000 px picture in a
/// 1000 px window reads 25 %, and a 2x upscale of the same picture in the same
/// window reads 12.5 % — two windows lined up showing the same content at the
/// same size cannot both read 100 %. Fit counts as its own real scale, so the
/// read-out follows the window as it is resized.
///
/// The pane is in egui points, not screen pixels: on a display set to 200 %
/// (`pixels_per_point` = 2) one point is two device pixels, so a picture drawn
/// one point per source pixel fills twice its own pixels on screen. `ppp`
/// converts the drawn size to real device pixels, so 100 % means one picture
/// pixel per screen pixel — the image at its own size, no zoom.
pub fn shown_percent(src: [usize; 2], pane: Vec2, zoom: f32, fit: bool, ppp: f32) -> u32 {
    if src[0] == 0 || src[1] == 0 || pane.x <= 0.0 || pane.y <= 0.0 {
        return (zoom * 100.0).round() as u32;
    }
    let f = (pane.x / src[0] as f32).min(pane.y / src[1] as f32) * ppp.max(0.01);
    let scale = if fit { f } else { f * zoom.max(0.01) };
    (scale * 100.0).round().max(1.0) as u32
}

/// One frame's wheel events in the units `state::wheel_zoom_steps` counts (120
/// per notch). The smoothed delta is deliberately not used: egui spreads one
/// notch over a dozen frames, and counting each of those bought a zoom step on
/// every frame — two notches ran the zoom straight to its 2000 % ceiling.
pub fn wheel_units_in_frame(ui: &egui::Ui) -> f32 {
    ui.input(|i| {
        let mut line = 0.0f32;
        let mut pixels = 0.0f32;
        for e in &i.events {
            if let egui::Event::MouseWheel { unit, delta, .. } = e {
                match unit {
                    egui::MouseWheelUnit::Line => {
                        // One notch of a real wheel reaches the window as a press
                        // and a release, two events microseconds apart. Counting
                        // both doubled every notch, so a frame counts as one notch
                        // however many line events it carried.
                        if delta.y.abs() > line.abs() {
                            line = delta.y;
                        }
                    }
                    other => pixels += crate::state::wheel_units(*other, delta.y),
                }
            }
        }
        line * crate::state::WHEEL_UNITS_PER_STEP + pixels
    })
}

/// The caption the browser prints under a thumbnail when "Show dimensions" is
/// ticked: `1920×1080:AR 1.78:MP 2.07`. Sizes the browser could not read are
/// reported in words, exactly as it does.
pub fn dims_caption(size: Option<(u32, u32)>) -> String {
    match size {
        Some((w, h)) if w > 0 && h > 0 => format!(
            "{}×{}:AR {:.2}:MP {:.2}",
            w,
            h,
            w as f32 / h as f32,
            (w as f64 * h as f64) / 1_000_000.0
        ),
        _ => "Dimensions unavailable".to_string(),
    }
}

/// "2.07 MP" on its own, for the information panel row.
pub fn megapixels(w: u32, h: u32) -> String {
    format!("{:.2} MP", (w as f64 * h as f64) / 1_000_000.0)
}

/// "16:9" when the ratio is one of the usual ones, otherwise "1.78:1".
pub fn ratio_label(w: u32, h: u32) -> String {
    if w == 0 || h == 0 {
        return "—".to_string();
    }
    let r = w as f32 / h as f32;
    for (a, b) in [
        (1.0f32, 1u32),
        (4.0, 3),
        (3.0, 2),
        (16.0, 9),
        (16.0, 10),
        (21.0, 9),
        (2.0, 1),
        (5.0, 4),
        (9.0, 16),
        (2.0, 3),
    ] {
        if (r - a / b as f32).abs() < 0.01 {
            return format!("{}:{}", a as u32, b);
        }
    }
    format!("{:.2}:1", r)
}

// ---------------------------------------------------------------------------
// Full-size pictures, loaded off the UI thread
// ---------------------------------------------------------------------------

/// Longest edge a picture is decoded at. A 100-megapixel panorama would need
/// half a gigabyte as raw RGBA, and no screen can show it; 4096 px is beyond a
/// 4K window at 100 % and still sharp when zoomed in.
pub const BIG_MAX_EDGE: u32 = 4096;

/// Longest edge an **SVG** is rasterised at in the viewer. A vector has no
/// pixels of its own, so the renderer would happily fill 4096 px for a 24 px
/// icon — 64 MB of texture for a picture drawn at window size.
pub const SVG_VIEWER_EDGE: u32 = 2048;

struct BigJob {
    path: PathBuf,
}

struct BigResult {
    path: PathBuf,
    pixels: Option<(usize, usize, Vec<u8>)>,
}

/// Textures of full-size pictures for the viewer, decoded on worker threads and
/// kept for the pictures nearest the one on screen.
pub struct BigCache {
    textures: HashMap<PathBuf, egui::TextureHandle>,
    order: Vec<PathBuf>,
    failed: Vec<PathBuf>,
    queue: Arc<Mutex<Vec<BigJob>>>,
    rx: Receiver<BigResult>,
    loading: Vec<PathBuf>,
}

impl BigCache {
    pub fn new() -> Self {
        let queue: Arc<Mutex<Vec<BigJob>>> = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = channel::<BigResult>();
        for _ in 0..2 {
            let q = queue.clone();
            let tx: Sender<BigResult> = tx.clone();
            std::thread::spawn(move || loop {
                let job = {
                    let mut lock = q.lock().unwrap();
                    if lock.is_empty() {
                        None
                    } else {
                        Some(lock.remove(0))
                    }
                };
                let Some(job) = job else {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                let pixels = match crate::fsutil::decode_picture_at(&job.path, SVG_VIEWER_EDGE) {
                    Some(img) => {
                        let (w, h) = (img.width(), img.height());
                        let img = if w.max(h) > BIG_MAX_EDGE {
                            let scale = BIG_MAX_EDGE as f32 / w.max(h) as f32;
                            img.resize(
                                (w as f32 * scale).round().max(1.0) as u32,
                                (h as f32 * scale).round().max(1.0) as u32,
                                image::imageops::FilterType::Triangle,
                            )
                        } else {
                            img
                        };
                        let rgba = img.to_rgba8();
                        let (w, h) = rgba.dimensions();
                        Some((w as usize, h as usize, rgba.into_raw()))
                    }
                    None => None,
                };
                let _ = tx.send(BigResult {
                    path: job.path,
                    pixels,
                });
            });
        }
        Self {
            textures: HashMap::new(),
            order: Vec::new(),
            failed: Vec::new(),
            queue,
            rx,
            loading: Vec::new(),
        }
    }

    /// The texture for a picture, asking for it to be decoded if it is not here
    /// yet.
    pub fn get(&mut self, ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
        self.poll(ctx);
        if let Some(tex) = self.textures.get(path) {
            // Keep recently used pictures last in the order, so the one on
            // screen survives the trimming below.
            self.order.retain(|p| p != path);
            self.order.push(path.to_path_buf());
            return Some(tex.clone());
        }
        if !self.failed.iter().any(|p| p == path) && !self.loading.iter().any(|p| p == path) {
            self.loading.push(path.to_path_buf());
            self.queue.lock().unwrap().push(BigJob {
                path: path.to_path_buf(),
            });
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        None
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut keep_repainting = false;
        while let Ok(result) = self.rx.try_recv() {
            self.loading.retain(|p| p != &result.path);
            match result.pixels {
                Some((w, h, rgba)) => {
                    let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                    let tex = ctx.load_texture(
                        format!("picture:{}", result.path.display()),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.textures.insert(result.path.clone(), tex);
                    self.order.retain(|p| p != &result.path);
                    self.order.push(result.path);
                }
                None => self.failed.push(result.path),
            }
            keep_repainting = true;
        }
        // Four pictures is enough for the one on screen and the two either side
        // of it, and keeps a folder of 40-megapixel photos from eating memory.
        while self.order.len() > 4 {
            let oldest = self.order.remove(0);
            self.textures.remove(&oldest);
        }
        if !self.loading.is_empty() || keep_repainting {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }

    pub fn forget(&mut self, path: &Path) {
        self.textures.remove(path);
        self.order.retain(|p| p != path);
        self.failed.retain(|p| p != path);
    }

    /// True once a picture has been tried and the decoder refused it, so the
    /// viewer can say so instead of waiting on it for ever.
    pub fn has_failed(&self, path: &Path) -> bool {
        self.failed.iter().any(|p| p == path)
    }
}

// ---------------------------------------------------------------------------
// Gallery cards
// ---------------------------------------------------------------------------

/// The one font every caption under a picture is drawn in — the file name and,
/// when switched on, the picture's own size.
///
/// The person asked that the size line read exactly like the name: same
/// colour, same size, same font. Before this it was 10.5 px in the faint text
/// colour, a size down and a shade dimmer than the name above it, so it looked
/// like a different kind of thing. Both lines now come from here, so they
/// cannot drift apart again. None of these numbers is measured from the
/// original: Dolphin draws no size line under a thumbnail (the caption is an
/// added feature), and the name keeps the size this rebuild already used.
pub const CAPTION_SIZE: f32 = 12.0;

/// Baseline-to-baseline step of two caption lines, in px — one line plus its
/// leading, so name and size sit as evenly spaced as two lines of text.
pub const CAPTION_STEP: f32 = 17.0;

/// The caption font: the same proportional face the file names use.
pub fn caption_font() -> FontId {
    FontId::proportional(CAPTION_SIZE)
}

/// The colour a caption line is drawn in. A marked cell lifts it to white so
/// it reads on the selection band, exactly as the name does; everywhere else
/// it is the ordinary text colour.
pub fn caption_colour(selected: bool) -> Color32 {
    if selected {
        theme::on_band()
    } else {
        theme::text()
    }
}

/// Height the two caption lines take under a thumbnail. Both lines are the
/// same size now, so they take the same room.
fn caption_height(names: bool, dims: bool) -> f32 {
    let mut h = 0.0;
    if names {
        h += CAPTION_STEP;
    }
    if dims {
        h += CAPTION_STEP;
    }
    h
}

/// Room reserved under each picture for its name and its size line.
pub fn wall_caption(names: bool, dims: bool) -> f32 {
    caption_height(names, dims)
}

/// Narrowest and widest shape the packer will believe. A damaged header or a
/// 20:1 panorama must not swallow a whole row.
pub const ASPECT_MIN: f32 = 0.2;
pub const ASPECT_MAX: f32 = 6.0;

/// A picture is never packed shorter than this.
pub const ROW_MIN_PX: f32 = 24.0;

/// Width divided by height, held inside the range the packer trusts.
pub fn wall_aspect(aspect: f32) -> f32 {
    if !aspect.is_finite() || aspect <= 0.0 {
        1.0
    } else {
        aspect.clamp(ASPECT_MIN, ASPECT_MAX)
    }
}

/// One row of the wall: which pictures it holds and how tall they are. Every
/// row carries the height the person set, so `pic_h` says where the row sits on
/// the wall as well: rows are stacked `pic_h + caption + gap` apart.
pub struct WallRow {
    pub start: usize,
    pub end: usize,
    /// Height of the pictures themselves in this row.
    pub pic_h: f32,
}

/// Pack pictures into rows the width of the window, the way photo walls do.
///
/// Each picture is as wide as its own shape needs at the row's height, so the
/// frame around a thumbnail is the picture and nothing else — no square
/// footprint with a band of empty wall on both sides of a wide shot.
///
/// Every row is exactly as tall as the size the person set, the last row
/// included: the wall is a size, not an average. Rows are filled left to right
/// while the next picture still fits, and the row that runs out of room ends
/// there. (The earlier version stretched each row until it filled the width,
/// which made every row a slightly different height — the last, half-empty row
/// came out at the full 400 px while the rows above it sat at 380 or so.)
///
/// A picture wider than the whole wall at that size — a very long panorama —
/// is the one exception: alone in its row, it is drawn as wide as the wall, so
/// it ends up shorter than the rest.
///
/// `caption` is the room under each picture for its name and size line, `gap`
/// the space between neighbouring pictures and below a row.
pub fn wall_rows(
    aspects: &[f32],
    avail: f32,
    target: f32,
    gap: f32,
    caption: f32,
) -> (Vec<WallRow>, f32) {
    let avail = avail.max(80.0);
    let target = clamp_thumb(target);
    let mut rows: Vec<WallRow> = Vec::new();
    let mut y = 0.0f32;
    let mut i = 0usize;
    while i < aspects.len() {
        let mut pic_h = target;
        let mut count = 0usize;
        let mut used = 0.0f32;
        while i + count < aspects.len() {
            let a = wall_aspect(aspects[i + count]);
            let w = a * pic_h;
            if count == 0 {
                if w > avail {
                    // Alone in its row and wider than the wall: shrink this one
                    // row so the picture stays whole.
                    pic_h = (avail / a).max(ROW_MIN_PX);
                    used = avail;
                    count = 1;
                    break;
                }
                used = w;
                count = 1;
                continue;
            }
            let need = used + gap + w;
            if need > avail + 0.01 {
                break;
            }
            used = need;
            count += 1;
        }
        let _ = used;
        rows.push(WallRow {
            start: i,
            end: i + count,
            pic_h,
        });
        y += pic_h + caption + gap;
        i += count;
    }
    let total = if rows.is_empty() { 0.0 } else { (y - gap).max(0.0) };
    (rows, total)
}

/// Width of one picture in a row, from its own shape.
pub fn wall_pic_width(row: &WallRow, aspect: f32) -> f32 {
    (row.pic_h * wall_aspect(aspect)).max(6.0)
}

impl Pane {
    /// The row of controls above the grid: the browser's size slider, its
    /// "Hide filenames" and "Show dimensions" switches, the picture count and
    /// the two things the gallery adds to the file manager — a slideshow and a
    /// comparison.
    fn gallery_bar(&mut self, ui: &mut egui::Ui, vctx: &mut ViewCtx) {
        // A fixed-height row: `horizontal_centered` would stretch to the whole
        // view and squeeze the grid out of the window.
        let row = Vec2::new(ui.available_width(), 24.0);
        ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                egui::RichText::new("Size:")
                    .size(11.5)
                    .color(theme::text_dim()),
            );
            let mut px = self.thumb_px;
            let slider = theme::strip_slider(ui, &mut px, THUMB_MIN..=THUMB_MAX, 132.0)
            .on_hover_text(
                "Height of each row of thumbnails — every picture keeps its own \
                 shape and the rows fill the window, so no empty band sits \
                 between them",
            );
            if slider.changed() {
                self.thumb_px = clamp_thumb(px);
                vctx.reqs.push(Request::GalleryChanged);
            }
            ui.label(
                egui::RichText::new(format!("{} px", self.thumb_px.round() as u32))
                    .size(11.0)
                    .color(theme::text_faint()),
            );

            let mut names = self.gallery_names;
            if ui
                .add(egui::Checkbox::new(&mut names, egui::RichText::new("Names").size(11.5)))
                .on_hover_text("Show the file name under each picture; untick to hide it")
                .changed()
            {
                self.gallery_names = names;
                vctx.reqs.push(Request::GalleryChanged);
            }
            let mut dims = self.gallery_dims;
            if ui
                .add(egui::Checkbox::new(
                    &mut dims,
                    egui::RichText::new("Dimensions").size(11.5),
                ))
                .on_hover_text("Show width × height, aspect ratio and megapixels")
                .changed()
            {
                self.gallery_dims = dims;
                vctx.reqs.push(Request::GalleryChanged);
            }
            let mut round = self.gallery_round;
            if ui
                .add(egui::Checkbox::new(
                    &mut round,
                    egui::RichText::new("Rounded").size(11.5),
                ))
                .on_hover_text("Round the corners of the thumbnails")
                .changed()
            {
                self.gallery_round = round;
                vctx.reqs.push(Request::GalleryChanged);
            }
            // Added feature: the wall can reach into the folders below, so a
            // photo library sorted into year or month folders shows as one wall.
            let mut below = self.gallery_below;
            if ui
                .add(egui::Checkbox::new(
                    &mut below,
                    egui::RichText::new("Sub-folders").size(11.5),
                ))
                .on_hover_text(
                    "Show the pictures in the folders below this one too — every \
                     folder on the way down, pictures only",
                )
                .changed()
            {
                self.set_pictures_below(below);
            }

            let pictures = self.gallery_images();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let play = egui::Button::new(egui::RichText::new("Slideshow").size(11.5))
                    .fill(theme::c(46, 53, 59));
                if ui
                    .add(play)
                    .on_hover_text("Play the pictures full screen, one every 1.5 s to start (Space)")
                    .clicked()
                {
                    if let Some(first) = self.primary_selection().filter(|e| !e.is_dir && e.is_image()) {
                        vctx.reqs.push(Request::OpenViewer(first.path.clone(), true));
                    } else if let Some(path) = pictures.first() {
                        vctx.reqs.push(Request::OpenViewer(path.clone(), true));
                    }
                }
                let selected: Vec<PathBuf> = self
                    .sel
                    .iter()
                    .filter_map(|i| self.display_entries().get(*i))
                    .filter(|e| !e.is_dir && e.is_image())
                    .map(|e| e.path.clone())
                    .collect();
                let can_compare = selected.len() >= 2 || pictures.len() >= 2;
                ui.add_enabled_ui(can_compare, |ui| {
                    let btn = egui::Button::new(egui::RichText::new("Compare").size(11.5))
                        .fill(theme::c(46, 53, 59));
                    if ui
                        .add(btn)
                        .on_hover_text("Put two pictures side by side, split or overlaid (C)")
                        .clicked()
                    {
                        let pair = if selected.len() >= 2 {
                            (selected[0].clone(), selected[1].clone())
                        } else {
                            (pictures[0].clone(), pictures[1].clone())
                        };
                        vctx.reqs.push(Request::OpenViewer(pair.0.clone(), false));
                        vctx.reqs.push(Request::Toast(format!(
                            "__compare__{}",
                            pair.1.display()
                        )));
                    }
                });
                let scanning = self
                    .search
                    .as_ref()
                    .map(|s| s.pictures_below && !s.done)
                    .unwrap_or(false);
                let count_text = if self.gallery_below {
                    if scanning {
                        format!("Looking… {} pictures so far", pictures.len())
                    } else {
                        format!(
                            "{} picture{} below",
                            pictures.len(),
                            if pictures.len() == 1 { "" } else { "s" }
                        )
                    }
                } else {
                    format!(
                        "{} picture{}",
                        pictures.len(),
                        if pictures.len() == 1 { "" } else { "s" }
                    )
                };
                ui.label(
                    egui::RichText::new(count_text)
                        .size(11.0)
                        .color(theme::text_faint()),
                );
            });
        });
    }

    /// The gallery itself: a grid of picture cards, in the pane's own sort
    /// order, with the pane's own selection rules.
    pub fn ui_pictures(&mut self, ui: &mut egui::Ui, vctx: &mut ViewCtx) {
        egui::Frame::new()
            .fill(theme::c(31, 34, 37))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                self.gallery_bar(ui, vctx);
            });

        // The wall holds the folder's pictures and nothing else. Folders used to
        // sit here as square tiles so the person could walk into the next folder
        // of photographs; the person asked for pictures alone, so a sub-folder or
        // a document is left to the grid and list views behind the wall, and the
        // path bar above the wall is how one walks into a sub-folder.
        let entries: Vec<(usize, Entry)> = self
            .shown_indices()
            .into_iter()
            .filter_map(|i| self.display_entries().get(i).map(|e| (i, e.clone())))
            .collect();
        if entries.is_empty() {
            let rect = ui.available_rect_before_wrap();
            let scanning = self
                .search
                .as_ref()
                .map(|s| s.pictures_below && !s.done)
                .unwrap_or(false);
            let (title, hint) = if scanning {
                (
                    "Looking through the folders below…",
                    "The pictures appear as they are found.",
                )
            } else if self.gallery_below {
                (
                    "No pictures in this folder or below it",
                    "Sub-folders is on; untick it to go back to this folder alone.",
                )
            } else {
                (
                    "No pictures in this folder",
                    "The wall shows pictures only; the list views show every file.",
                )
            };
            ui.painter().text(
                Pos2::new(rect.center().x, rect.top() + 90.0),
                Align2::CENTER_CENTER,
                title,
                FontId::proportional(14.0),
                theme::text_dim(),
            );
            ui.painter().text(
                Pos2::new(rect.center().x, rect.top() + 112.0),
                Align2::CENTER_CENTER,
                hint,
                FontId::proportional(12.0),
                theme::text_faint(),
            );
            return;
        }

        // Each picture is laid out at its own shape, so the wall needs the
        // width divided by height of every entry before it can pack the rows.
        // A picture whose header cannot be read is treated as square.
        let previews = self.previews;
        let aspects: Vec<f32> = entries
            .iter()
            .map(|(_, e)| {
                if previews {
                    wall_aspect(vctx.thumbs.aspect(&e.path))
                } else {
                    1.0
                }
            })
            .collect();

        let target = clamp_thumb(self.thumb_px);
        let caption = wall_caption(self.gallery_names, self.gallery_dims);
        let view_h = ui.available_height();
        let full = (ui.available_width() - GRID_PAD).max(120.0);
        let (mut rows, total) = wall_rows(&aspects, full, target, THUMB_GAP, caption);
        // A scroll bar takes its strip out of the inside width; pack again with
        // it removed so the last picture of a row is never pushed under the bar.
        if total > view_h {
            let narrowed = (full - 14.0).max(120.0);
            let packed = wall_rows(&aspects, narrowed, target, THUMB_GAP, caption);
            if packed.1 <= total + 0.5 {
                rows = packed.0;
            }
        }

        let selected_colour = if vctx.active || !vctx.split {
            theme::row_sel_active()
        } else {
            theme::row_sel_inactive()
        };

        let area = {
            let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
            if let Some(to_top) = self.scroll_edge.take() {
                // Home and End on the wall: the top of the wall, or its last row.
                let want = if to_top {
                    0.0
                } else {
                    (total - view_h).max(0.0)
                };
                area = area.vertical_scroll_offset(want);
            } else if let Some(pages) = self.scroll_pages.take() {
                let want = (self.scroll_offset + pages * view_h).max(0.0);
                area = area.vertical_scroll_offset(want);
            }
            area
        };
        let scroll = theme::scroll_bars(ui, |ui| {
        let out = area
            .show(ui, |ui| {
                ui.add_space(GRID_PAD * 0.5);
                let clip = ui.clip_rect();
                // One page of the wall is the pictures the window is showing: the
                // rows below are counted as they are drawn, and the ones skipped
                // as out of sight are not (Page Up / Page Down use this).
                let mut in_view = 0usize;
                for row in &rows {
                    let row_h = row.pic_h + caption + THUMB_GAP;
                    // Rows out of sight keep their place without being drawn or
                    // made clickable, so a folder of a thousand pictures costs
                    // the same as the dozen on screen.
                    let top = ui.cursor().top();
                    if top > clip.bottom() + 8.0
                        || top + row.pic_h + caption < clip.top() - 8.0
                    {
                        ui.add_space(row_h);
                        continue;
                    }
                    in_view += row.end - row.start;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(THUMB_GAP, 0.0);
                        ui.add_space(GRID_PAD * 0.5);
                        for k in row.start..row.end {
                            let (disp, entry) = (entries[k].0, entries[k].1.clone());
                            let pic_w = wall_pic_width(row, aspects[k]);
                            let card = Vec2::new(pic_w, row.pic_h + caption);
                            let (rect, resp) = ui.allocate_exact_size(card, Sense::click_and_drag());
                            if self.scroll_to == Some(disp) {
                                ui.scroll_to_rect(rect, Some(Align::Center));
                            }
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            let selected = self.sel.contains(&disp);
                            let bg = if selected {
                                selected_colour
                            } else if resp.hovered() {
                                theme::row_hover()
                            } else {
                                Color32::TRANSPARENT
                            };
                            if bg != Color32::TRANSPARENT {
                                ui.painter().rect_filled(
                                    rect.expand2(Vec2::new(2.0, 1.0)),
                                    CornerRadius::same(6),
                                    bg,
                                );
                            }
                            let behind =
                                if bg == Color32::TRANSPARENT { theme::view_bg() } else { bg };
                            self.draw_gallery_card(ui, rect, disp, &entry, behind, vctx);
                            self.handle_row_interaction(ui, rect, &resp, disp, vctx);
                        }
                    });
                    ui.add_space(THUMB_GAP);
                }
                self.per_page = in_view.max(1);
                ui.add_space(GRID_PAD * 0.5);
            });
        self.scroll_offset = out.state.offset.y;
        out
        });
        if self.scroll_to.is_some() {
            self.scroll_to = None;
        }
        // The viewport the cards live in, scroll bars excluded: a press inside it
        // that lands on no card is a press on the wall's own empty space
        // (`Pane::ui`).
        self.view_area = Some(scroll.inner_rect);
    }

    fn draw_gallery_card(
        &mut self,
        ui: &mut egui::Ui,
        card: Rect,
        idx: usize,
        entry: &Entry,
        behind: Color32,
        vctx: &mut ViewCtx,
    ) {
        // The frame is the picture's own shape: no square box, so no band of
        // empty wall beside a wide shot. `card` holds the picture on top and
        // the captions underneath.
        let caption = wall_caption(self.gallery_names, self.gallery_dims);
        let pic_rect = Rect::from_min_size(
            card.min,
            Vec2::new(card.width().max(6.0), (card.height() - caption).max(8.0)),
        );
        ui.painter().rect_filled(
            pic_rect,
            CornerRadius::same(if self.gallery_round { PICTURE_CORNER } else { 2 }),
            theme::c(24, 27, 30),
        );

        let mut drew = false;
        if !entry.is_dir && entry.has_preview() && self.previews {
            let px = (pic_rect.height().max(pic_rect.width()) * ui.ctx().pixels_per_point())
                .round() as u32;
            if let Some(tex) = vctx.thumbs.get(ui.ctx(), &entry.path, px.max(16)) {
                let src = tex.size();
                if src[0] > 0 && src[1] > 0 {
                    // The thumbnail keeps the picture's aspect, and so does the
                    // frame, so the picture fills it edge to edge.
                    ui.painter().image(
                        tex.id(),
                        pic_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    // "rounded image corner in thumbnail toggle": the picture
                    // takes the frame's rounding when the switch is on, and its
                    // own square corners when it is off.
                    if self.gallery_round {
                        round_picture(
                            ui.painter(),
                            pic_rect,
                            PICTURE_CORNER as f32,
                            behind,
                        );
                    }
                    drew = true;
                }
            }
        }
        if !drew {
            let side = (pic_rect.height().min(pic_rect.width()) * 0.45).clamp(24.0, 96.0);
            let ext = entry
                .path
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            theme::draw_kind_icon_tinted_ext(
                ui.painter(),
                Rect::from_center_size(pic_rect.center(), Vec2::splat(side)),
                if entry.is_symlink { Kind::Link } else { entry.kind },
                entry.broken,
                entry
                    .tint
                    .filter(|_| entry.is_dir)
                    .map(|t| theme::c(t[0], t[1], t[2])),
                &ext,
            );
        }
        // The browser frames each picture with a two-pixel border; the same
        // frame here tells a very light picture apart from the dark grid. With
        // rounding switched off the frame keeps square corners to match.
        ui.painter().rect_stroke(
            pic_rect,
            CornerRadius::same(if self.gallery_round { PICTURE_CORNER } else { 2 }),
            Stroke::new(2.0, theme::c(58, 64, 70)),
            egui::StrokeKind::Inside,
        );

        let mut y = pic_rect.bottom() + 4.0;
        // The wall is a view like the other three, so it draws the same name
        // field: F2 and the item menu's *Rename…* set `Pane::rename`, and until
        // this card rendered it a rename on the wall was a request nothing
        // happened to — the person's report.
        let max_w = (card.width() - 4.0).max(18.0);
        let line = if self.gallery_names {
            Pos2::new(card.center().x, y + CAPTION_STEP * 0.5)
        } else {
            // With the captions switched off there is no line to write on, so
            // the field sits on the picture's own bottom edge instead of
            // outside the card.
            Pos2::new(card.center().x, pic_rect.bottom() - 14.0)
        };
        let field = Rect::from_center_size(line, Vec2::new(max_w, 20.0));
        let mut draw_name = true;
        if let Some(edit) = self.rename_editor(ui, field, caption_font(), idx) {
            draw_name = false;
            if edit.commit.is_some() {
                self.commit_rename(idx, vctx);
            } else if edit.cancel {
                self.rename = None;
            }
        }
        if self.gallery_names {
            let font = caption_font();
            if draw_name {
                let name = elide(ui, &entry.name, max_w, font.clone());
                ui.painter().text(
                    Pos2::new(card.center().x, y + 7.0),
                    Align2::CENTER_CENTER,
                    name,
                    font,
                    theme::text(),
                );
            }
            y += CAPTION_STEP;
        }
        if self.gallery_dims {
            let size = if !entry.is_dir && entry.is_image() {
                probe_image_size(&entry.path)
            } else {
                None
            };
            let caption = if entry.is_dir {
                String::new()
            } else {
                dims_caption(size)
            };
            if !caption.is_empty() {
                // The size line is a caption like the name above it: same
                // font, same size, same colour, one caption step below.
                let max_w = (card.width() - 4.0).max(18.0);
                let font = caption_font();
                ui.painter().text(
                    Pos2::new(card.center().x, y + 7.0),
                    Align2::CENTER_CENTER,
                    elide(ui, &caption, max_w, font.clone()),
                    font,
                    caption_colour(false),
                );
            }
        }
    }
}

/// Mask the four corners of a drawn picture with `bg` so it looks rounded.
///
/// egui draws a texture as a plain rectangle, and the `image` crate's thumbnails
/// have opaque corners; masking them in the colour actually underneath (the
/// card's backing, or the viewer's near-black) is both exact and cheap. Each
/// corner is a fan of triangles from the outer corner around a quarter circle.
pub fn round_picture(painter: &egui::Painter, rect: Rect, radius: f32, bg: Color32) {
    let r = radius
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0)
        .max(0.0);
    if r < 0.5 {
        return;
    }
    let corners = [
        (
            rect.left_top(),
            Pos2::new(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
        ),
        (
            rect.right_top(),
            Pos2::new(rect.right() - r, rect.top() + r),
            -std::f32::consts::FRAC_PI_2,
        ),
        (
            rect.right_bottom(),
            Pos2::new(rect.right() - r, rect.bottom() - r),
            0.0,
        ),
        (
            rect.left_bottom(),
            Pos2::new(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
        ),
    ];
    const STEPS: usize = 7;
    for (corner, centre, start) in corners {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(corner, bg);
        for i in 0..=STEPS {
            let a = start + std::f32::consts::FRAC_PI_2 * (i as f32 / STEPS as f32);
            let p = Pos2::new(centre.x + r * a.cos(), centre.y + r * a.sin());
            mesh.colored_vertex(p, bg);
            if i > 0 {
                mesh.add_triangle(0, i as u32, i as u32 + 1);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// What drawing the prompt block produced: the message a button wants shown in
/// the status line, and where the selectable prompt text was drawn (the
/// self-check drags across it to prove the text really can be selected).
#[derive(Default)]
pub struct PromptUi {
    pub message: Option<String>,
    pub field: Option<egui::Rect>,
    /// The visible part of the prompt box, which is shorter than `field` when
    /// the prompt is long enough to scroll.
    pub view: Option<egui::Rect>,
    /// The selection the person made, as character indices into the prompt.
    pub selection: Option<(usize, usize)>,
    /// How far the prompt box is scrolled, in pixels.
    pub scroll: f32,
    /// True when the block was folded away this frame: no fields, no buttons and
    /// no text were drawn, only the title row and one faint line of the prompt.
    pub collapsed: bool,
    /// Where the title row was drawn, so a check can click it.
    pub header: Option<egui::Rect>,
}

/// How tall the block's title row is — the row the person clicks to fold the
/// prompt away and to bring it back.
pub const PROMPT_HEADER_H: f32 = 22.0;

/// The picture details panel's own text scale, which Ctrl and the wheel set
/// while the pointer is over the panel. 1.0 is the designed size; the panel
/// widens with the words, so text never grows into a fixed 312 px column.
pub const INFO_SCALE_MIN: f32 = 0.8;
pub const INFO_SCALE_MAX: f32 = 2.4;
pub const INFO_SCALE_STEP: f32 = 1.12;
pub const INFO_SCALE_DEFAULT: f32 = 1.0;
/// The details panel's width at scale 1.0. The words scale from here.
pub const INFO_PANEL_W: f32 = 340.0;

/// Where the picture viewer's details panel sits: the right-hand side of the
/// canvas, `INFO_PANEL_W × scale` wide, never wider than 70 % of the canvas or
/// narrower than it needs to be for the scale. One function, so the drawing and
/// the wheel that scales it cannot disagree about the area they cover.
pub fn info_panel_rect(canvas: Rect, scale: f32) -> Rect {
    let scale = if scale.is_finite() {
        scale.clamp(INFO_SCALE_MIN, INFO_SCALE_MAX)
    } else {
        1.0
    };
    let margin = 10.0;
    let w = (INFO_PANEL_W * scale).min((canvas.width() - 2.0 * margin).max(180.0));
    Rect::from_min_max(
        Pos2::new(canvas.right() - w - margin, canvas.top() + margin),
        Pos2::new(canvas.right() - margin, canvas.bottom() - margin),
    )
}

/// The title row of the prompt block: a fold arrow that points down while the
/// block is open and right while it is folded, the word "Prompt", and the name
/// of the tool that wrote the recipe on the right. The whole row is one hit
/// target, so a click anywhere on it folds or unfolds the block.
///
/// Returns true when the person clicked it, and where the row was drawn.
fn prompt_header(ui: &mut egui::Ui, open: bool, source: Option<&str>) -> (bool, egui::Rect) {
    prompt_header_scaled(ui, open, source, 1.0, "Prompt")
}

/// The same title row at `scale` — the details panel's own text scale, so the
/// row grows with the words beside it instead of staying 22 px under 20 px
/// type.
fn prompt_header_scaled(
    ui: &mut egui::Ui,
    open: bool,
    source: Option<&str>,
    scale: f32,
    title: &str,
) -> (bool, egui::Rect) {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), PROMPT_HEADER_H * scale),
        Sense::click(),
    );
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), theme::header_bg());
    }
    // The arrow: a small solid triangle, filled while open and pointing right
    // while folded, the way a fold arrow reads everywhere else in this build.
    let c = Pos2::new(rect.left() + 9.0 * scale, rect.center().y);
    let s = 4.0 * scale;
    let arrow = if open {
        vec![
            Pos2::new(c.x - s, c.y - s * 0.55),
            Pos2::new(c.x + s, c.y - s * 0.55),
            Pos2::new(c.x, c.y + s * 0.75),
        ]
    } else {
        vec![
            Pos2::new(c.x - s * 0.55, c.y - s),
            Pos2::new(c.x + s * 0.75, c.y),
            Pos2::new(c.x - s * 0.55, c.y + s),
        ]
    };
    ui.painter()
        .add(egui::Shape::convex_polygon(arrow, theme::text_dim(), Stroke::NONE));
    ui.painter().text(
        Pos2::new(rect.left() + 22.0 * scale, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.0 * scale),
        theme::text(),
    );
    if let Some(src) = source {
        ui.painter().text(
            Pos2::new(rect.right() - 2.0, rect.center().y),
            Align2::RIGHT_CENTER,
            src,
            FontId::proportional(9.5 * scale),
            theme::text_faint(),
        );
    }
    let hit = resp
        .on_hover_text(if open {
            "Fold the prompt away — it is not needed all the time"
        } else {
            "Show the prompt"
        })
        .clicked();
    (hit, rect)
}

/// The prompt block shared by the viewer's side panel and the information panel:
/// the fields first (Steps, Sampler, Seed…), then the prompt itself in a
/// read-only box whose text can be selected with the mouse and copied with
/// Ctrl+C, then the negative prompt, then where it came from.
///
/// Added feature: the whole block folds away behind its title row, and `open`
/// is the person's own choice, kept between runs. While folded only the title
/// row and one faint line of the prompt are drawn, so the picture and the rest
/// of the panel get the room back.
/// The prompt block the picture viewer's details panel shows: the settings
/// first, then the prompt itself in a read-only box whose text can be selected
/// with the mouse and copied with Ctrl+C, then the negative prompt, then where
/// it came from. One scale for the lot — `prompt_panel_scaled` is the same
/// block at a chosen text size, which is what Ctrl+wheel over the panel sets.
pub fn prompt_panel(
    ui: &mut egui::Ui,
    meta: Option<&crate::imagemeta::ImageMeta>,
    picture: Option<&Path>,
    open: &mut bool,
) -> PromptUi {
    prompt_panel_scaled(ui, meta, picture, open, 1.0, false)
}

/// The block as the picture viewer's details panel draws it: at `scale`, with
/// the prompt and the negative prompt laid out at their full height instead of
/// in their own little scroll boxes. The panel has one scroll bar of its own,
/// and this is what lets that bar reach the end of a long prompt.
pub fn prompt_panel_filled(
    ui: &mut egui::Ui,
    meta: Option<&crate::imagemeta::ImageMeta>,
    picture: Option<&Path>,
    open: &mut bool,
    scale: f32,
) -> PromptUi {
    prompt_panel_scaled(ui, meta, picture, open, scale, true)
}

/// The same block with its words at `scale`. The file view's information panel
/// asks for 1.0; the picture viewer passes the factor it keeps with the Ctrl
/// and the wheel, and draws the block inside its own scroll area so a long
/// prompt is reached by that one scroll bar rather than a second one inside it.
pub fn prompt_panel_scaled(
    ui: &mut egui::Ui,
    meta: Option<&crate::imagemeta::ImageMeta>,
    picture: Option<&Path>,
    open: &mut bool,
    scale: f32,
    fill: bool,
) -> PromptUi {
    let scale = if scale.is_finite() {
        scale.clamp(INFO_SCALE_MIN, INFO_SCALE_MAX)
    } else {
        1.0
    };
    let mut out = PromptUi::default();
    let source = meta.map(|m| m.source.clone());
    // The viewer's panel holds the settings too, so its title row says so; the
    // file view's information panel is the same block under its own name.
    let title = if fill { "Prompt & settings" } else { "Prompt" };
    let (clicked, header_rect) = prompt_header_scaled(ui, *open, source.as_deref(), scale, title);
    out.header = Some(header_rect);
    if clicked {
        *open = !*open;
        out.message = Some(if *open {
            "Prompt shown.".to_string()
        } else {
            "Prompt folded away.".to_string()
        });
    }
    out.collapsed = !*open;
    if !*open {
        // One faint line of the prompt stays behind, so a folded block still
        // says which picture it belongs to without taking the panel over.
        if let Some(m) = meta {
            let first = m.prompt_only().lines().next().unwrap_or("").trim().to_string();
            if !first.is_empty() {
                let w = (ui.available_width() - 24.0).max(40.0);
                ui.label(
                    egui::RichText::new(elide(ui, &first, w, FontId::proportional(10.5 * scale)))
                        .size(10.5 * scale)
                        .color(theme::text_faint()),
                );
            }
        }
        ui.add_space(2.0);
        return out;
    }
    ui.add_space(2.0);
    let Some(m) = meta else {
        ui.label(
            egui::RichText::new("No generation prompt is stored in this picture.")
                .size(11.5 * scale)
                .color(theme::text_dim()),
        );
        ui.label(
            egui::RichText::new("Pictures made by common text-to-image tools carry theirs; photos usually do not.")
                .size(10.5 * scale)
                .color(theme::text_faint()),
        );
        return out;
    };

    // The prompt text is needed by the buttons (Select all needs its length)
    // and by the block itself, so it is gathered once.
    let text = m.prompt_only();

    // Four ways out of the block: the whole prompt selected, the prompt alone,
    // the whole recipe, or a text file beside the picture.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0 * scale;
        if ui
            .add(egui::Button::new(
                egui::RichText::new("Select all").size(10.5 * scale),
            ).small())
            .on_hover_text("Select the whole prompt, so it can be read through before copying")
            .clicked()
        {
            crate::selectable::select_all(
                ui.ctx(),
                egui::Id::new("prompt-selectable-text"),
                text.chars().count(),
            );
            out.message = Some("The whole prompt is selected — Ctrl+C copies it.".to_string());
        }
        if ui
            .add(egui::Button::new(
                egui::RichText::new("Copy prompt").size(10.5 * scale),
            ).small())
            .on_hover_text("Copy the prompt on its own")
            .clicked()
        {
            ui.ctx().copy_text(text.clone());
            out.message = Some("Prompt copied to the clipboard.".to_string());
        }
        if ui
            .add(egui::Button::new(
                egui::RichText::new("Copy all").size(10.5 * scale),
            ).small())
            .on_hover_text("Copy the prompt, the negative prompt and the settings")
            .clicked()
        {
            ui.ctx().copy_text(m.recipe_text());
            out.message = Some("Prompt, negative prompt and settings copied.".to_string());
        }
        if ui
            .add(egui::Button::new(egui::RichText::new("Save").size(10.5 * scale)).small())
            .on_hover_text("Save the prompt in a text file next to the picture")
            .clicked()
        {
            match picture {
                Some(p) => match m.save_beside(p) {
                    Ok(written) => {
                        out.message = Some(format!(
                            "Saved {} beside the picture.",
                            written
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| "the prompt".into())
                        ))
                    }
                    Err(e) => out.message = Some(format!("Could not save the prompt: {e}")),
                },
                None => out.message = Some("Saving needs a picture on disk.".to_string()),
            }
        }
    });

    // The settings, as a card rather than a stack of plain lines: one measured
    // label column, one value column that wraps instead of eliding, a hairline
    // between rows. A model name is often longer than the panel is wide, and
    // cutting it is exactly what "all the settings" is not.
    if !m.fields.is_empty() {
        ui.add_space(6.0 * scale);
        settings_heading(ui, "Settings", scale);
        settings_card(ui, &m.fields, scale);
    }

    // The prompt sits in a block that lays the whole text out. In the details
    // panel it is laid out at its full height — the panel has a scroll bar of
    // its own — so no part of a long prompt is out of reach.
    ui.add_space(6.0 * scale);
    settings_heading(ui, "Prompt", scale);
    let block = crate::selectable::text_block_scaled(
        ui,
        egui::Id::new("prompt-selectable-text"),
        &text,
        if fill { None } else { Some(150.0 * scale) },
        11.5 * scale,
    );
    out.field = Some(block.rect);
    out.view = Some(block.view);
    out.selection = block.selection;
    out.scroll = block.scroll;
    ui.label(
        egui::RichText::new(
            "Drag to select — the box scrolls when the drag reaches its edge. Ctrl+A selects all, Ctrl+C copies, Shift+click extends.",
        )
        .size(9.5 * scale)
        .color(theme::text_faint()),
    );

    if let Some(neg) = &m.negative {
        ui.add_space(6.0 * scale);
        settings_heading(ui, "Negative prompt", scale);
        crate::selectable::text_block_scaled(
            ui,
            egui::Id::new("negative-prompt-selectable-text"),
            neg,
            if fill { None } else { Some(96.0 * scale) },
            11.5 * scale,
        );
    }
    out
}

/// A section name over a block in the details panel: small, spaced, faint, so
/// the eye finds "Settings" and "Prompt" without them competing with the text.
fn settings_heading(ui: &mut egui::Ui, text: &str, scale: f32) {
    ui.label(
        egui::RichText::new(text.to_ascii_uppercase())
            .size(9.5 * scale)
            .color(theme::text_faint()),
    );
    ui.add_space(1.0 * scale);
}

/// The generation settings as a card: a dim label column and a value column,
/// both measured, wrapping rather than eliding, with a hairline between rows.
fn settings_card(ui: &mut egui::Ui, fields: &[(String, String)], scale: f32) {
    if fields.is_empty() {
        return;
    }
    let pad = 8.0 * scale;
    let gap = 12.0 * scale;
    let row_gap = 5.0 * scale;
    let label_font = FontId::proportional(10.5 * scale);
    let value_font = FontId::proportional(11.5 * scale);
    let w = ui.available_width().max(60.0);
    // The label column is as wide as the longest label at this size, so values
    // line up and a two-word label ("CFG scale") still fits whole.
    let label_w = fields
        .iter()
        .map(|(k, _)| {
            ui.painter()
                .layout_no_wrap(k.clone(), label_font.clone(), theme::text_dim())
                .size()
                .x
        })
        .fold(0.0_f32, f32::max)
        + gap;
    let value_w = (w - 2.0 * pad - label_w).max(48.0);
    let mut laid: Vec<(std::sync::Arc<egui::Galley>, std::sync::Arc<egui::Galley>)> =
        Vec::with_capacity(fields.len());
    let mut content = 0.0;
    for (k, v) in fields {
        let lg = ui
            .painter()
            .layout_no_wrap(k.clone(), label_font.clone(), theme::text_dim());
        let vg = ui
            .painter()
            .layout(v.clone(), value_font.clone(), theme::text(), value_w);
        content += lg.size().y.max(vg.size().y) + row_gap;
        laid.push((lg, vg));
    }
    content -= row_gap;
    let height = content + 2.0 * pad;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, theme::c(33, 37, 40));
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, theme::separator()),
        egui::StrokeKind::Inside,
    );
    let mut y = rect.top() + pad;
    let n = laid.len();
    for (i, (lg, vg)) in laid.into_iter().enumerate() {
        let row_h = lg.size().y.max(vg.size().y);
        painter.galley(
            Pos2::new(rect.left() + pad, y + (row_h - lg.size().y) * 0.5),
            lg,
            theme::text_dim(),
        );
        painter.galley(
            Pos2::new(rect.left() + pad + label_w, y + (row_h - vg.size().y) * 0.5),
            vg,
            theme::text(),
        );
        y += row_h;
        if i + 1 < n {
            y += row_gap;
            painter.line_segment(
                [
                    Pos2::new(rect.left() + pad, y - row_gap * 0.5),
                    Pos2::new(rect.right() - pad, y - row_gap * 0.5),
                ],
                Stroke::new(1.0, theme::separator()),
            );
        }
    }
}

/// Shorten a name to `max_w` with an ellipsis, measured with the same font it
/// is drawn in.
fn elide(ui: &egui::Ui, text: &str, max_w: f32, font: FontId) -> String {
    let painter = ui.painter();
    let full = painter.layout_no_wrap(text.to_owned(), font.clone(), theme::text());
    if full.size().x <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut trial = out.clone();
        trial.push(ch);
        trial.push('…');
        let w = painter
            .layout_no_wrap(trial.clone(), font.clone(), theme::text())
            .size()
            .x;
        if w > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

// ---------------------------------------------------------------------------
// The full-window viewer
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CompareMode {
    Side,
    Split,
    Overlay,
}

impl CompareMode {
    pub fn label(self) -> &'static str {
        match self {
            CompareMode::Side => "Side",
            CompareMode::Split => "Split",
            CompareMode::Overlay => "Overlay",
        }
    }
    /// Compare is chosen by name rather than by mark: "side", "split" and
    /// "overlay" are the browser's own words for the three.
    pub fn glyph(self) -> &'static str {
        ""
    }
}

/// Whether the two pictures share one framing. In Split and Overlay the pair is
/// drawn in one frame, so they are always locked together; Side mode is the only
/// one with a Sync switch of its own — the browser's `isCompareSynced` returns
/// true for split and overlay whatever that switch says.
pub fn compare_synced(mode: CompareMode, sync: bool) -> bool {
    !matches!(mode, CompareMode::Side) || sync
}

/// One wheel notch reaches the window as two line events, a press and a
/// release, a few milliseconds apart. Without a guard each notch was counted
/// twice: two notches of a real wheel ran the zoom to 146 % instead of 121 %.
pub const WHEEL_DUPLICATE_S: f64 = 0.02;

/// A picture's wheel state: the remainder of a partial notch, and when the last
/// notch was counted, so the second half of a notch is not counted again.
#[derive(Default, Clone, Copy)]
pub struct Wheel {
    acc: f32,
    last_time: f64,
    last_dir: f32,
}

impl Wheel {
    pub fn reset(&mut self) {
        self.acc = 0.0;
        self.last_time = 0.0;
        self.last_dir = 0.0;
    }

    /// How many zoom steps this frame's wheel events are worth.
    pub fn steps(&mut self, time: f64, units: f32) -> i32 {
        if units.abs() < 1.0 {
            return 0;
        }
        let dir = if units > 0.0 { 1.0 } else { -1.0 };
        let repeat = self.last_dir == dir && (time - self.last_time) < WHEEL_DUPLICATE_S;
        self.last_time = time;
        self.last_dir = dir;
        if repeat {
            return 0;
        }
        crate::state::wheel_zoom_steps(&mut self.acc, units)
    }
}

pub struct Compare {
    pub a: PathBuf,
    pub b: PathBuf,
    pub mode: CompareMode,
    pub opacity: u8,
    pub sync: bool,
    pub zoom_b: f32,
    pub pan_b: Vec2,
    pub split_at: f32,
    /// The right-hand picture's own wheel state while Sync is off.
    pub wheel_b: Wheel,
}

pub struct Slide {
    pub interval: f32,
    pub fade: bool,
    pub next_at: Instant,
    pub started: Instant,
}

impl Slide {
    pub fn new(interval: f32) -> Self {
        Self {
            interval: clamp_slide(interval),
            fade: true,
            next_at: Instant::now() + Duration::from_secs_f32(clamp_slide(interval)),
            started: Instant::now(),
        }
    }

    /// A show that starts the way the person last left it: their interval
    /// (1.5 s until they change it) and their fade switch.
    pub fn remembered(interval: f32, fade: bool) -> Self {
        let mut slide = Self::new(interval);
        slide.fade = fade;
        slide
    }

    /// Whether a picture is due. Returns it so the caller advances by one.
    pub fn tick(&mut self, now: Instant) -> bool {
        if now >= self.next_at {
            let step = Duration::from_secs_f32(self.interval);
            self.next_at = now + step;
            true
        } else {
            false
        }
    }
}

/// Added feature (the person's request): the picture viewer opens as a window
/// of its own — a real top-level window the window manager can move to another
/// monitor and tile beside another — and several pictures can be open at once,
/// each in its own window, so two of them can be lined up side by side by hand.
pub const VIEWER_MIN_W: f32 = 420.0;
pub const VIEWER_MIN_H: f32 = 300.0;
/// How far each further window is stepped down and right from the one before,
/// so a second window does not land exactly on top of the first.
pub const VIEWER_CASCADE: f32 = 30.0;
/// The viewer's top bar: one row of controls at VIEWER_TOP_H, and below
/// VIEWER_TOP_WRAP_W of window width the controls move onto a second line
/// instead of overlapping the file name.
pub const VIEWER_TOP_H: f32 = 46.0;
pub const VIEWER_TOP_WRAP_W: f32 = 760.0;

/// How tall the top bar is for a window of this width: two rows of controls
/// when it is too narrow for one.
pub fn viewer_top_height(width: f32) -> f32 {
    if width < VIEWER_TOP_WRAP_W {
        VIEWER_TOP_H * 2.0
    } else {
        VIEWER_TOP_H
    }
}

/// Where a newly opened viewer window first appears: a comfortable floating
/// size centred on the main window, each further window stepped down and right
/// so a second one lands beside the first rather than exactly on top of it.
pub fn default_viewer_rect(screen: Rect, slot: usize) -> Rect {
    let min_w = VIEWER_MIN_W.min(screen.width());
    let min_h = VIEWER_MIN_H.min(screen.height());
    let w = (screen.width() * 0.78).clamp(min_w, 1200.0).min(screen.width());
    let h = (screen.height() * 0.80).clamp(min_h, 900.0).min(screen.height());
    let step = (slot % 6) as f32 * VIEWER_CASCADE;
    let pos = Pos2::new(
        screen.center().x - w * 0.5 + step,
        screen.center().y - h * 0.5 + step,
    );
    clamp_viewer_rect(Rect::from_min_size(pos, Vec2::new(w, h)), screen)
}

/// Keep a viewer window's remembered place on screen and no smaller than its
/// minimum, so a window reopened there is always reachable.
pub fn clamp_viewer_rect(rect: Rect, screen: Rect) -> Rect {
    let min_w = VIEWER_MIN_W.min(screen.width());
    let min_h = VIEWER_MIN_H.min(screen.height());
    let w = rect.width().clamp(min_w, screen.width());
    let h = rect.height().clamp(min_h, screen.height());
    let min_x = screen.left() - w + 80.0;
    let max_x = screen.right() - 80.0;
    let min_y = screen.top();
    let max_y = screen.bottom() - 60.0;
    let x = rect.left().clamp(min_x, max_x.max(min_x));
    let y = rect.top().clamp(min_y, max_y.max(min_y));
    Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
}

pub struct Viewer {
    /// Unique id of this window, for its egui Area and its resize handles.
    pub id: u64,
    /// This window's remembered place and size; `Rect::NOTHING` until the first
    /// frame gives it a default. Updated from the window manager every frame.
    pub rect: Rect,
    /// The title last sent to the window manager, so it follows the picture.
    pub title: String,
    /// Whether the window has been created yet: its place and size are given to
    /// the window manager once, on the frame it opens. Repeating them every
    /// frame made the window walk across the desktop, since the place read back
    /// from the window manager includes its frame and was fed back in as the
    /// window's own corner.
    pub placed: bool,
    pub dir: PathBuf,
    pub items: Vec<PathBuf>,
    pub index: usize,
    pub zoom: f32,
    pub pan: Vec2,
    /// Fit the picture to the window rather than showing it at its own size.
    pub fit: bool,
    /// Wheel state: the remainder of a partial notch and the notch guard.
    pub wheel: Wheel,
    pub show_info: bool,
    pub slide: Option<Slide>,
    pub compare: Option<Compare>,
    /// When the picture on screen changed, so it can fade in over 300 ms.
    pub shown_at: Instant,
    pub show_help: bool,
    /// Fill the screen: on when the viewer was started as a slideshow, and
    /// switchable with F. `fullscreen_done` is what the window has been told, so
    /// the command is sent once per change rather than every frame.
    pub fullscreen: bool,
    pub fullscreen_done: bool,
    /// The prompt read for the picture on screen, with the path it belongs to.
    pub meta: Option<(PathBuf, Option<crate::imagemeta::ImageMeta>)>,
    /// The details panel's own text scale: set with Ctrl and the wheel while
    /// the pointer is over it, kept in the settings between runs.
    pub info_scale: f32,
    /// The panel's wheel state, kept apart from the picture's so scaling the
    /// words and zooming the picture cannot eat each other's notches.
    pub info_wheel: Wheel,
    /// The pane size and picture pixel size last drawn, so the zoom buttons and
    /// keys can move the real scale by fixed one-percentage-point steps.
    pub last_pane: Vec2,
    pub last_src: [usize; 2],
    /// The window's pixels-per-point on the last frame (2.0 on a 200 % display),
    /// so the percentage read-out and the ±1 % zoom steps speak in real screen
    /// pixels: 100 % is the picture at its own size, no zoom.
    pub last_ppp: f32,
    /// Width each wrapped top row measured on the last frame, and the bottom
    /// row's, so the next frame can centre it without drawing it twice.
    pub top_row_w: [f32; 2],
    pub bottom_row_w: f32,
}

impl Viewer {
    pub fn new(dir: PathBuf, items: Vec<PathBuf>, index: usize, play: bool) -> Self {
        let mut v = Self {
            id: 0,
            rect: Rect::NOTHING,
            title: String::new(),
            placed: false,
            dir,
            items,
            index,
            zoom: 1.0,
            pan: Vec2::ZERO,
            fit: true,
            wheel: Wheel::default(),
            show_info: false,
            slide: None,
            compare: None,
            shown_at: Instant::now(),
            show_help: false,
            fullscreen: play,
            fullscreen_done: false,
            meta: None,
            info_scale: INFO_SCALE_DEFAULT,
            info_wheel: Wheel::default(),
            last_pane: Vec2::ZERO,
            last_src: [0, 0],
            last_ppp: 1.0,
            top_row_w: [0.0; 2],
            bottom_row_w: 0.0,
        };
        if play {
            v.slide = Some(Slide::new(SLIDE_DEFAULT));
        }
        v
    }

    /// Read the recipe of the picture on screen, once per picture rather than
    /// once per frame.
    ///
    /// This deliberately leaves `show_info` alone. The details panel used to
    /// open itself the first time a picture carrying a prompt came up; the
    /// person asked for it to be closed by default, so the panel now only ever
    /// opens from the info button in the bar, the I key, or the Pictures menu.
    pub fn sync_meta(&mut self) {
        if let Some(path) = self.current().cloned() {
            if !matches!(&self.meta, Some((p, _)) if *p == path) {
                self.meta = Some((path.clone(), crate::imagemeta::read(&path)));
            }
        }
    }

    pub fn current(&self) -> Option<&PathBuf> {
        self.items.get(self.index)
    }

    pub fn name(&self) -> String {
        self.current()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "No picture".to_string())
    }

    pub fn step(&mut self, delta: i32) {
        if self.items.is_empty() {
            return;
        }
        let n = self.items.len() as i32;
        let target = (((self.index as i32 + delta) % n + n) % n) as usize;
        self.go_to(target);
    }

    /// Jump to one picture by its place in the strip: Home takes the first and
    /// End the last, the way they do in every other viewer. Unlike `step` this
    /// does not wrap, and a place past the end is the last picture rather than an
    /// empty pane.
    pub fn jump(&mut self, index: usize) {
        if self.items.is_empty() {
            return;
        }
        let target = index.min(self.items.len() - 1);
        self.go_to(target);
    }

    /// Put one picture on screen and reset what belongs to the picture: zoom,
    /// pan and the slideshow's next tick.
    fn go_to(&mut self, index: usize) {
        let n = self.items.len() as i32;
        self.index = index;
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.fit = true;
        self.wheel.reset();
        self.shown_at = Instant::now();
        if let Some(slide) = self.slide.as_mut() {
            slide.next_at = Instant::now() + Duration::from_secs_f32(slide.interval);
        }
        // Paging while a comparison is open moves the pair with the folder, so
        // the names under the pictures keep naming the pictures above them.
        if self.compare.is_some() {
            let a = self.current().cloned().unwrap_or_default();
            let b = self
                .items
                .get((self.index + 1) % n.max(1) as usize)
                .cloned()
                .unwrap_or_else(|| a.clone());
            if let Some(cmp) = self.compare.as_mut() {
                cmp.a = a;
                cmp.b = b;
                cmp.zoom_b = 1.0;
                cmp.pan_b = Vec2::ZERO;
                cmp.wheel_b.reset();
            }
        }
    }

    /// One zoom step from the buttons or the keyboard. While the pair is synced
    /// the partner keeps the same framing, so turning Sync off later starts from
    /// where the two already are.
    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom = zoom_step(self.zoom, factor);
        self.fit = false;
        let (z, p) = (self.zoom, self.pan);
        if let Some(cmp) = self.compare.as_mut() {
            if compare_synced(cmp.mode, cmp.sync) {
                cmp.zoom_b = z;
                cmp.pan_b = p;
            }
        }
    }

    /// One click of + or − moves the real on-screen scale by one percentage
    /// point of the picture's own pixels, not by a multiplicative step: the
    /// read-out in the bar goes 100 % → 101 % whatever the fit scale is. The
    /// wheel is left to make the bigger leaps.
    pub fn zoom_by_points(&mut self, direction: f32) {
        let (pane, src) = (self.last_pane, self.last_src);
        if src[0] == 0 || src[1] == 0 || pane.x <= 0.0 || pane.y <= 0.0 {
            // The picture has not been drawn yet: fall back to the step so the
            // key is never lost.
            let factor = if direction > 0.0 { 1.0 + ZOOM_POINT_STEP } else { 1.0 / (1.0 + ZOOM_POINT_STEP) };
            self.zoom_by(factor);
            return;
        }
        let fit = (pane.x / src[0] as f32).min(pane.y / src[1] as f32) * self.last_ppp.max(0.01);
        if fit <= 0.0 {
            return;
        }
        let shown = if self.fit { fit } else { fit * self.zoom };
        let want = (shown + direction * ZOOM_POINT_STEP).max(ZOOM_POINT_STEP);
        self.zoom = clamp_zoom(want / fit);
        self.fit = false;
        let (z, p) = (self.zoom, self.pan);
        if let Some(cmp) = self.compare.as_mut() {
            if compare_synced(cmp.mode, cmp.sync) {
                cmp.zoom_b = z;
                cmp.pan_b = p;
            }
        }
    }

    /// Show the picture at its own size: one picture pixel per screen pixel
    /// (100 % in the bar), whatever the display's scale factor. Works from
    /// what was drawn last frame, like `zoom_by_points`.
    pub fn zoom_to_actual(&mut self) {
        let (pane, src, ppp) = (self.last_pane, self.last_src, self.last_ppp.max(0.01));
        if src[0] == 0 || src[1] == 0 || pane.x <= 0.0 || pane.y <= 0.0 {
            self.fit = false;
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
            return;
        }
        let fit = (pane.x / src[0] as f32).min(pane.y / src[1] as f32) * ppp;
        if fit <= 0.0 {
            return;
        }
        self.zoom = clamp_zoom((1.0 / fit).max(ZOOM_MIN));
        self.pan = Vec2::ZERO;
        self.fit = false;
        self.wheel.reset();
        let (z, p) = (self.zoom, self.pan);
        if let Some(cmp) = self.compare.as_mut() {
            if compare_synced(cmp.mode, cmp.sync) {
                cmp.zoom_b = z;
                cmp.pan_b = p;
            }
        }
    }

    /// Back to Fit and the middle of the pane — both pictures when a
    /// comparison is open.
    pub fn reset_zoom(&mut self) {
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.fit = true;
        self.wheel.reset();
        if let Some(cmp) = self.compare.as_mut() {
            cmp.zoom_b = 1.0;
            cmp.pan_b = Vec2::ZERO;
            cmp.wheel_b.reset();
        }
    }

    /// The pair to compare: what was asked for, or this picture against the next
    /// one round the folder.
    pub fn start_compare(&mut self) -> bool {
        if self.items.len() < 2 {
            return false;
        }
        let a = self.current().cloned().unwrap_or_default();
        let b = self
            .items
            .get((self.index + 1) % self.items.len())
            .cloned()
            .unwrap_or_else(|| a.clone());
        self.compare = Some(Compare {
            a,
            b,
            mode: CompareMode::Side,
            opacity: OPACITY_DEFAULT,
            sync: true,
            zoom_b: 1.0,
            pan_b: Vec2::ZERO,
            split_at: 0.5,
            wheel_b: Wheel::default(),
        });
        self.slide = None;
        true
    }

    /// The title of the window this viewer opens: the picture on screen and the
    /// app's name, so the task switcher and the title bar say what is inside.
    pub fn window_title(&self) -> String {
        format!("{} — DolphinCraft Picture Viewer", self.name())
    }

    /// Keys the viewer window owns while it has the keyboard: arrows page,
    /// Space plays, + and − zoom, Esc closes. Returned rather than applied so
    /// the caller can toast and write the settings.
    pub fn handle_keys(
        &mut self,
        ctx: &egui::Context,
        saved_slide: f32,
        saved_fade: bool,
    ) -> ViewerKeys {
        let mut out = ViewerKeys::default();
        let mut want_prompt = false;
        ctx.input_mut(|i| {
            use egui::Key;
            if i.consume_key(egui::Modifiers::NONE, Key::Escape) {
                out.close = true;
            }
            if i.consume_key(egui::Modifiers::NONE, Key::ArrowRight) {
                self.step(1);
            }
            if i.consume_key(egui::Modifiers::NONE, Key::ArrowLeft) {
                self.step(-1);
            }
            // The four keys every picture viewer has: Page Down and Page Up are
            // one picture on, one picture back (the arrows without the wrap),
            // and Home and End take the first and the last picture of the strip.
            if i.consume_key(egui::Modifiers::NONE, Key::PageDown) {
                self.step(1);
            }
            if i.consume_key(egui::Modifiers::NONE, Key::PageUp) {
                self.step(-1);
            }
            if i.consume_key(egui::Modifiers::NONE, Key::Home) {
                self.jump(0);
            }
            if i.consume_key(egui::Modifiers::NONE, Key::End) {
                let last = self.items.len().saturating_sub(1);
                self.jump(last);
            }
            if i.consume_key(egui::Modifiers::NONE, Key::Space) {
                if self.slide.is_some() {
                    self.slide = None;
                } else {
                    self.slide = Some(Slide::remembered(saved_slide, saved_fade));
                }
            }
            if i.consume_key(egui::Modifiers::NONE, Key::Plus)
                || i.consume_key(egui::Modifiers::NONE, Key::Equals)
            {
                self.zoom_by_points(1.0);
            }
            if i.consume_key(egui::Modifiers::NONE, Key::Minus) {
                self.zoom_by_points(-1.0);
            }
            if i.consume_key(egui::Modifiers::NONE, Key::Num0) {
                self.reset_zoom();
            }
            if i.consume_key(egui::Modifiers::NONE, Key::Num1) {
                self.zoom_to_actual();
            }
            if i.consume_key(egui::Modifiers::NONE, Key::C) && !self.start_compare() {
                out.needs_two = true;
            }
            if i.consume_key(egui::Modifiers::NONE, Key::I) {
                self.show_info = !self.show_info;
            }
            if i.consume_key(egui::Modifiers::NONE, Key::P) {
                // P is "show me the prompt": with the details panel closed by
                // default the first press has to open it, or the key would do
                // nothing at all on a fresh picture.
                if self.show_info {
                    want_prompt = true;
                } else {
                    self.show_info = true;
                }
            }
            if i.consume_key(egui::Modifiers::NONE, Key::F) {
                self.fullscreen = !self.fullscreen;
            }
            if i.consume_key(egui::Modifiers::NONE, Key::Questionmark) {
                self.show_help = !self.show_help;
            }
        });
        out.want_prompt = want_prompt;
        out
    }
}

/// What one frame of the viewer's own keys asked for.
#[derive(Default, Clone, Copy)]
pub struct ViewerKeys {
    pub close: bool,
    pub needs_two: bool,
    pub want_prompt: bool,
}

/// The viewer's own drawing helpers, kept out of `impl App` so the borrow of the
/// viewer stays small.
fn bar_button(ui: &mut egui::Ui, glyph: &str, label: &str, active: bool) -> egui::Response {
    // The glyphs are drawn with the same little line-shapes the toolbar uses,
    // so no font is ever missing a symbol.
    let font = FontId::proportional(12.0);
    let text_w = if label.is_empty() {
        0.0
    } else {
        ui.painter()
            .layout_no_wrap(label.to_owned(), font.clone(), theme::text())
            .size()
            .x
    };
    let width = if glyph.is_empty() {
        text_w + 14.0
    } else {
        26.0 + if label.is_empty() { 0.0 } else { text_w + 4.0 }
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width.max(24.0), 22.0), Sense::click());
    let tint = if active {
        theme::on_band()
    } else if resp.hovered() {
        theme::text()
    } else {
        theme::text_dim()
    };
    if active || resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(3),
            if active {
                theme::row_sel_active()
            } else {
                theme::row_hover()
            },
        );
    }
    if active {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0, theme::accent()),
            egui::StrokeKind::Inside,
        );
    }
    if glyph.is_empty() {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            font,
            tint,
        );
    } else {
        let glyph_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 13.0, rect.center().y),
            Vec2::splat(18.0),
        );
        theme::draw_glyph(ui.painter(), glyph_rect, glyph, tint);
        if !label.is_empty() {
            ui.painter().text(
                Pos2::new(rect.left() + 24.0, rect.center().y),
                Align2::LEFT_CENTER,
                label,
                font,
                tint,
            );
        }
    }
    resp
}

impl crate::App {
    /// Open the viewer on a picture, with the pane's pictures as the run to page
    /// through.
    pub fn open_viewer(&mut self, path: &Path, play: bool) {
        // A picture already on show in one of the viewer windows: bring that
        // window to the front rather than opening a second copy of it. Any
        // other picture opens in a window of its own.
        if let Some(pos) = self
            .viewers
            .iter()
            .position(|v| v.current().map(|p| p.as_path()) == Some(path))
        {
            let v = self.viewers.remove(pos);
            self.viewers.push(v);
            return;
        }
        let pane = self.pane();
        let mut items = pane.gallery_images();
        if items.len() < 2 {
            // A picture named on the command line opens the viewer on the very
            // first frame, before the folder has been read, so the pane's list
            // holds nothing yet. Read the folder here instead: paging and the
            // comparison then have the whole set straight away.
            if let Some(dir) = path.parent() {
                let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_file()
                            && p.extension()
                                .map(|e| e.to_string_lossy().to_lowercase())
                                .map(|e| {
                                    matches!(
                                        e.as_str(),
                                        "png" | "jpg"
                                            | "jpeg"
                                            | "gif"
                                            | "bmp"
                                            | "webp"
                                            | "tif"
                                            | "tiff"
                                    )
                                })
                                .unwrap_or(false)
                    })
                    .collect();
                found.sort();
                if found.len() > items.len() {
                    items = found;
                }
            }
        }
        if items.is_empty() {
            items.push(path.to_path_buf());
        }
        let index = items.iter().position(|p| p == path).unwrap_or(0);
        let dir = pane.current_dir();
        // The interval and the fade come from the last time the person set them,
        // so a show starts the way they left it.
        let interval = clamp_slide(self.config.slide_secs);
        let fade = self.config.slide_fade;
        let mut viewer = Viewer::new(dir, items, index, play);
        viewer.id = self.next_viewer_id;
        self.next_viewer_id += 1;
        viewer.info_scale = clamp_info_scale(self.config.info_scale);
        if let Some(slide) = viewer.slide.as_mut() {
            slide.interval = interval;
            slide.fade = fade;
            slide.next_at = Instant::now() + Duration::from_secs_f32(interval);
        }
        self.viewers.push(viewer);
    }

    /// Draw every open viewer in a window of its own.
    ///
    /// Each viewer is an immediate viewport: a real top-level window with the
    /// window manager's own frame, so it can be dragged to another monitor, tiled
    /// beside another window, and closed with its own close button. The keyboard
    /// belongs to whichever viewer window is in front, because each viewport
    /// receives its own input.
    pub fn viewer_ui(&mut self, ctx: &egui::Context) {
        if self.viewers.is_empty() {
            return;
        }
        // Where a fresh window opens: centred on the main window's screen, so it
        // appears in front of the window the person is looking at.
        let main_screen = ctx
            .input(|i| {
                i.viewport()
                    .outer_rect
                    .map(|r| Rect::from_min_size(Pos2::ZERO, r.size()))
            })
            .unwrap_or_else(|| ctx.content_rect());
        // Starting a show from the bar uses the person's saved interval and
        // fade, the same ones the Space key and a fresh window use.
        let saved_slide = clamp_slide(self.config.slide_secs);
        let saved_fade = self.config.slide_fade;

        let mut i = 0;
        while i < self.viewers.len() {
            let mut viewer = self.viewers.remove(i);
            if !viewer.rect.is_positive() {
                viewer.rect = default_viewer_rect(main_screen, i);
            }
            let vid = egui::ViewportId::from_hash_of(("picture_viewer", viewer.id));
            let mut builder = egui::ViewportBuilder::default()
                .with_title(viewer.window_title())
                .with_min_inner_size([VIEWER_MIN_W, VIEWER_MIN_H])
                .with_app_id("dolphincraft-picture-viewer");
            // The place and size are the window manager's from here on: they are
            // handed over once, when the window is created, and never forced
            // again, so the window stays exactly where the person puts it.
            if !viewer.placed {
                builder = builder
                    .with_inner_size(viewer.rect.size())
                    .with_position(viewer.rect.min);
            }
            if viewer.fullscreen {
                builder = builder.with_fullscreen(true);
            }
            let mut closed = false;

            ctx.show_viewport_immediate(vid, builder, |vctx, _class| {
                viewer.placed = true;
                // The window manager's own close button.
                if vctx.input(|i| i.viewport().close_requested()) {
                    closed = true;
                }
                // "start full screen slideshow for images": the window is told
                // once per change, whether the viewer opened as a slideshow or
                // the person pressed F. Sending it every frame would make the
                // window manager flap.
                if viewer.fullscreen != viewer.fullscreen_done {
                    vctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                        viewer.fullscreen,
                    ));
                    viewer.fullscreen_done = viewer.fullscreen;
                }
                // The title bar names the picture on screen, so paging renames
                // the window too.
                let title = viewer.window_title();
                if title != viewer.title {
                    vctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
                    viewer.title = title;
                }

                // Keys the viewer window owns while it has the keyboard.
                let keys = viewer.handle_keys(vctx, saved_slide, saved_fade);
                if keys.needs_two {
                    self.toast("A comparison needs two pictures in this folder.");
                }
                if keys.close {
                    closed = true;
                }
                // Added feature: P folds the prompt block in the viewer's side
                // panel away and brings it back, the same switch its title row
                // offers.
                if keys.want_prompt {
                    self.config.prompt_open = !self.config.prompt_open;
                    self.config_dirty = true;
                    let word = if self.config.prompt_open {
                        "shown"
                    } else {
                        "folded away"
                    };
                    self.toast(&format!("Prompt {word}."));
                }

                // "extract meta data from prompt": the picture's own recipe is
                // read when it comes up, but the details panel that shows it
                // stays closed until the person asks for it.
                viewer.sync_meta();

                let now = Instant::now();
                let mut close = false;
                let mut open_compare_with_next = false;
                let mut want_compare_close = false;
                let mut want_swap = false;
                let mut wanted_mode: Option<CompareMode> = None;
                let mut prompt_message: Option<String> = None;
                // Added feature: the prompt block folds away, and the choice is
                // kept between runs. Taken out of the config here so the
                // viewer's own borrow below stays clean, and put back when the
                // frame is over.
                let mut prompt_open = self.config.prompt_open;
                // Keep the frame clock ticking while a slideshow runs or a fade
                // is under way.
                let mut slide_due = false;
                let mut fade = false;
                if let Some(s) = viewer.slide.as_ref() {
                    fade = s.fade;
                }

                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(vctx, |ui| {
                        let win = ui.max_rect();
                    ui.painter()
                        .rect_filled(win, 0.0, theme::c(10, 12, 14));

                    let top = Rect::from_min_size(
                        win.min,
                        Vec2::new(win.width(), viewer_top_height(win.width())),
                    );
                    let bottom = Rect::from_min_size(
                        Pos2::new(win.left(), win.bottom() - 44.0),
                        Vec2::new(win.width(), 44.0),
                    );
                    let canvas = Rect::from_min_max(
                        Pos2::new(win.left(), top.bottom()),
                        Pos2::new(win.right(), bottom.top()),
                    );


                    // A picture this size is what the browser shows behind its
                    // viewer: near-black, so the photograph is the bright thing.
                    ui.painter()
                        .rect_filled(canvas, 0.0, theme::c(14, 16, 18));

                    let path = viewer.current().cloned().unwrap_or_default();
                    let tex = self.big.get(vctx, &path);
                    // What the zoom buttons measure their one-percentage-point
                    // steps against: the pane being drawn in and the picture's
                    // own pixel size.
                    viewer.last_pane = canvas.size();
                    viewer.last_ppp = vctx.pixels_per_point();
                    viewer.last_src = tex
                        .as_ref()
                        .map(|t| t.size())
                        .or_else(|| {
                            probe_image_size(&path).map(|(w, h)| [w as usize, h as usize])
                        })
                        .unwrap_or([0, 0]);

                    // The details panel is painted over the canvas, so while it is
                    // up its own area belongs to it rather than to the picture
                    // underneath. One rect, computed here, is what both the wheel
                    // below and the panel at the end of this frame use.
                    let info_rect =
                        viewer.show_info.then(|| info_panel_rect(canvas, viewer.info_scale));
                    let over_info = info_rect.is_some_and(|r| {
                        ui.input(|i| i.pointer.hover_pos())
                            .is_some_and(|p| r.contains(p))
                    });

                    // Ctrl and the wheel over the panel scales its words — the way
                    // a page scales in a browser. One notch is one step, through the
                    // same duplicate-notch guard the picture's zoom uses, and the
                    // wheel events are taken out of the frame so the panel's scroll
                    // bar does not also move while its type is being resized.
                    if over_info && ui.input(|i| i.modifiers.command) {
                        let units = wheel_units_in_frame(ui);
                        let time = ui.input(|i| i.time);
                        let steps = viewer.info_wheel.steps(time, units);
                        if steps != 0 {
                            let clamped = clamp_info_scale(
                                viewer.info_scale * INFO_SCALE_STEP.powi(steps.min(6)),
                            );
                            if (clamped - viewer.info_scale).abs() > f32::EPSILON {
                                viewer.info_scale = clamped;
                            }
                            ui.input_mut(|i| {
                                i.events
                                    .retain(|e| !matches!(e, egui::Event::MouseWheel { .. }))
                            });
                            ui.ctx().request_repaint();
                        }
                    }

                    // ---- picture area ----------------------------------------
                    // A comparison handles its own pointer: each picture has to be
                    // zoomed and panned on its own (or together while synced), so a
                    // single drag area over the whole canvas would be wrong.
                    let comparing = viewer.compare.is_some();
                    if !comparing {
                        let drag = ui.interact(canvas, Id::new("viewer_canvas"), Sense::click_and_drag());
                        if drag.dragged() {
                            viewer.pan += drag.drag_delta();
                        }
                        if drag.double_clicked() {
                            if viewer.zoom > 1.01 {
                                viewer.reset_zoom();
                            } else {
                                viewer.zoom = 2.0;
                                viewer.pan = Vec2::ZERO;
                                viewer.fit = false;
                            }
                        }
                        if drag.hovered() && !over_info {
                            // One notch is one step: the wheel is read as events, not
                            // as a smoothed delta that lasts a dozen frames.
                            let units = wheel_units_in_frame(ui);
                            let time = ui.input(|i| i.time);
                            let steps = viewer.wheel.steps(time, units);
                            if steps != 0 {
                                let factor = if steps > 0 {
                                    ZOOM_WHEEL_IN.powi(steps.min(4))
                                } else {
                                    ZOOM_WHEEL_OUT.powi((-steps).min(4))
                                };
                                if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                                    let (z, p) = zoom_about(
                                        viewer.zoom,
                                        viewer.pan,
                                        pos - canvas.center(),
                                        factor,
                                    );
                                    viewer.zoom = z;
                                    viewer.pan = p;
                                }
                                viewer.fit = false;
                            }
                        }
                    }

                    if comparing {
                        let Viewer {
                            zoom,
                            pan,
                            wheel,
                            compare,
                            ..
                        } = &mut viewer;
                        draw_compare(
                            ui,
                            canvas,
                            zoom,
                            pan,
                            wheel,
                            compare.as_mut().unwrap(),
                            &mut self.big,
                            vctx,
                            );
                    } else if let Some(tex) = tex.clone() {
                        let src = tex.size();
                        if src[0] > 0 && src[1] > 0 {
                            {
                                let fit = (canvas.width() / src[0] as f32)
                                    .min(canvas.height() / src[1] as f32);
                                let scale = if viewer.fit { fit } else { fit * viewer.zoom };
                                let size = Vec2::new(src[0] as f32 * scale, src[1] as f32 * scale);
                                let max_pan = Vec2::new(
                                    ((size.x - canvas.width()) * 0.5).max(0.0),
                                    ((size.y - canvas.height()) * 0.5).max(0.0),
                                );
                                viewer.pan.x = viewer.pan.x.clamp(-max_pan.x, max_pan.x);
                                viewer.pan.y = viewer.pan.y.clamp(-max_pan.y, max_pan.y);
                                let alpha = if fade && viewer.slide.is_some() {
                                    let elapsed =
                                        now.duration_since(viewer.shown_at).as_millis() as f32
                                            / FADE_MS as f32;
                                    (elapsed.min(1.0) * 255.0) as u8
                                } else {
                                    255
                                };
                                ui.painter().image(
                                    tex.id(),
                                    Rect::from_center_size(canvas.center() + viewer.pan, size),
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::from_white_alpha(alpha),
                                );
                            }
                        }
                    } else {
                        // A picture the decoder refused should not look like one
                        // that is still arriving: say which it is.
                        let refused = viewer
                            .current()
                            .map(|p| self.big.has_failed(p))
                            .unwrap_or(false);
                        let (note, colour) = if refused {
                            (
                                "This file could not be opened as a picture",
                                theme::c(220, 170, 140),
                            )
                        } else {
                            ("Loading picture…", theme::text_dim())
                        };
                        ui.painter().text(
                            canvas.center(),
                            Align2::CENTER_CENTER,
                            note,
                            FontId::proportional(14.0),
                            colour,
                        );
                    }

                    // ---- top bar ---------------------------------------------
                    ui.painter()
                        .rect_filled(top, 0.0, theme::c(20, 23, 26));
                    ui.painter().line_segment(
                        [Pos2::new(top.left(), top.bottom()), Pos2::new(top.right(), top.bottom())],
                        Stroke::new(1.0, theme::c(38, 43, 48)),
                    );
                    // A narrow window wraps: the name and counter keep the first
                    // line and the buttons get a second line of their own rather
                    // than overprinting them.
                    let wrap_top = win.width() < VIEWER_TOP_WRAP_W;
                    if wrap_top {
                        ui.painter().line_segment(
                            [
                                Pos2::new(top.left(), top.top() + VIEWER_TOP_H),
                                Pos2::new(top.right(), top.top() + VIEWER_TOP_H),
                            ],
                            Stroke::new(1.0, theme::c(30, 34, 38)),
                        );
                    }
                    macro_rules! top_controls {
                        ($ui:expr) => {{
                            let ui = $ui;
                                if bar_button(ui, "info", "", viewer.show_info)
                                    .on_hover_text("Picture details (I)")
                                    .clicked()
                                {
                                    viewer.show_info = !viewer.show_info;
                                }
                                if bar_button(ui, "", "?", viewer.show_help)
                                    .on_hover_text("Keys (?)")
                                    .clicked()
                                {
                                    viewer.show_help = !viewer.show_help;
                                }
                                if bar_button(
                                    ui,
                                    "",
                                    if viewer.fullscreen { "windowed" } else { "full win" },
                                    viewer.fullscreen,
                                )
                                .on_hover_text("Fill the win (F)")
                                .clicked()
                                {
                                    viewer.fullscreen = !viewer.fullscreen;
                                }
                                ui.add_space(4.0);
                                let playing = viewer.slide.is_some();
                                if bar_button(ui, if playing { "pause" } else { "play" }, "", playing)
                                    .on_hover_text("Slideshow (Space)")
                                    .clicked()
                                {
                                    if playing {
                                        viewer.slide = None;
                                    } else {
                                        viewer.slide =
                                            Some(Slide::remembered(saved_slide, saved_fade));
                                    }
                                }
                                if let Some(slide) = viewer.slide.as_mut() {
                                    let mut secs = slide.interval;
                                    let slider = ui.add_sized(
                                        Vec2::new(64.0, 16.0),
                                        egui::Slider::new(
                                            &mut secs,
                                            SLIDE_MIN..=10.0,
                                        )
                                        .show_value(false)
                                        .step_by(SLIDE_STEP as f64),
                                    );
                                    if slider.changed() {
                                        slide.interval = clamp_slide(secs);
                                        slide.next_at = now
                                            + Duration::from_secs_f32(slide.interval);
                                    }
                                    ui.label(
                                        egui::RichText::new(format!("{:.1}s", slide.interval))
                                            .size(10.5)
                                            .color(theme::text_faint()),
                                    );
                                    let mut fade_on = slide.fade;
                                    if ui
                                        .add(egui::Checkbox::new(
                                            &mut fade_on,
                                            egui::RichText::new("Fade").size(11.0),
                                        ))
                                        .changed()
                                    {
                                        slide.fade = fade_on;
                                    }
                                }
                                ui.add_space(4.0);
                                let comparing = viewer.compare.is_some();
                                if bar_button(ui, "compare", "Compare", comparing)
                                    .on_hover_text("Compare with the next picture (C)")
                                    .clicked()
                                {
                                    if comparing {
                                        want_compare_close = true;
                                    } else {
                                        open_compare_with_next = true;
                                    }
                                }
                                ui.add_space(4.0);
                                // Added right to left, so they read "− 100 % +" on
                                // win, the way the browser's compare bar does.
                                if bar_button(ui, "plus", "", false)
                                    .on_hover_text("Zoom in (+1 %)")
                                    .clicked()
                                {
                                    viewer.zoom_by_points(1.0);
                                }
                                // The read-out is the real scale on screen — the
                                // size drawn as a share of the picture's own
                                // pixels — not the zoom step, so a fitted picture
                                // and a 2x upscale of it lined up the same size
                                // show their difference (half the percentage).
                                // With Sync off in Side mode the two pictures hold
                                // their own zoom, so the read-out names both, the
                                // way the browser's `updateCompareZoomLabel` does.
                                let zoom_text = match viewer.compare.as_ref() {
                                    Some(c) => {
                                        let (pane_a, pane_b) = match c.mode {
                                            CompareMode::Side => {
                                                let half = (canvas.width() - 8.0) * 0.5;
                                                (
                                                    Vec2::new(half, canvas.height()),
                                                    Vec2::new(half, canvas.height()),
                                                )
                                            }
                                            _ => (canvas.size(), canvas.size()),
                                        };
                                        let src_a =
                                            tex.as_ref().map(|t| t.size()).unwrap_or([0, 0]);
                                        let src_b = self
                                            .big
                                            .get(vctx, &c.b)
                                            .map(|t| t.size())
                                            .unwrap_or([0, 0]);
                                        let pct_a =
                                            shown_percent(src_a, pane_a, viewer.zoom, false, viewer.last_ppp);
                                        let pct_b =
                                            shown_percent(src_b, pane_b, c.zoom_b, false, viewer.last_ppp);
                                        if !compare_synced(c.mode, c.sync) {
                                            format!("{pct_a}% / {pct_b}%")
                                        } else {
                                            format!("{pct_a}%")
                                        }
                                    }
                                    None => {
                                        let src =
                                            tex.as_ref().map(|t| t.size()).unwrap_or([0, 0]);
                                        format!(
                                            "{}%",
                                            shown_percent(
                                                src,
                                                canvas.size(),
                                                viewer.zoom,
                                                viewer.fit,
                                                viewer.last_ppp,
                                            )
                                        )
                                    }
                                };
                                ui.label(
                                    egui::RichText::new(zoom_text)
                                        .size(11.0)
                                        .color(theme::text_dim()),
                                )
                                .on_hover_text(
                                    "Scale on screen in real pixels — 100 % is the picture at its own size (key 1); 0 fits it to the window",
                                );
                                if bar_button(ui, "minus", "", false)
                                    .on_hover_text("Zoom out (−1 %)")
                                    .clicked()
                                {
                                    viewer.zoom_by_points(-1.0);
                                }
                                if bar_button(ui, "fit", "Fit", viewer.fit)
                                    .on_hover_text("Fit to window (0)")
                                    .clicked()
                                {
                                    viewer.reset_zoom();
                                }
                        }};
                    }
                    macro_rules! viewer_top_row {
                        ($ui:expr, $row:expr, $row_w:expr) => {{
                            let ui = &mut *$ui;
                            if $row == 0 {
                                if bar_button(ui, "close", "", false)
                                    .on_hover_text("Close (Esc)")
                                    .clicked()
                                {
                                    close = true;
                                }
                                let name = viewer.name();
                                let max_name = if wrap_top {
                                    ($row_w - 50.0).clamp(60.0, 420.0)
                                } else {
                                    420.0
                                };
                                let shown =
                                    elide(ui, &name, max_name, FontId::proportional(13.0));
                                ui.label(
                                    egui::RichText::new(shown)
                                        .size(13.0)
                                        .color(theme::text()),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} / {}",
                                        viewer.index + 1,
                                        viewer.items.len()
                                    ))
                                    .size(11.0)
                                    .color(theme::text_faint()),
                                );
                                if !wrap_top {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        top_controls!(ui);
                                    });
                                }
                            } else {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    top_controls!(ui);
                                });
                            }
                        }};
                    }
                    let rows = if wrap_top { 2 } else { 1 };
                    for row in 0..rows {
                        let row_rect = if !wrap_top {
                            top.shrink2(Vec2::new(10.0, 6.0))
                        } else {
                            Rect::from_min_max(
                                Pos2::new(top.left(), top.top() + row as f32 * VIEWER_TOP_H),
                                Pos2::new(
                                    top.right(),
                                    top.top() + (row as f32 + 1.0) * VIEWER_TOP_H,
                                ),
                            )
                            .shrink2(Vec2::new(8.0, 4.0))
                        };
                        if !wrap_top {
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(row_rect)
                                    .layout(Layout::left_to_right(Align::Center)),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    viewer_top_row!(ui, 0, row_rect.width());
                                },
                            );
                            continue;
                        }
                        // The two wrapped rows are centred as rows: each frame
                        // draws the row in a rect of the width it measured last
                        // frame, sat in the middle of the bar; if the width moved
                        // (playback started, info toggled) one repaint re-centres.
                        let layout = if row == 0 {
                            Layout::left_to_right(Align::Center)
                        } else {
                            Layout::right_to_left(Align::Center)
                        };
                        let needed = viewer.top_row_w[row];
                        let pad = ((row_rect.width() - needed) * 0.5).max(0.0);
                        let rect = if needed > 0.0 {
                            Rect::from_min_max(
                                Pos2::new(row_rect.left() + pad, row_rect.top()),
                                Pos2::new(
                                    (row_rect.left() + pad + needed).min(row_rect.right()),
                                    row_rect.bottom(),
                                ),
                            )
                        } else {
                            row_rect
                        };
                        let resp = ui.scope_builder(
                            egui::UiBuilder::new().max_rect(rect).layout(layout),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                viewer_top_row!(ui, row, row_rect.width());
                            },
                        );
                        let measured = resp.response.rect.width();
                        if (measured - viewer.top_row_w[row]).abs() > 0.5 {
                            viewer.top_row_w[row] = measured;
                            vctx.request_repaint();
                        }
                    }

                    // ---- bottom bar ------------------------------------------
                    ui.painter()
                        .rect_filled(bottom, 0.0, theme::c(20, 23, 26));
                    ui.painter().line_segment(
                        [
                            Pos2::new(bottom.left(), bottom.top()),
                            Pos2::new(bottom.right(), bottom.top()),
                        ],
                        Stroke::new(1.0, theme::c(38, 43, 48)),
                    );
                    macro_rules! bottom_left {
                        ($ui:expr) => {{
                            let ui = &mut *$ui;
                            if bar_button(ui, "chevron_left", "Previous", false)
                                .on_hover_text("Previous picture (←)")
                                .clicked()
                            {
                                viewer.step(-1);
                            }
                            if bar_button(ui, "chevron_right", "Next", false)
                                .on_hover_text("Next picture (→)")
                                .clicked()
                            {
                                viewer.step(1);
                            }
                            ui.add_space(6.0);
                            // Comparing: the names of the pair go in the bar,
                            // never written over the photographs.
                            let (shown, colour) = match viewer.compare.as_ref() {
                                Some(cmp) => {
                                    let both = format!(
                                        "{}  \u{2194}  {}",
                                        file_label(&cmp.a),
                                        file_label(&cmp.b)
                                    );
                                    let room = (ui.available_width() - 8.0).max(80.0);
                                    (
                                        elide(ui, &both, room, FontId::proportional(11.5)),
                                        theme::text_dim(),
                                    )
                                }
                                None => {
                                    let caption = match probe_image_size(&path) {
                                        Some((w, h)) => format!(
                                            "{} × {} · {} · {} · {}",
                                            w,
                                            h,
                                            ratio_label(w, h),
                                            megapixels(w, h),
                                            fsutil::format_size(file_size(&path))
                                        ),
                                        None => fsutil::format_size(file_size(&path)),
                                    };
                                    if viewer.show_info {
                                        let entry = Entry::from_path(&path);
                                        let long = format!(
                                            "{} · {} · modified {}",
                                            caption,
                                            entry.type_label(),
                                            fsutil::human_date(entry.modified)
                                        );
                                        (
                                            elide(ui, &long, 700.0, FontId::proportional(11.5)),
                                            theme::text_dim(),
                                        )
                                    } else {
                                        (caption, theme::text_faint())
                                    }
                                }
                            };
                            ui.label(
                                egui::RichText::new(shown)
                                    .size(11.5)
                                    .color(colour),
                            );
                        }};
                    }
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(bottom.shrink2(Vec2::new(10.0, 6.0)))
                            .layout(Layout::left_to_right(Align::Center)),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let row_rect = bottom.shrink2(Vec2::new(10.0, 6.0));
                            // Centred like the two top rows; with a comparison
                            // open the extra controls need the right edge, so the
                            // row keeps its old left/right split then.
                            if viewer.compare.is_some() {
                                let resp = ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(row_rect)
                                        .layout(Layout::left_to_right(Align::Center)),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        bottom_left!(ui);
                                    },
                                );
                                let _ = resp;
                            } else {
                                let needed = viewer.bottom_row_w;
                                let pad = ((row_rect.width() - needed) * 0.5).max(0.0);
                                let rect = if needed > 0.0 {
                                    Rect::from_min_max(
                                        Pos2::new(row_rect.left() + pad, row_rect.top()),
                                        Pos2::new(
                                            (row_rect.left() + pad + needed).min(row_rect.right()),
                                            row_rect.bottom(),
                                        ),
                                    )
                                } else {
                                    row_rect
                                };
                                let resp = ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(rect)
                                        .layout(Layout::left_to_right(Align::Center)),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        bottom_left!(ui);
                                    },
                                );
                                let measured = resp.response.rect.width();
                                if (measured - viewer.bottom_row_w).abs() > 0.5 {
                                    viewer.bottom_row_w = measured;
                                    vctx.request_repaint();
                                }
                            }

                            if let Some(cmp) = viewer.compare.as_mut() {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    if bar_button(ui, "swap", "Swap", false)
                                        .on_hover_text("Swap the two pictures")
                                        .clicked()
                                    {
                                        want_swap = true;
                                    }
                                    let mut sync = cmp.sync;
                                    if ui
                                        .add(egui::Checkbox::new(
                                            &mut sync,
                                            egui::RichText::new("Sync").size(11.0),
                                        ))
                                        .changed()
                                    {
                                        cmp.sync = sync;
                                        if sync {
                                            cmp.zoom_b = viewer.zoom;
                                            cmp.pan_b = viewer.pan;
                                        }
                                    }
                                    for mode in [
                                        CompareMode::Overlay,
                                        CompareMode::Split,
                                        CompareMode::Side,
                                    ] {
                                        if bar_button(ui, mode.glyph(), mode.label(), cmp.mode == mode)
                                            .clicked()
                                            && cmp.mode != mode
                                        {
                                            cmp.mode = mode;
                                            wanted_mode = Some(mode);
                                        }
                                    }
                                    if cmp.mode == CompareMode::Overlay {
                                        let mut op = cmp.opacity as f32;
                                        let slider = ui.add_sized(
                                            Vec2::new(88.0, 16.0),
                                            egui::Slider::new(&mut op, 0.0..=100.0)
                                                .show_value(false)
                                                .suffix("%"),
                                        );
                                        if slider.changed() {
                                            cmp.opacity = op.round() as u8;
                                        }
                                        ui.label(
                                            egui::RichText::new(format!("{}%", cmp.opacity))
                                                .size(10.5)
                                                .color(theme::text_faint()),
                                        );
                                        ui.label(
                                            egui::RichText::new("Opacity")
                                                .size(11.0)
                                                .color(theme::text_dim()),
                                        );
                                    }
                                });
                            }
                        },
                    );

                    if viewer.show_help {
                        let help = "Esc close   ← → page   PgUp PgDn page   Home End first/last   Space slideshow   + − zoom   0 fit   1 100 %   I details   P prompt   F full win   C compare";
                        ui.painter().text(
                            Pos2::new(canvas.center().x, canvas.top() + 18.0),
                            Align2::CENTER_CENTER,
                            help,
                            FontId::proportional(11.5),
                            theme::text_faint(),
                        );
                    }

                    // "extract meta data from prompt": the same block the
                    // information panel shows, laid over the picture so the person
                    // can read the prompt without leaving the slideshow.
                    // The details panel: the picture's recipe laid over the right
                    // of the canvas. It is one plate with one scroll bar, and its
                    // words scale with Ctrl and the wheel, so a long prompt is read
                    // by scrolling the panel rather than fighting a 150 px box.
                    if let Some(panel) = info_rect {
                        let scale = clamp_info_scale(viewer.info_scale);
                        let pad = 10.0 * scale.max(0.85);
                        // The viewer's control panel is a palette surface, not a black
                        // slab: its labels are drawn in the palette's text colour, which
                        // is light in dark mode and dark in light mode.
                        let panel_bg = theme::c(22, 26, 30);
                        ui.painter().rect_filled(
                            panel,
                            CornerRadius::same(8),
                            Color32::from_rgba_unmultiplied(
                                panel_bg.r(),
                                panel_bg.g(),
                                panel_bg.b(),
                                246,
                            ),
                        );
                        ui.painter().rect_stroke(
                            panel,
                            CornerRadius::same(8),
                            Stroke::new(1.0, theme::separator()),
                            egui::StrokeKind::Inside,
                        );
                        let inner = panel.shrink(pad);
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(inner)
                                .layout(Layout::top_down(Align::Min)),
                            |ui| {
                                ui.set_clip_rect(panel);
                                // What the panel is, and the size its words are at,
                                // so the Ctrl+wheel gesture is discoverable.
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Picture details")
                                            .size(11.5 * scale)
                                            .strong()
                                            .color(theme::text()),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{}% · Ctrl+wheel",
                                                (scale * 100.0).round() as i32
                                            ))
                                            .size(9.5 * scale)
                                            .color(theme::text_faint()),
                                        );
                                    });
                                });
                                ui.add_space(3.0 * scale);
                                ui.separator();
                                // The bar stays visible: a panel that quietly runs
                                // on past its own bottom edge reads as text being
                                // cut off, which is the very complaint this panel
                                // was rebuilt for.
                                egui::ScrollArea::vertical()
                                    .id_salt("info_panel_scroll")
                                    .auto_shrink([false, false])
                                    .scroll_bar_visibility(
                                        egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                                    )
                                    .show(ui, |ui| {
                                        // The scroll bar gets its own strip, or the
                                        // last word of every wrapped line sits under it.
                                        let w = (ui.available_width() - 12.0).max(80.0);
                                        ui.set_width(w);
                                        let shown = prompt_panel_filled(
                                            ui,
                                            viewer.meta.as_ref().and_then(|(_, m)| m.as_ref()),
                                            viewer.meta.as_ref().map(|(p, _)| p.as_path()),
                                            &mut prompt_open,
                                            scale,
                                        );
                                        if let Some(msg) = shown.message {
                                            prompt_message = Some(msg);
                                        }
                                    });
                            },
                        );
                    }

                    });

                // ---- what the frame asked for, applied to this window -----
                if slide_due {
                    viewer.step(1);
                }
                if close {
                    closed = true;
                }
                if want_compare_close {
                    viewer.compare = None;
                }
                // Swapping the pair is a new comparison, so both pictures start
                // at 100 % in the middle — the browser's `swapCompareImages`
                // resets its zoom too.
                if want_swap {
                    if let Some(c) = viewer.compare.as_mut() {
                        if c.a != c.b {
                            std::mem::swap(&mut c.a, &mut c.b);
                        }
                    }
                    viewer.reset_zoom();
                }
                // A different mode frames the pair differently (one pane each,
                // one split canvas, or two stacked), so the zoom starts again
                // from Fit.
                if let Some(mode) = wanted_mode {
                    if let Some(c) = viewer.compare.as_mut() {
                        c.mode = mode;
                    }
                    viewer.reset_zoom();
                }
                if open_compare_with_next && !viewer.start_compare() {
                    self.toast("A comparison needs two pictures in this folder.");
                }
                if let Some(msg) = prompt_message {
                    self.toast(&msg);
                }
                // The fold arrow (or P) belongs to the person, so the state goes
                // back into the settings and is written out with the rest of
                // them.
                if prompt_open != self.config.prompt_open {
                    self.config.prompt_open = prompt_open;
                    self.config_dirty = true;
                }
                // The details panel's text size is the person's too: Ctrl and
                // the wheel set it while the panel is up, and it is written out
                // with the rest of the settings.
                let scale = clamp_info_scale(viewer.info_scale);
                if (scale - self.config.info_scale).abs() > 0.001 {
                    self.config.info_scale = scale;
                    self.config_dirty = true;
                }
                if viewer.slide.is_some() {
                    vctx.request_repaint_after(Duration::from_millis(50));
                }
            });

            if !closed {
                self.viewers.insert(i, viewer);
            }
            i += 1;
        }
    }
}

/// Draw two pictures side by side, split at a divider, or one over the other,
/// and let the pointer act on them.
///
/// The framing rules, each one a fix for something the person hit:
///
/// * **A picture never leaves its pane.** Both pictures are clipped to the pane
///   they belong to; before this a zoomed right-hand picture was painted across
///   the whole canvas and hid its neighbour.
/// * **The point under the pointer stays put.** Zoom is anchored on the pane the
///   pointer is over, not on the middle of the window, so the detail being looked
///   at does not slide sideways as the wheel turns.
/// * **A drag only moves the picture that was grabbed**, and stops at the edges
///   (`clamp_pan`), so a picture can never be thrown out of sight.
/// * **Sync locks the pair.** With Sync on — and always in Split and Overlay,
///   which are one frame — the wheel and the drag move both pictures together.
/// * **One wheel notch is one step.** The wheel is read as events; the smoothed
///   delta it used to read is spread over a dozen frames.
#[allow(clippy::too_many_arguments)]
fn draw_compare(
    ui: &mut egui::Ui,
    canvas: Rect,
    zoom_a: &mut f32,
    pan_a: &mut Vec2,
    wheel_a: &mut Wheel,
    cmp: &mut Compare,
    big: &mut BigCache,
    ctx: &egui::Context,
) {
    let synced = compare_synced(cmp.mode, cmp.sync);
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let units = wheel_units_in_frame(ui);

    // While the pair is locked together the partner's own framing is kept equal
    // to the first picture's, so turning Sync off starts where both already are.
    if synced {
        cmp.zoom_b = *zoom_a;
        cmp.pan_b = *pan_a;
    }

    let wheel_factor = |steps: i32| {
        if steps > 0 {
            ZOOM_WHEEL_IN.powi(steps.min(4))
        } else {
            ZOOM_WHEEL_OUT.powi((-steps).min(4))
        }
    };

    match cmp.mode {
        CompareMode::Side => {
            let gap = 8.0;
            let half = (canvas.width() - gap) * 0.5;
            let left = Rect::from_min_size(canvas.min, Vec2::new(half, canvas.height()));
            let right = Rect::from_min_size(
                Pos2::new(canvas.left() + half + gap, canvas.top()),
                Vec2::new(half, canvas.height()),
            );
            let tex_a = big.get(ctx, &cmp.a);
            let tex_b = big.get(ctx, &cmp.b);
            let src_a = tex_a.as_ref().map(|t| t.size()).unwrap_or([0, 0]);

            // One drag area per picture, so a drag is always the picture that
            // was under the pointer when the button went down.
            let resp_a = ui.interact(left, Id::new("cmp_pane_a"), Sense::click_and_drag());
            let resp_b = ui.interact(right, Id::new("cmp_pane_b"), Sense::click_and_drag());
            let over_b = pointer.map_or(false, |p| right.contains(p));

            // Wheel: zoom the picture under the pointer, or both while synced.
            if units.abs() > 1.0 {
                let time = ui.input(|i| i.time);
                let steps = if over_b && !synced {
                    cmp.wheel_b.steps(time, units)
                } else {
                    wheel_a.steps(time, units)
                };
                if steps != 0 {
                    if let Some(pos) = pointer {
                        let factor = wheel_factor(steps);
                        if over_b && !synced {
                            let (z, p) = zoom_about(cmp.zoom_b, cmp.pan_b, pos - right.center(), factor);
                            cmp.zoom_b = z;
                            cmp.pan_b = p;
                        } else {
                            let pane = if over_b { right } else { left };
                            let (z, p) = zoom_about(*zoom_a, *pan_a, pos - pane.center(), factor);
                            *zoom_a = z;
                            *pan_a = p;
                        }
                    }
                }
            }

            // Drag: the grabbed picture, or both while synced.
            let drag_a = resp_a.drag_delta();
            let drag_b = resp_b.drag_delta();
            if resp_a.dragged() || resp_b.dragged() {
                if synced {
                    *pan_a += drag_a + drag_b;
                } else if resp_a.dragged() {
                    *pan_a += drag_a;
                } else {
                    cmp.pan_b += drag_b;
                }
            }
            if resp_a.double_clicked() || resp_b.double_clicked() {
                let target_b = resp_b.double_clicked() && !synced;
                let (z, p): (&mut f32, &mut Vec2) = if target_b {
                    (&mut cmp.zoom_b, &mut cmp.pan_b)
                } else {
                    (zoom_a, pan_a)
                };
                if *z > 1.01 {
                    *z = 1.0;
                    *p = Vec2::ZERO;
                } else {
                    *z = 2.0;
                    *p = Vec2::ZERO;
                }
            }

            // Clamp before drawing: a picture may be pushed to its edges, never
            // past them.
            let pane = left.size();
            let size_a = fitted_size(src_a, *zoom_a, pane);
            *pan_a = clamp_pan(*pan_a, size_a, pane);
            if !synced {
                if let Some(tb) = tex_b.as_ref() {
                    let size_b = fitted_size(tb.size(), cmp.zoom_b, pane);
                    cmp.pan_b = clamp_pan(cmp.pan_b, size_b, pane);
                }
            } else {
                cmp.pan_b = *pan_a;
            }

            match tex_a.as_ref() {
                Some(ta) => draw_fit(ui, left, ta, *zoom_a, *pan_a),
                None => loading(ui, left),
            }
            ui.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(left.right(), canvas.top()),
                    Vec2::new(gap, canvas.height()),
                ),
                0.0,
                theme::c(30, 34, 38),
            );
            match tex_b.as_ref() {
                Some(tb) => draw_fit(ui, right, tb, cmp.zoom_b, cmp.pan_b),
                None => loading(ui, right),
            }

        }
        CompareMode::Split => {
            // The two pictures share one frame, so they are always synced: the
            // divider only decides which one is visible on each side.
            let mut x = canvas.left() + canvas.width() * cmp.split_at;
            let band = 10.0;
            let left_zone = Rect::from_min_max(canvas.min, Pos2::new(x - band, canvas.bottom()));
            let right_zone = Rect::from_min_max(Pos2::new(x + band, canvas.top()), canvas.max);
            let resp_l = ui.interact(left_zone, Id::new("cmp_split_l"), Sense::click_and_drag());
            let resp_r = ui.interact(right_zone, Id::new("cmp_split_r"), Sense::click_and_drag());
            // The divider is registered last, so it sits above the two drag
            // areas and its own drag never pans the pictures.
            let handle = ui.interact(
                Rect::from_min_size(
                    Pos2::new(x - band, canvas.top()),
                    Vec2::new(band * 2.0, canvas.height()),
                ),
                Id::new("compare_divider"),
                Sense::drag(),
            );
            if handle.dragged() {
                if let Some(pos) = handle.interact_pointer_pos() {
                    cmp.split_at = ((pos.x - canvas.left()) / canvas.width()).clamp(0.05, 0.95);
                    x = canvas.left() + canvas.width() * cmp.split_at;
                }
            }

            if units.abs() > 1.0 {
                let time = ui.input(|i| i.time);
                let steps = wheel_a.steps(time, units);
                if steps != 0 {
                    if let Some(pos) = pointer {
                        let (z, p) =
                            zoom_about(*zoom_a, *pan_a, pos - canvas.center(), wheel_factor(steps));
                        *zoom_a = z;
                        *pan_a = p;
                    }
                }
            }
            let drag = resp_l.drag_delta() + resp_r.drag_delta();
            if resp_l.dragged() || resp_r.dragged() {
                *pan_a += drag;
            }
            if resp_l.double_clicked() || resp_r.double_clicked() {
                if *zoom_a > 1.01 {
                    *zoom_a = 1.0;
                    *pan_a = Vec2::ZERO;
                } else {
                    *zoom_a = 2.0;
                    *pan_a = Vec2::ZERO;
                }
            }

            let tex_a = big.get(ctx, &cmp.a);
            let tex_b = big.get(ctx, &cmp.b);
            if let Some(ta) = tex_a.as_ref() {
                let size = fitted_size(ta.size(), *zoom_a, canvas.size());
                *pan_a = clamp_pan(*pan_a, size, canvas.size());
            }
            match tex_a.as_ref() {
                Some(ta) => {
                    let half = Rect::from_min_max(canvas.min, Pos2::new(x, canvas.bottom()));
                    draw_fit_clipped(ui, canvas, half, ta, *zoom_a, *pan_a);
                }
                None => loading(ui, canvas),
            }
            if let Some(tb) = tex_b.as_ref() {
                let half = Rect::from_min_max(Pos2::new(x, canvas.top()), canvas.max);
                draw_fit_clipped(ui, canvas, half, tb, *zoom_a, *pan_a);
            }
            ui.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(x - 1.0, canvas.top()),
                    Vec2::new(2.0, canvas.height()),
                ),
                0.0,
                theme::c(220, 226, 232),
            );
            // A grip, so the divider can be found with the pointer.
            ui.painter().circle_filled(
                Pos2::new(x, canvas.center().y),
                9.0,
                theme::c(220, 226, 232),
            );
        }
        CompareMode::Overlay => {
            let tex_a = big.get(ctx, &cmp.a);
            let tex_b = big.get(ctx, &cmp.b);
            let resp = ui.interact(canvas, Id::new("cmp_overlay"), Sense::click_and_drag());
            if units.abs() > 1.0 {
                let time = ui.input(|i| i.time);
                let steps = wheel_a.steps(time, units);
                if steps != 0 {
                    if let Some(pos) = pointer {
                        let (z, p) =
                            zoom_about(*zoom_a, *pan_a, pos - canvas.center(), wheel_factor(steps));
                        *zoom_a = z;
                        *pan_a = p;
                    }
                }
            }
            if resp.dragged() {
                *pan_a += resp.drag_delta();
            }
            if resp.double_clicked() {
                if *zoom_a > 1.01 {
                    *zoom_a = 1.0;
                    *pan_a = Vec2::ZERO;
                } else {
                    *zoom_a = 2.0;
                    *pan_a = Vec2::ZERO;
                }
            }
            if let Some(ta) = tex_a.as_ref() {
                let size = fitted_size(ta.size(), *zoom_a, canvas.size());
                *pan_a = clamp_pan(*pan_a, size, canvas.size());
            }
            match tex_a.as_ref() {
                Some(ta) => draw_fit(ui, canvas, ta, *zoom_a, *pan_a),
                None => loading(ui, canvas),
            }
            if let Some(tb) = tex_b.as_ref() {
                let alpha = cmp.opacity as f32 / 100.0;
                draw_fit_alpha(ui, canvas, tb, *zoom_a, *pan_a, alpha);
            }
        }
    }
}

fn loading(ui: &egui::Ui, pane: Rect) {
    ui.painter().text(
        pane.center(),
        Align2::CENTER_CENTER,
        "Loading…",
        FontId::proportional(12.0),
        theme::text_dim(),
    );
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn fit_rect(canvas: Rect, tex: &egui::TextureHandle, zoom: f32, pan: Vec2) -> Rect {
    let size = fitted_size(tex.size(), zoom, canvas.size());
    if size == Vec2::ZERO {
        return Rect::from_center_size(canvas.center(), Vec2::ZERO);
    }
    Rect::from_center_size(canvas.center() + pan, size)
}

/// A picture inside its own pane, and never outside it.
fn draw_fit(ui: &egui::Ui, canvas: Rect, tex: &egui::TextureHandle, zoom: f32, pan: Vec2) {
    let painter = ui.painter().with_clip_rect(canvas);
    painter.image(
        tex.id(),
        fit_rect(canvas, tex, zoom, pan),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn draw_fit_alpha(
    ui: &egui::Ui,
    canvas: Rect,
    tex: &egui::TextureHandle,
    zoom: f32,
    pan: Vec2,
    alpha: f32,
) {
    let painter = ui.painter().with_clip_rect(canvas);
    painter.image(
        tex.id(),
        fit_rect(canvas, tex, zoom, pan),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0) as u8),
    );
}

/// One picture framed in the whole canvas, shown only inside `clip` — the two
/// halves of the Split comparison.
fn draw_fit_clipped(
    ui: &egui::Ui,
    canvas: Rect,
    clip: Rect,
    tex: &egui::TextureHandle,
    zoom: f32,
    pan: Vec2,
) {
    let painter = ui.painter().with_clip_rect(clip);
    painter.image(
        tex.id(),
        fit_rect(canvas, tex, zoom, pan),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}
