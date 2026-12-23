//! Ghostty's terminal engine, for what the agents host asks of it: feed it a program's output,
//! then read back the screen, the cursor and the modes.

#[allow(
    non_camel_case_types,
    non_upper_case_globals,
    non_snake_case,
    clippy::all
)]
mod ffi;

use std::ffi::c_void;
use std::{fmt, mem, ptr, slice};

const GRAPHEME_CLUSTER: u16 = 2027;
/// What one terminal's history may take, however wide its lines are. Ghostty's own default.
const SCROLLBACK_BYTES: usize = 10_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(ffi::GhosttyResult);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ghostty error {}", self.0)
    }
}

impl std::error::Error for Error {}

fn check(result: ffi::GhosttyResult) -> Result<(), Error> {
    if result == ffi::GhosttyResult_GHOSTTY_SUCCESS {
        Ok(())
    } else {
        Err(Error(result))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveScreen {
    Primary,
    Alternate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    /// The column and row, unless the cursor is off screen.
    pub place: Option<(u16, u16)>,
    pub visible: bool,
}

#[derive(Default)]
struct Callbacks {
    pwd_changes: Vec<Vec<u8>>,
}

pub struct Terminal {
    raw: ffi::GhosttyTerminal,
    callbacks: Box<Callbacks>,
}

// SAFETY: the handle is only reached through `&self` and `&mut self`, and isn't tied to a thread.
unsafe impl Send for Terminal {}

unsafe extern "C" fn pwd_changed(terminal: ffi::GhosttyTerminal, userdata: *mut c_void) {
    if terminal.is_null() || userdata.is_null() {
        return;
    }
    let mut pwd = ffi::GhosttyString::default();
    // SAFETY: the terminal is live for the callback, and `pwd` is the type this value has.
    let result = unsafe {
        ffi::ghostty_terminal_get(
            terminal,
            ffi::GhosttyTerminalData_GHOSTTY_TERMINAL_DATA_PWD,
            (&raw mut pwd).cast(),
        )
    };
    if check(result).is_err() || (pwd.ptr.is_null() && pwd.len != 0) {
        return;
    }
    let bytes = if pwd.len == 0 {
        Vec::new()
    } else {
        // SAFETY: the engine keeps the string alive until the callback returns.
        unsafe { slice::from_raw_parts(pwd.ptr, pwd.len) }.to_vec()
    };
    // SAFETY: `userdata` is the boxed `Callbacks` this terminal was given.
    unsafe { &mut *userdata.cast::<Callbacks>() }
        .pwd_changes
        .push(bytes);
}

fn screen_point(x: u16, y: u32) -> ffi::GhosttyPoint {
    ffi::GhosttyPoint {
        tag: ffi::GhosttyPointTag_GHOSTTY_POINT_TAG_SCREEN,
        value: ffi::GhosttyPointValue {
            coordinate: ffi::GhosttyPointCoordinate { x, y },
        },
    }
}

impl Terminal {
    /// `max_scrollback` is in lines, give or take the page (about 400 KB) the engine drops at once.
    pub fn new(cols: u16, rows: u16, max_scrollback: usize) -> Result<Self, Error> {
        let mut raw = ptr::null_mut();
        // SAFETY: a null allocator means the default one, and `raw` is a valid out pointer.
        check(unsafe { ffi::ghostty_terminal_new(ptr::null(), &mut raw, cols, rows) })?;
        let mut terminal = Self {
            raw,
            callbacks: Box::default(),
        };
        let max_bytes = SCROLLBACK_BYTES;
        let no_images = 0_u64;
        let no_glyphs = false;
        let graphemes = ffi::GhosttyTerminalModeConfig {
            mode: GRAPHEME_CLUSTER,
            value: true,
        };
        let userdata = (&raw mut *terminal.callbacks).cast::<c_void>();
        // SAFETY: each value has the type its option documents. The engine copies the plain ones
        // and keeps the callback and its boxed state, which live as long as the terminal.
        unsafe {
            terminal.set(
                ffi::GhosttyTerminalOption_GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_STORAGE_LIMIT,
                (&raw const no_images).cast(),
            )?;
            terminal.set(
                ffi::GhosttyTerminalOption_GHOSTTY_TERMINAL_OPT_GLYPH_PROTOCOL,
                (&raw const no_glyphs).cast(),
            )?;
            terminal.set(
                ffi::GhosttyTerminalOption_GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES,
                (&raw const max_bytes).cast(),
            )?;
            terminal.set(
                ffi::GhosttyTerminalOption_GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES,
                (&raw const max_scrollback).cast(),
            )?;
            terminal.set(
                ffi::GhosttyTerminalOption_GHOSTTY_TERMINAL_OPT_MODE_DEFAULT,
                (&raw const graphemes).cast(),
            )?;
            terminal.set(
                ffi::GhosttyTerminalOption_GHOSTTY_TERMINAL_OPT_USERDATA,
                userdata,
            )?;
            terminal.set(
                ffi::GhosttyTerminalOption_GHOSTTY_TERMINAL_OPT_PWD_CHANGED,
                (pwd_changed as *const ()).cast(),
            )?;
        }
        Ok(terminal)
    }

    unsafe fn set(
        &mut self,
        option: ffi::GhosttyTerminalOption,
        value: *const c_void,
    ) -> Result<(), Error> {
        // SAFETY: the caller passes a value of the option's type.
        check(unsafe { ffi::ghostty_terminal_set(self.raw, option, value) })
    }

    unsafe fn get<T>(&self, data: ffi::GhosttyTerminalData, mut value: T) -> Result<T, Error> {
        // SAFETY: the caller passes a value of the data's type for the engine to fill in.
        check(unsafe { ffi::ghostty_terminal_get(self.raw, data, (&raw mut value).cast()) })?;
        Ok(value)
    }

    pub fn write(&mut self, bytes: &[u8]) {
        // SAFETY: the handle is live and the bytes outlast the call.
        unsafe { ffi::ghostty_terminal_vt_write(self.raw, bytes.as_ptr(), bytes.len()) }
    }

    pub fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        cell_width_px: u32,
        cell_height_px: u32,
    ) -> Result<(), Error> {
        // SAFETY: the handle is live and the sizes are plain values.
        check(unsafe {
            ffi::ghostty_terminal_resize(
                self.raw,
                cols,
                rows,
                cell_width_px.max(1),
                cell_height_px.max(1),
            )
        })
    }

    pub fn take_pwd_changes(&mut self) -> Vec<Vec<u8>> {
        mem::take(&mut self.callbacks.pwd_changes)
    }

    pub fn mode_get(&self, mode: u16) -> Result<bool, Error> {
        let config = ffi::GhosttyTerminalModeConfig { mode, value: false };
        // SAFETY: a mode is read through its config.
        unsafe { self.get(ffi::GhosttyTerminalData_GHOSTTY_TERMINAL_DATA_MODE, config) }
            .map(|config| config.value)
    }

    pub fn active_screen(&self) -> Result<ActiveScreen, Error> {
        let primary = ffi::GhosttyTerminalScreen_GHOSTTY_TERMINAL_SCREEN_PRIMARY;
        // SAFETY: the active screen is a `GhosttyTerminalScreen`.
        let screen = unsafe {
            self.get(
                ffi::GhosttyTerminalData_GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN,
                primary,
            )
        }?;
        Ok(
            if screen == ffi::GhosttyTerminalScreen_GHOSTTY_TERMINAL_SCREEN_ALTERNATE {
                ActiveScreen::Alternate
            } else {
                ActiveScreen::Primary
            },
        )
    }

    /// The rows on screen and in history together.
    pub fn total_rows(&self) -> Result<usize, Error> {
        // SAFETY: this count is a `size_t`.
        unsafe {
            self.get(
                ffi::GhosttyTerminalData_GHOSTTY_TERMINAL_DATA_TOTAL_ROWS,
                0_usize,
            )
        }
    }

    pub fn cols(&self) -> Result<u16, Error> {
        // SAFETY: the width is a `uint16_t`.
        unsafe { self.get(ffi::GhosttyTerminalData_GHOSTTY_TERMINAL_DATA_COLS, 0_u16) }
    }

    pub fn rows(&self) -> Result<u16, Error> {
        // SAFETY: the height is a `uint16_t`.
        unsafe { self.get(ffi::GhosttyTerminalData_GHOSTTY_TERMINAL_DATA_ROWS, 0_u16) }
    }

    pub fn cursor_y(&self) -> Result<u16, Error> {
        // SAFETY: the cursor's row is a `uint16_t`.
        unsafe {
            self.get(
                ffi::GhosttyTerminalData_GHOSTTY_TERMINAL_DATA_CURSOR_Y,
                0_u16,
            )
        }
    }

    pub fn cursor(&self) -> Result<Cursor, Error> {
        let mut state = ptr::null_mut();
        // SAFETY: a null allocator means the default one, and `state` is a valid out pointer.
        check(unsafe { ffi::ghostty_render_state_new(ptr::null(), &mut state) })?;
        let mut cursor = ffi::GhosttyRenderStateCursor {
            size: mem::size_of::<ffi::GhosttyRenderStateCursor>(),
            ..Default::default()
        };
        // SAFETY: both handles are live, `cursor` is the type this value has, and the state is
        // freed once.
        let read = unsafe {
            let read = check(ffi::ghostty_render_state_update(state, self.raw)).and_then(|()| {
                check(ffi::ghostty_render_state_get(
                    state,
                    ffi::GhosttyRenderStateData_GHOSTTY_RENDER_STATE_DATA_CURSOR,
                    (&raw mut cursor).cast(),
                ))
            });
            ffi::ghostty_render_state_free(state);
            read
        };
        read?;
        Ok(Cursor {
            place: cursor
                .viewport_has_value
                .then_some((cursor.viewport_x, cursor.viewport_y)),
            visible: cursor.visible,
        })
    }

    /// The text between two places, with wrapped lines joined.
    pub fn read_text_screen(&self, start: (u16, u32), end: (u16, u32)) -> Result<String, Error> {
        self.read(
            start,
            end,
            ffi::GhosttyFormatterFormat_GHOSTTY_FORMATTER_FORMAT_PLAIN,
            true,
        )
    }

    /// The same with its colors and styles, one line per row.
    pub fn read_ansi_screen(&self, start: (u16, u32), end: (u16, u32)) -> Result<String, Error> {
        self.read(
            start,
            end,
            ffi::GhosttyFormatterFormat_GHOSTTY_FORMATTER_FORMAT_VT,
            false,
        )
    }

    fn grid_ref(&self, (x, y): (u16, u32)) -> Result<ffi::GhosttyGridRef, Error> {
        let mut place = ffi::GhosttyGridRef {
            size: mem::size_of::<ffi::GhosttyGridRef>(),
            ..Default::default()
        };
        // SAFETY: the handle is live and `place` is a valid out pointer with its size set.
        check(unsafe { ffi::ghostty_terminal_grid_ref(self.raw, screen_point(x, y), &mut place) })?;
        Ok(place)
    }

    fn read(
        &self,
        start: (u16, u32),
        end: (u16, u32),
        emit: ffi::GhosttyFormatterFormat,
        unwrap: bool,
    ) -> Result<String, Error> {
        let selection = ffi::GhosttySelection {
            size: mem::size_of::<ffi::GhosttySelection>(),
            start: self.grid_ref(start)?,
            end: self.grid_ref(end)?,
            rectangle: false,
        };
        let options = ffi::GhosttyFormatterTerminalOptions {
            size: mem::size_of::<ffi::GhosttyFormatterTerminalOptions>(),
            emit,
            unwrap,
            trim: true,
            extra: ffi::GhosttyFormatterTerminalExtra {
                size: mem::size_of::<ffi::GhosttyFormatterTerminalExtra>(),
                screen: ffi::GhosttyFormatterScreenExtra {
                    size: mem::size_of::<ffi::GhosttyFormatterScreenExtra>(),
                    ..Default::default()
                },
                ..Default::default()
            },
            selection: &selection,
        };
        let mut formatter: ffi::GhosttyFormatter = ptr::null_mut();
        let mut text = ptr::null_mut();
        let mut len = 0_usize;
        // SAFETY: the selection outlives the formatter, which is freed once, and the text it
        // allocated is copied before it is given back.
        unsafe {
            check(ffi::ghostty_formatter_terminal_new(
                ptr::null(),
                &mut formatter,
                self.raw,
                options,
            ))?;
            let formatted = check(ffi::ghostty_formatter_format_alloc(
                formatter,
                ptr::null(),
                &mut text,
                &mut len,
            ));
            ffi::ghostty_formatter_free(formatter);
            formatted?;
            if text.is_null() {
                return Ok(String::new());
            }
            let copy = String::from_utf8_lossy(slice::from_raw_parts(text, len)).into_owned();
            ffi::ghostty_free(ptr::null(), text, len);
            Ok(copy)
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // SAFETY: the handle is freed once, here.
        unsafe { ffi::ghostty_terminal_free(self.raw) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_text_cursor_modes_and_folder() {
        let mut terminal = Terminal::new(20, 4, 0).unwrap();
        terminal.write(b"one\r\n\x1b[1mtwo\x1b[0m\x1b[?2004h\x1b]7;file://host/tmp\x07");
        assert_eq!(terminal.cols(), Ok(20));
        assert_eq!(terminal.rows(), Ok(4));
        let end = (19, terminal.total_rows().unwrap() as u32 - 1);
        assert_eq!(
            terminal.read_text_screen((0, 0), end).unwrap().trim_end(),
            "one\ntwo"
        );
        assert!(terminal
            .read_ansi_screen((0, 0), end)
            .unwrap()
            .contains("\x1b["));
        assert_eq!(terminal.cursor_y(), Ok(1));
        assert_eq!(terminal.cursor().unwrap().place, Some((3, 1)));
        assert_eq!(terminal.mode_get(2004), Ok(true));
        assert_eq!(terminal.take_pwd_changes(), [b"file://host/tmp".to_vec()]);
        assert!(terminal.take_pwd_changes().is_empty());
    }

    #[test]
    fn keeps_as_many_lines_of_history_as_it_was_asked_to() {
        let mut terminal = Terminal::new(80, 10, 5_000).unwrap();
        for line in 0..20_000 {
            terminal.write(format!("line {line}\r\n").as_bytes());
        }
        let rows = terminal.total_rows().unwrap();
        assert!((4_000..6_000).contains(&rows), "{rows}");
    }

    #[test]
    fn follows_a_program_onto_the_alternate_screen_and_off_screen_cursors() {
        let mut terminal = Terminal::new(20, 4, 0).unwrap();
        assert_eq!(terminal.active_screen(), Ok(ActiveScreen::Primary));
        terminal.write(b"\x1b[?1049h\x1b[?25l");
        assert_eq!(terminal.active_screen(), Ok(ActiveScreen::Alternate));
        assert!(!terminal.cursor().unwrap().visible);
        terminal.resize(30, 6, 0, 0).unwrap();
        assert_eq!(terminal.cols(), Ok(30));
    }
}
