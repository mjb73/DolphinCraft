//! Added feature: *the system clipboard* — copy here, paste there.
//!
//! The person's words: "this should be a general capability not hard wired to
//! these 2 apps." Copying used to fill only an internal list (`state::Clipboard`),
//! so a copied file existed nowhere but inside this program: another file manager,
//! a browser page, a chat window or a dialog could not take it, and nothing copied
//! elsewhere could be pasted here.
//!
//! A copy now also takes the X `CLIPBOARD` selection and offers the targets the
//! drag already offers — `text/uri-list`, `UTF8_STRING`, `text/plain` — plus
//! `x-special/gnome-copied-files`, whose first line says `copy` or `cut`. Those
//! are the forms a desktop program reads files in, and KWin's clipboard bridge
//! carries them to Wayland-native clients (unlike an X11 *drag*, which the
//! compositor does not bridge outward — see dragout.rs).
//!
//! Paste is the other half: the system clipboard is asked first and the internal
//! list is the fallback, so a file copied in Dolphin lands here too.
//!
//! X11 only, like the drag, and for the same reason: the window is on XWayland.

use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How long a paste waits for the program that owns the clipboard to answer.
/// A transfer can arrive in `INCR` chunks, so this bounds the whole conversation
/// rather than one read — 700 ms is generous for a list of paths and short enough
/// that a dead owner is not felt.
const READ_TIMEOUT: Duration = Duration::from_millis(700);

/// `x-special/gnome-copied-files`: `copy`/`cut` on the first line, then the
/// addresses. Offered because it is the only form that carries the intent to MOVE.
pub const GNOME_COPIED: &str = "x-special/gnome-copied-files";

/// The body of that format for these files.
pub fn gnome_copied(files: &[PathBuf], cut: bool) -> String {
    let mut out = String::from(if cut { "cut\n" } else { "copy\n" });
    out.push_str(&crate::dragout::uri_list(files));
    out
}

/// Take the system clipboard for these paths. Returns once ownership is ours, so
/// the toast is only shown when the clipboard really holds them.
#[cfg(target_os = "linux")]
pub fn publish(paths: &[PathBuf], cut: bool) -> Result<(), String> {
    if paths.is_empty() {
        return Err("nothing to copy".into());
    }
    if std::env::var_os("DISPLAY").is_none() {
        return Err("this window is not on an X display".into());
    }
    // Connect here, before answering, so a server that cannot be reached is
    // reported instead of a copy that silently went nowhere.
    let (conn, screen) = x11rb::connect(None).map_err(|e| format!("no X display ({e})"))?;
    x11::own(conn, screen, paths.to_vec(), cut)
}

#[cfg(not(target_os = "linux"))]
pub fn publish(_paths: &[PathBuf], _cut: bool) -> Result<(), String> {
    Err("the system clipboard is only wired up on X11".into())
}

/// What the clipboard holds right now: the paths, and whether they were CUT
/// (cut = move them, copy = duplicate). Empty when nothing usable is there.
#[cfg(target_os = "linux")]
pub fn read() -> (Vec<PathBuf>, bool) {
    if std::env::var_os("DISPLAY").is_none() {
        return (Vec::new(), false);
    }
    let Ok((conn, screen)) = x11rb::connect(None) else {
        return (Vec::new(), false);
    };
    x11::read(conn, screen).unwrap_or_default()
}

#[cfg(not(target_os = "linux"))]
pub fn read() -> (Vec<PathBuf>, bool) {
    (Vec::new(), false)
}

/// Decode what a clipboard owner sent: `text/uri-list`, plain paths (one per
/// line), or a `x-special/gnome-copied-files` body, which also says cut or copy.
/// Kept out of the X code so it can be checked without a display.
pub fn parse_paths(text: &str) -> (Vec<PathBuf>, bool) {
    let mut cut = false;
    let mut paths = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        let line = line.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if i == 0 && (line == "cut" || line == "copy") {
            cut = line == "cut";
            continue;
        }
        if let Some(rest) = line.strip_prefix("file://") {
            // A uri-list address: `file:///home/a b.png` is percent-escaped.
            paths.push(PathBuf::from(unescape_path(rest)));
        } else if line.starts_with('/') {
            paths.push(PathBuf::from(line));
        }
    }
    (paths, cut)
}

/// Undo the percent-escaping `dragout::escape_path` applied.
fn unescape_path(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------
// The X11 side
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
mod x11 {
    use super::*;

    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux, EventMask,
        PropMode, SelectionNotifyEvent, SelectionRequestEvent, Window, WindowClass,
        SELECTION_NOTIFY_EVENT,
    };
    use x11rb::protocol::Event;
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;

    /// The most a single property write carries before the transfer switches to
    /// `INCR` chunking (the X server refuses requests above about 256 KB).
    const INLINE_LIMIT: usize = 96 * 1024;

    macro_rules! trace {
        ($($arg:tt)*) => {
            if std::env::var_os("DOLPHINCRAFT_CLIP_TRACE").is_some() {
                eprintln!("clipboard trace: {}", format!($($arg)*));
            }
        };
    }

    struct Atoms {
        clipboard: u32,
        targets: u32,
        uri_list: u32,
        utf8: u32,
        text_plain: u32,
        /// `text/plain;charset=utf-8` is a separate atom that the Wayland bridge asks
        /// for by name; without it a client that wants text/plain reads nothing.
        charset_plain: u32,
        gnome_copied: u32,
        incr: u32,
        property: u32,
    }

    impl Atoms {
        fn intern(conn: &RustConnection) -> Result<Self, String> {
            let name = |text: &str| -> Result<u32, String> {
                conn.intern_atom(false, text.as_bytes())
                    .map_err(|e| format!("X would not intern {text}: {e}"))?
                    .reply()
                    .map(|r| r.atom)
                    .map_err(|e| format!("X would not intern {text}: {e}"))
            };
            Ok(Self {
                clipboard: name("CLIPBOARD")?,
                targets: name("TARGETS")?,
                uri_list: name("text/uri-list")?,
                utf8: name("UTF8_STRING")?,
                text_plain: name("text/plain")?,
                charset_plain: name("text/plain;charset=utf-8")?,
                gnome_copied: name(GNOME_COPIED)?,
                incr: name("INCR")?,
                property: name("DOLPHINCRAFT_CLIP")?,
            })
        }
    }

    /// One `INCR` transfer in flight: who reads it, from which property, and what
    /// is left to send.
    struct Chunked {
        requestor: Window,
        property: u32,
        type_: u32,
        data: Vec<u8>,
        sent: usize,
    }

    fn make_window(conn: &RustConnection, screen: usize) -> Result<Window, String> {
        let root = conn
            .setup()
            .roots
            .get(screen)
            .map(|s| s.root)
            .ok_or_else(|| "the X display has no screen".to_string())?;
        let win: Window = conn.generate_id().map_err(|e| e.to_string())?;
        conn.create_window(
            x11rb::COPY_FROM_PARENT as u8,
            win,
            root,
            -1,
            -1,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )
        .map_err(|e| format!("the clipboard's own window could not be made ({e})"))?;
        conn.flush().map_err(|e| e.to_string())?;
        Ok(win)
    }

    /// Take `CLIPBOARD` with a helper window and serve it until another program
    /// takes the selection. Runs on its own thread: the window keeps drawing, and
    /// a request only arrives when someone pastes.
    pub fn own(
        conn: RustConnection,
        screen: usize,
        paths: Vec<PathBuf>,
        cut: bool,
    ) -> Result<(), String> {
        let atoms = Atoms::intern(&conn)?;
        let win = make_window(&conn, screen)?;
        conn.set_selection_owner(win, atoms.clipboard, x11rb::CURRENT_TIME)
            .map_err(|e| format!("the clipboard could not be taken ({e})"))?;
        conn.flush().map_err(|e| e.to_string())?;
        trace!("owning the clipboard with {} path(s), cut={cut}", paths.len());

        std::thread::spawn(move || {
            let mut chunked: Vec<Chunked> = Vec::new();
            loop {
                let event = match conn.wait_for_event() {
                    Ok(event) => event,
                    Err(e) => {
                        trace!("lost the X connection: {e}");
                        break;
                    }
                };
                match event {
                    Event::SelectionRequest(request) => {
                        if let Err(e) = serve(&conn, &atoms, &paths, cut, request, &mut chunked) {
                            trace!("a request could not be answered: {e}");
                        }
                    }
                    // Another program copied something: this list is history.
                    Event::SelectionClear(_) => {
                        trace!("another program took the clipboard");
                        break;
                    }
                    // The reader emptied an INCR property: send the next piece.
                    Event::PropertyNotify(note) => {
                        if let Some(ix) = chunked
                            .iter()
                            .position(|c| c.requestor == note.window && c.property == note.atom)
                        {
                            if let Err(e) = write_chunk(&conn, &mut chunked[ix]) {
                                trace!("a chunk could not be sent: {e}");
                            }
                        }
                    }
                    _ => {}
                }
            }
        });
        Ok(())
    }

    /// Answer one `SelectionRequest`: write the body into the property the asking
    /// program named, then tell it the property is there.
    fn serve(
        conn: &RustConnection,
        atoms: &Atoms,
        paths: &[PathBuf],
        cut: bool,
        request: SelectionRequestEvent,
        chunked: &mut Vec<Chunked>,
    ) -> Result<(), String> {
        let property = if request.property == x11rb::NONE {
            request.target
        } else {
            request.property
        };
        trace!(
            "asked for atom {} (property {}) by window {}",
            request.target,
            request.property,
            request.requestor
        );
        let mut answered = true;
        if request.target == atoms.targets {
            let list = [
                atoms.targets,
                atoms.uri_list,
                atoms.utf8,
                atoms.text_plain,
                atoms.charset_plain,
                atoms.gnome_copied,
            ];
            conn.change_property32(
                PropMode::REPLACE,
                request.requestor,
                property,
                AtomEnum::ATOM,
                &list,
            )
            .map_err(|e| format!("the offered types could not be written ({e})"))?;
        } else if request.target == atoms.uri_list
            || request.target == atoms.utf8
            || request.target == atoms.text_plain
            || request.target == atoms.charset_plain
            || request.target == atoms.gnome_copied
        {
            let (type_, body) = if request.target == atoms.uri_list {
                (atoms.uri_list, crate::dragout::uri_list(paths))
            } else if request.target == atoms.gnome_copied {
                (atoms.gnome_copied, super::gnome_copied(paths, cut))
            } else if request.target == atoms.text_plain || request.target == atoms.charset_plain {
                // The property's TYPE answers with the atom that was ASKED FOR: the
                // compositor's bridge rejects a text reply typed as something else, and
                // then a client asking for text/plain reads an empty string.
                (
                    request.target,
                    crate::dragout::plain_list(paths).replace('\n', "\r\n"),
                )
            } else {
                (atoms.utf8, crate::dragout::plain_list(paths))
            };
            if body.len() > INLINE_LIMIT {
                let total = body.len() as u32;
                conn.change_property32(
                    PropMode::REPLACE,
                    request.requestor,
                    property,
                    atoms.incr,
                    &[total],
                )
                .map_err(|e| format!("the size of the list could not be written ({e})"))?;
                conn.change_window_attributes(
                    request.requestor,
                    &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
                )
                .map_err(|e| format!("the transfer could not be watched ({e})"))?;
                chunked.push(Chunked {
                    requestor: request.requestor,
                    property,
                    type_,
                    data: body.into_bytes(),
                    sent: 0,
                });
            } else {
                conn.change_property8(
                    PropMode::REPLACE,
                    request.requestor,
                    property,
                    type_,
                    body.as_bytes(),
                )
                .map_err(|e| format!("the list could not be written ({e})"))?;
            }
        } else {
            answered = false;
        }
        conn.send_event(
            false,
            request.requestor,
            EventMask::NO_EVENT,
            SelectionNotifyEvent {
                response_type: SELECTION_NOTIFY_EVENT,
                sequence: 0,
                time: request.time,
                requestor: request.requestor,
                selection: request.selection,
                target: request.target,
                property: if answered { property } else { x11rb::NONE },
            },
        )
        .map_err(|e| format!("the transfer could not be announced ({e})"))?;
        conn.flush().map_err(|e| e.to_string())
    }

    /// Send the next piece of an `INCR` transfer, ending only after the reader has
    /// taken the last one (a zero-length write means "that was all").
    fn write_chunk(conn: &RustConnection, chunk: &mut Chunked) -> Result<(), String> {
        let remaining = chunk.data.len() - chunk.sent;
        let take = remaining.min(INLINE_LIMIT);
        let start = chunk.sent;
        let end = start + take;
        if take == 0 {
            trace!("the reader took the last piece");
        }
        conn.change_property8(
            PropMode::REPLACE,
            chunk.requestor,
            chunk.property,
            chunk.type_,
            &chunk.data[start..end],
        )
        .map_err(|e| format!("a chunk could not be written ({e})"))?;
        chunk.sent = end;
        conn.flush().map_err(|e| e.to_string())
    }

    /// Ask the current owner for the clipboard and return what it sends.
    pub fn read(conn: RustConnection, screen: usize) -> Option<(Vec<PathBuf>, bool)> {
        let atoms = Atoms::intern(&conn).ok()?;
        let win = make_window(&conn, screen).ok()?;
        // gnome-copied-files first: it is the only form that says cut or copy, and
        // it carries the same addresses the uri-list would.
        for target in [atoms.gnome_copied, atoms.uri_list, atoms.utf8] {
            match convert(&conn, &atoms, win, target) {
                Some(text) if !text.trim().is_empty() => {
                    let parsed = super::parse_paths(&text);
                    if !parsed.0.is_empty() {
                        return Some(parsed);
                    }
                }
                _ => continue,
            }
        }
        None
    }

    /// One `SelectionRequest` round trip, including an `INCR` conversation.
    fn convert(
        conn: &RustConnection,
        atoms: &Atoms,
        win: Window,
        target: u32,
    ) -> Option<String> {
        conn.convert_selection(win, atoms.clipboard, target, atoms.property, x11rb::CURRENT_TIME)
            .ok()?;
        conn.flush().ok()?;
        let deadline = Instant::now() + READ_TIMEOUT;
        let mut announced = false;
        let mut in_incr = false;
        let mut data: Vec<u8> = Vec::new();
        while Instant::now() < deadline {
            let event = match conn.poll_for_event() {
                Ok(Some(event)) => event,
                Ok(None) => {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                Err(_) => return None,
            };
            match event {
                Event::SelectionNotify(note) => {
                    if note.property == x11rb::NONE {
                        return None; // this target is not offered
                    }
                    announced = true;
                    // The property is already written; read it once here rather than
                    // waiting for its PropertyNotify, whose order is not guaranteed.
                    let reply = conn
                        .get_property(true, win, atoms.property, AtomEnum::ANY, 0, 0x1FFF_FFFF)
                        .ok()?
                        .reply()
                        .ok()?;
                    if reply.type_ == atoms.incr {
                        in_incr = true;
                        continue;
                    }
                    data.extend_from_slice(&reply.value);
                    break;
                }
                Event::PropertyNotify(note) if in_incr && note.atom == atoms.property => {
                    let reply = conn
                        .get_property(true, win, atoms.property, AtomEnum::ANY, 0, 0x1FFF_FFFF)
                        .ok()?
                        .reply()
                        .ok()?;
                    if reply.value.is_empty() {
                        break; // the terminator of an INCR transfer
                    }
                    data.extend_from_slice(&reply.value);
                }
                _ => {}
            }
        }
        if !announced {
            return None;
        }
        Some(String::from_utf8_lossy(&data).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris_and_plain_paths_both_decode() {
        let (paths, cut) = parse_paths("file:///home/a/one%20two.png\r\nfile:///home/a/b.png\r\n");
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0], PathBuf::from("/home/a/one two.png"));
        assert!(!cut);

        let (paths, cut) = parse_paths("cut\nfile:///home/a/b.png\n");
        assert_eq!(paths, vec![PathBuf::from("/home/a/b.png")]);
        assert!(cut);

        let (paths, _) = parse_paths("/home/a/b.png\n/home/a/c.png\n");
        assert_eq!(paths.len(), 2);
    }

    #[test]
    fn gnome_body_names_the_intent() {
        assert!(gnome_copied(&[PathBuf::from("/tmp/x.png")], true).starts_with("cut\nfile:///tmp/x.png"));
        assert!(gnome_copied(&[PathBuf::from("/tmp/x.png")], false).starts_with("copy\n"));
    }

    #[test]
    fn comments_and_blanks_are_skipped() {
        let (paths, _) = parse_paths("# a note\r\n\r\nfile:///tmp/x.png\r\n");
        assert_eq!(paths, vec![PathBuf::from("/tmp/x.png")]);
    }

    /// The half that only a real X server can answer: take `CLIPBOARD`, then ask for
    /// it back, and get the same paths and the same cut/copy intent.
    #[test]
    fn the_clipboard_round_trips_through_x() {
        if std::env::var_os("DISPLAY").is_none() {
            eprintln!("no X display — the clipboard round trip is skipped");
            return;
        }
        let dir = std::env::temp_dir().join("dolphincraft-clip-test");
        std::fs::create_dir_all(&dir).ok();
        let a = dir.join("clip test one.png");
        let b = dir.join("clip-test-two.png");
        publish(&[a.clone(), b.clone()], true).expect("the clipboard was not taken");
        std::thread::sleep(Duration::from_millis(150));
        let (paths, cut) = read();
        assert_eq!(paths, vec![a, b], "the clipboard gave back what it was given");
        assert!(cut, "a cut stayed a cut");
    }

    /// Not part of the suite (`cargo test -- --ignored`): holds the clipboard for a
    /// few seconds so another program can be pointed at it from a shell —
    /// `wl-paste -l` shows whether KWin's bridge carried the types to Wayland, and
    /// `wl-paste --type text/uri-list` reads the addresses.
    #[test]
    #[ignore]
    fn hold_the_clipboard_for_inspection() {
        let dir = std::env::temp_dir().join("dolphincraft-clip-test");
        std::fs::create_dir_all(&dir).ok();
        let a = dir.join("bridge probe.png");
        publish(&[a], false).expect("the clipboard was not taken");
        eprintln!("holding the clipboard for 20 seconds");
        std::thread::sleep(Duration::from_secs(20));
    }
}
