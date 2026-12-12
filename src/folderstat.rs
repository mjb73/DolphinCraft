//! What is inside a folder, for the caption under its tile in the icon view.
//!
//! The icon view draws three numbers under every folder: the total size of
//! everything below it, how many files that is, and how many sub-folders. A
//! recursive walk on the drawing thread would stall the window on any folder
//! holding a build tree or a photo library, so the walk happens on two
//! background threads and the caption fills itself in when the answer arrives.
//!
//! The total is counted the way the disk-usage window counts it: symlinks are
//! not followed, and an entry that cannot be read adds nothing rather than
//! failing the whole total.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

/// Everything below one folder: bytes, files and sub-folders, all counts
/// recursive so the three numbers describe the same span.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FolderSize {
    pub bytes: u64,
    pub files: u64,
    pub dirs: u64,
}

impl FolderSize {
    pub fn is_empty(&self) -> bool {
        self.files == 0 && self.dirs == 0
    }
}

/// Measure everything below `path`. Symlinks are not followed (a link to a
/// folder counts as one entry, never as its target's contents).
pub fn scan(path: &Path) -> FolderSize {
    let mut out = FolderSize::default();
    walk(path, &mut out);
    out
}

fn walk(path: &Path, out: &mut FolderSize) {
    let Ok(read) = std::fs::read_dir(path) else {
        return;
    };
    for entry in read.flatten() {
        // `DirEntry::metadata` reports the link itself, not its target, which is
        // what keeps a symlinked folder from being counted twice or walked out
        // of the tree.
        let Ok(md) = entry.metadata() else { continue };
        if md.is_dir() {
            out.dirs += 1;
            walk(&entry.path(), out);
        } else {
            out.files += 1;
            out.bytes += md.len();
        }
    }
}

/// The size in the window's own size dialect, or `Empty` for a folder with
/// nothing in it at all (which reads better than "0 B").
pub fn size_line(info: FolderSize) -> String {
    if info.is_empty() {
        return "Empty".to_owned();
    }
    crate::fsutil::format_size(info.bytes)
}

/// "143 files · 9 folders", singulars kept honest, empty for an empty folder.
/// Used by the tooltip; the tile under a folder is too narrow for one line, so
/// it draws [`file_line`] and [`dir_line`] on lines of their own.
pub fn count_line(info: FolderSize) -> String {
    if info.is_empty() {
        return String::new();
    }
    format!("{} · {}", file_line(info), dir_line(info))
}

/// "143 files" / "1 file".
pub fn file_line(info: FolderSize) -> String {
    plural(info.files, "file", "files")
}

/// "9 folders" / "1 folder".
pub fn dir_line(info: FolderSize) -> String {
    plural(info.dirs, "folder", "folders")
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        crate::fsutil::grouped(n),
        if n == 1 { one } else { many }
    )
}

/// The lines written on the folder's own face: the size, the file count, the
/// sub-folder count. A folder with nothing in it gets one word instead of three
/// zeros — "Empty" says more than "0 B / 0 files / 0 folders".
pub fn face_lines(info: FolderSize) -> Vec<String> {
    if info.is_empty() {
        return vec!["Empty".to_owned()];
    }
    vec![
        size_line(info),
        file_line(info),
        dir_line(info),
    ]
}

/// "1.2 GB · 143 files · 9 folders" — the whole caption on one line, for the
/// tooltip, which has the room the tile does not.
pub fn summary(info: FolderSize) -> String {
    if info.is_empty() {
        return "Empty folder".to_owned();
    }
    format!("{} · {}", size_line(info), count_line(info))
}

/// The folder's own stamp: its mtime in nanoseconds. Adding, removing or
/// renaming an entry moves it, so an answer taken before the change is
/// rescanned instead of kept for ever.
fn stamp(path: &Path) -> Option<u64> {
    let md = std::fs::symlink_metadata(path).ok()?;
    let t = md.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(t.as_secs().wrapping_mul(1_000_000_000) + t.subsec_nanos() as u64)
}

/// The answers, kept for the session. Two worker threads, one queue: a folder of
/// two hundred sub-folders asks for two hundred walks, and the window keeps
/// drawing while they run.
pub struct FolderInfo {
    known: HashMap<PathBuf, (u64, FolderSize)>,
    asked: HashSet<PathBuf>,
    queue: Arc<Mutex<VecDeque<(PathBuf, u64)>>>,
    rx: Receiver<(PathBuf, u64, FolderSize)>,
}

impl FolderInfo {
    pub fn new() -> Self {
        let queue: Arc<Mutex<VecDeque<(PathBuf, u64)>>> =
            Arc::new(Mutex::new(VecDeque::new()));
        let (tx, rx) = channel::<(PathBuf, u64, FolderSize)>();
        for _ in 0..2 {
            let q = queue.clone();
            let tx = tx.clone();
            std::thread::spawn(move || loop {
                let job = {
                    let mut lock = q.lock().unwrap();
                    lock.pop_front()
                };
                let Some((path, stamp)) = job else {
                    std::thread::sleep(std::time::Duration::from_millis(60));
                    continue;
                };
                let size = scan(&path);
                if tx.send((path, stamp, size)).is_err() {
                    return;
                }
            });
        }
        Self {
            known: HashMap::new(),
            asked: HashSet::new(),
            queue,
            rx,
        }
    }

    /// The answer for `path`, or `None` while the first walk is still running.
    /// Asking is what queues the walk, so only folders that are actually drawn
    /// are ever measured. A folder that changed keeps showing its last answer
    /// until the new one arrives.
    pub fn get(&mut self, path: &Path) -> Option<FolderSize> {
        let stamp = stamp(path)?;
        let known = self.known.get(path).copied();
        match known {
            Some((known, value)) if known == stamp => Some(value),
            Some((_, value)) => {
                self.enqueue(path, stamp);
                Some(value)
            }
            None => {
                self.enqueue(path, stamp);
                None
            }
        }
    }

    fn enqueue(&mut self, path: &Path, stamp: u64) {
        if !self.asked.insert(path.to_path_buf()) {
            return;
        }
        if let Ok(mut q) = self.queue.lock() {
            q.push_back((path.to_path_buf(), stamp));
        }
    }

    /// Take the answers the workers have finished. Call once a frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut arrived = false;
        while let Ok((path, stamp, size)) = self.rx.try_recv() {
            self.asked.remove(&path);
            self.known.insert(path, (stamp, size));
            arrived = true;
        }
        if arrived {
            ctx.request_repaint();
        }
        // Keep the clock running while walks are outstanding, so a caption
        // appears by itself in a window nobody is touching.
        if !self.asked.is_empty() || !self.queue.lock().map(|q| q.is_empty()).unwrap_or(true) {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    /// Drop the answer for one folder (after a delete, a rename or a reload), so
    /// the next frame measures it again.
    pub fn forget(&mut self, path: &Path) {
        self.known.remove(path);
    }

    pub fn clear(&mut self) {
        self.known.clear();
    }
}
