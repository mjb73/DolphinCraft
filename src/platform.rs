//! The one module that knows which operating system this is running on.
//!
//! Everything the file manager cannot do the same way twice lives here: what a
//! file's mode and owner are, how much room is left on a disk, the mount table,
//! symbolic links, the Trash, and the three "start something else" verbs (open a
//! file, open a terminal, open a web page). The rest of the tree calls these and
//! stays portable, so a new platform is this file and nothing else.
//!
//! Two builds ship: Linux (X11/Wayland, the desktop's own conventions) and
//! Windows. Where a Windows answer would be a lie, the function says so instead
//! of inventing one — a Windows file has no uid, so the owner row is left out
//! rather than filled with zeros.

use std::fs;
use std::path::{Path, PathBuf};

/// Whether this build can replace itself with a downloaded release. The Linux
/// build renames the new binary over the running one, which the kernel allows;
/// Windows holds the running image, so there the newer release is offered as a
/// download to fetch by hand.
pub const CAN_SELF_UPDATE: bool = cfg!(target_os = "linux");

/// Whether the desktop-conventions half of the app applies: `.desktop` entries,
/// MIME globs, the freedesktop Trash, `gio`/`gvfs` mounts.
pub const IS_LINUX: bool = cfg!(target_os = "linux");

// ---------------------------------------------------------------------------
// Where the app keeps things
// ---------------------------------------------------------------------------

/// The user's home folder. Windows has no `HOME`, so `USERPROFILE` answers —
/// without this every path the app derives from home lands in `/`.
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
}

/// The folder application data lives in: `$XDG_CONFIG_HOME`, else
/// `%APPDATA%` on Windows, else `~/.config`.
pub fn config_home() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from) {
        return dir;
    }
    #[cfg(windows)]
    if let Some(dir) = std::env::var_os("APPDATA").map(PathBuf::from) {
        return dir;
    }
    home().unwrap_or_else(|| PathBuf::from("/")).join(".config")
}

/// The folder cached data lives in: `$XDG_CACHE_HOME`, else `%LOCALAPPDATA%` on
/// Windows, else `~/.cache`.
pub fn cache_home() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from) {
        return Some(dir);
    }
    #[cfg(windows)]
    if let Some(dir) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        return Some(dir);
    }
    home().map(|h| h.join(".cache"))
}

// ---------------------------------------------------------------------------
// What a file is
// ---------------------------------------------------------------------------

/// The unix permission bits, as the mode column and the Properties window read
/// them. Windows has no such bits: a file is writable or read-only, which is
/// spelled here as the two modes a person would recognise (`644` and `444`).
pub fn file_mode(md: &fs::Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        md.mode()
    }
    #[cfg(windows)]
    {
        if md.permissions().readonly() {
            0o444
        } else {
            0o644
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = md;
        0o644
    }
}

/// The file's owner and group, as names, when the system has such a thing.
pub fn owner(md: &fs::Metadata) -> Option<(String, String)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((user_name(md.uid()), group_name(md.gid())))
    }
    #[cfg(not(unix))]
    {
        let _ = md;
        None
    }
}

#[cfg(unix)]
pub fn user_name(uid: u32) -> String {
    unsafe {
        let pw = libc::getpwuid(uid);
        if pw.is_null() {
            return uid.to_string();
        }
        let name = (*pw).pw_name;
        if name.is_null() {
            return uid.to_string();
        }
        std::ffi::CStr::from_ptr(name)
            .to_string_lossy()
            .to_string()
    }
}

#[cfg(not(unix))]
pub fn user_name(uid: u32) -> String {
    uid.to_string()
}

#[cfg(unix)]
pub fn group_name(gid: u32) -> String {
    unsafe {
        let gr = libc::getgrgid(gid);
        if gr.is_null() {
            return gid.to_string();
        }
        let name = (*gr).gr_name;
        if name.is_null() {
            return gid.to_string();
        }
        std::ffi::CStr::from_ptr(name)
            .to_string_lossy()
            .to_string()
    }
}

#[cfg(not(unix))]
pub fn group_name(gid: u32) -> String {
    gid.to_string()
}

/// Whether the name says the file is a program to run. Unix has the execute
/// bit; Windows has the extension list the shell itself uses.
pub fn is_executable(path: &Path, md: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = path;
        md.mode() & 0o111 != 0
    }
    #[cfg(windows)]
    {
        let _ = md;
        matches!(
            path.extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default()
                .as_str(),
            "exe" | "bat" | "cmd" | "com" | "msi" | "ps1"
        )
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (path, md);
        false
    }
}

/// Make a file runnable after it has been written. A no-op on Windows, where
/// the extension is what makes a file a program.
pub fn set_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(md) = fs::metadata(path) {
            let mut perms = md.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_mode(0o755);
            let _ = fs::set_permissions(path, perms);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

// ---------------------------------------------------------------------------
// Disks
// ---------------------------------------------------------------------------

/// (free bytes, total bytes) for the filesystem holding `path`.
pub fn free_space(path: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let c = CString::new(path.as_os_str().as_bytes()).ok()?;
        unsafe {
            let mut st: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(c.as_ptr(), &mut st) != 0 {
                return None;
            }
            let block = st.f_frsize as u64;
            Some((st.f_bavail as u64 * block, st.f_blocks as u64 * block))
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let mut root: Vec<u16> = path.as_os_str().encode_wide().collect();
        root.push(0);
        let (mut avail, mut total) = (0u64, 0u64);
        let ok = unsafe {
            GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, std::ptr::null_mut())
        };
        if ok == 0 {
            None
        } else {
            Some((avail, total))
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        None
    }
}

/// The attached disks, as (source, mount point). Unix reads `/proc/mounts`;
/// Windows asks for the drive letters that are there.
pub fn mounts() -> Vec<(String, PathBuf)> {
    #[cfg(unix)]
    {
        let mut by_device: std::collections::BTreeMap<String, PathBuf> =
            std::collections::BTreeMap::new();
        if let Ok(text) = fs::read_to_string("/proc/mounts") {
            for line in text.lines() {
                let mut parts = line.split_whitespace();
                let Some(source) = parts.next() else { continue };
                let Some(mount) = parts.next() else { continue };
                if !source.starts_with("/dev/") || source.starts_with("/dev/loop") {
                    continue;
                }
                let mount = mount.replace("\\040", " ");
                if mount.contains("/snap") || mount.contains("/var/lib/") {
                    continue;
                }
                let path = PathBuf::from(&mount);
                if !path.is_dir() {
                    continue;
                }
                // One entry per device: prefer the shortest mount point, like the
                // Devices section of the original places panel.
                by_device
                    .entry(source.to_string())
                    .and_modify(|existing| {
                        if mount.len() < existing.as_os_str().len() {
                            *existing = path.clone();
                        }
                    })
                    .or_insert(path);
            }
        }
        by_device.into_iter().collect()
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
        /// `DRIVE_FIXED` and `DRIVE_REMOVABLE` and `DRIVE_REMOTE` are the three
        /// a file manager should list; the rest (a CD with no disc, RAM disks)
        /// answer `DRIVE_NO_ROOT_DIR` or nothing at all.
        const DRIVE_REMOVABLE: u32 = 2;
        const DRIVE_FIXED: u32 = 3;
        const DRIVE_REMOTE: u32 = 4;
        let mask = unsafe { GetLogicalDrives() };
        let mut out = Vec::new();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let root = format!("{letter}:\\");
            let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
            let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
            if !matches!(kind, DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_REMOTE) {
                continue;
            }
            out.push((format!("{letter}:"), PathBuf::from(root)));
        }
        out
    }
    #[cfg(not(any(unix, windows)))]
    {
        Vec::new()
    }
}

/// The folders that mean "this came off the network". Unix has the mount table
/// and the desktop's `gvfs` folder; Windows answers with its mapped drives,
/// which appear in the Places panel as drives and not as shares.
pub fn network_places() -> Vec<(String, PathBuf)> {
    #[cfg(unix)]
    {
        let mut out: Vec<(String, PathBuf)> = Vec::new();
        if let Ok(text) = fs::read_to_string("/proc/mounts") {
            out.extend(crate::fsutil::parse_network_mounts(&text));
        }
        out.extend(crate::fsutil::gvfs_places(&gvfs_root()));
        out.dedup_by(|a, b| a.1 == b.1);
        out
    }
    #[cfg(not(unix))]
    {
        Vec::new()
    }
}

#[cfg(unix)]
fn gvfs_root() -> PathBuf {
    let uid = unsafe { libc::getuid() };
    PathBuf::from(format!("/run/user/{uid}/gvfs"))
}

// ---------------------------------------------------------------------------
// Moving files about
// ---------------------------------------------------------------------------

/// A symbolic link, the way the platform spells one. Windows needs a privilege
/// for this and refuses without it; the caller falls back to copying.
pub fn symlink(target: &Path, dst: &Path, dir_hint: bool) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, dst)
    }
    #[cfg(windows)]
    {
        let is_dir = dir_hint || dst.is_dir();
        if is_dir {
            std::os::windows::fs::symlink_dir(target, dst)
        } else {
            std::os::windows::fs::symlink_file(target, dst)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, dst, dir_hint);
        Err(std::io::Error::other("symbolic links are not supported here"))
    }
}

/// Can this folder be written into? Unix asks `access(2)` the way
/// `KFileItem::isWritable` does; Windows has no such call for a folder, so it
/// creates a probe file and takes it away again.
pub fn writable(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    #[cfg(unix)]
    {
        match std::ffi::CString::new(dir.as_os_str().to_string_lossy().as_bytes()) {
            Ok(path) => unsafe { libc::access(path.as_ptr(), libc::W_OK | libc::X_OK) == 0 },
            Err(_) => false,
        }
    }
    #[cfg(not(unix))]
    {
        let probe = dir.join(format!(".dolphincraft-write-{}", std::process::id()));
        match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
            Ok(_) => {
                let _ = fs::remove_file(&probe);
                true
            }
            Err(_) => false,
        }
    }
}

/// Put files in the system's own Trash — the freedesktop Trash on Unix, the
/// Recycle Bin on Windows — and answer how many went.
pub fn move_to_trash(paths: &[PathBuf]) -> Result<usize, String> {
    #[cfg(unix)]
    {
        crate::fsutil::move_to_trash_freedesktop(paths)
    }
    #[cfg(windows)]
    {
        recycle(paths)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = paths;
        Err("this system has no Trash".to_string())
    }
}

#[cfg(windows)]
fn recycle(paths: &[PathBuf]) -> Result<usize, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
        FO_DELETE, SHFILEOPSTRUCTW,
    };
    // The shell takes one double-null-terminated list of paths, one delete per
    // call: `pFrom` is a path list, not a folder, and every item in it goes to
    // the Recycle Bin together.
    let mut from: Vec<u16> = Vec::new();
    let mut count = 0usize;
    for path in paths {
        if !path.exists() {
            continue;
        }
        from.extend(path.as_os_str().encode_wide());
        from.push(0);
        count += 1;
    }
    if count == 0 {
        return Ok(0);
    }
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 {
        return Err(format!("the Recycle Bin refused the move (code {code})"));
    }
    if op.fAnyOperationsAborted != 0 {
        return Err("the move to the Recycle Bin was cancelled".to_string());
    }
    Ok(count)
}

// ---------------------------------------------------------------------------
// Starting something else
// ---------------------------------------------------------------------------

/// Open a file in whatever the desktop opens that type with.
pub fn open_with_default(path: &Path) {
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("xdg-open")
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    #[cfg(windows)]
    {
        shell_open(&path.to_string_lossy(), None);
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
    }
}

/// Open a terminal looking at `path`.
pub fn open_terminal(path: &Path) {
    #[cfg(unix)]
    {
        for term in ["konsole", "x-terminal-emulator", "gnome-terminal", "alacritty", "xterm"] {
            let mut cmd = std::process::Command::new(term);
            if term == "konsole" {
                cmd.arg("--workdir").arg(path);
            } else if term == "gnome-terminal" {
                cmd.arg("--working-directory").arg(path);
            }
            if cmd
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .is_ok()
            {
                return;
            }
        }
    }
    #[cfg(windows)]
    {
        shell_open("cmd", Some(&format!("/k cd /d \"{}\"", path.display())));
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
    }
}

/// Open a web page in the desktop's browser.
pub fn open_url(url: &str) {
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("xdg-open")
            .arg(url)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    #[cfg(windows)]
    {
        shell_open(url, None);
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = url;
    }
}

#[cfg(windows)]
fn shell_open(what: &str, parameters: Option<&str>) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let op = wide("open");
    let file = wide(what);
    let params = parameters.map(wide);
    // SW_SHOWNORMAL
    const SW_SHOWNORMAL: i32 = 1;
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            params.as_ref().map(|p| p.as_ptr()).unwrap_or(std::ptr::null()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}
