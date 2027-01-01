//! Pure-Rust terminal state engine backed by `wezterm-term`, for what the agents host asks of it:
//! feed it a program's output, then read back the screen, styles, cursor, modes, and OSC 7 folder.

use std::fmt::{self, Write as _};
use std::io;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use wezterm_surface::CursorVisibility;
use wezterm_term::color::{ColorAttribute, ColorPalette};
use wezterm_term::{
    Alert, AlertHandler, Blink, CellAttributes, Intensity, Line, MouseEncoding,
    Terminal as WezTerminal, TerminalConfiguration, TerminalSize, Underline,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("terminal engine error")
    }
}

impl std::error::Error for Error {}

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

#[derive(Debug)]
struct Config {
    scrollback: usize,
}

impl TerminalConfiguration for Config {
    fn scrollback_size(&self) -> usize {
        self.scrollback
    }

    fn color_palette(&self) -> ColorPalette {
        ColorPalette::default()
    }

    fn enable_kitty_graphics(&self) -> bool {
        true
    }
}

struct PwdAlert(Arc<AtomicBool>);

impl AlertHandler for PwdAlert {
    fn alert(&mut self, alert: Alert) {
        if matches!(alert, Alert::CurrentWorkingDirectoryChanged) {
            self.0.store(true, Ordering::Release);
        }
    }
}

pub struct Terminal {
    inner: WezTerminal,
    pwd_dirty: Arc<AtomicBool>,
    pwd_changes: Vec<Vec<u8>>,
}

impl Terminal {
    pub fn new(cols: u16, rows: u16, max_scrollback: usize) -> Result<Self, Error> {
        let size = TerminalSize {
            rows: usize::from(rows.max(1)),
            cols: usize::from(cols.max(1)),
            pixel_width: 0,
            pixel_height: 0,
            dpi: 96,
        };
        let config: Arc<dyn TerminalConfiguration + Send + Sync> = Arc::new(Config {
            scrollback: max_scrollback,
        });
        let mut inner = WezTerminal::new(
            size,
            config,
            "misty",
            env!("CARGO_PKG_VERSION"),
            Box::new(io::sink()),
        );
        let pwd_dirty = Arc::new(AtomicBool::new(false));
        inner.set_notification_handler(Box::new(PwdAlert(Arc::clone(&pwd_dirty))));
        Ok(Self {
            inner,
            pwd_dirty,
            pwd_changes: Vec::new(),
        })
    }

    pub fn write(&mut self, bytes: &[u8]) {
        self.inner.advance_bytes(bytes);
        if self.pwd_dirty.swap(false, Ordering::AcqRel) {
            if let Some(url) = self.inner.get_current_dir() {
                self.pwd_changes.push(url.as_str().as_bytes().to_vec());
            }
        }
    }

    pub fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        cell_width_px: u32,
        cell_height_px: u32,
    ) -> Result<(), Error> {
        let cols = usize::from(cols.max(1));
        let rows = usize::from(rows.max(1));
        self.inner.resize(TerminalSize {
            rows,
            cols,
            pixel_width: cols.saturating_mul(cell_width_px as usize),
            pixel_height: rows.saturating_mul(cell_height_px as usize),
            dpi: 96,
        });
        Ok(())
    }

    pub fn take_pwd_changes(&mut self) -> Vec<Vec<u8>> {
        mem::take(&mut self.pwd_changes)
    }

    pub fn mode_get(&self, mode: u16) -> Result<bool, Error> {
        let enabled = match mode {
            1 => self.inner.application_cursor_keys_enabled(),
            7 => self.inner.dec_auto_wrap_enabled(),
            66 => self.inner.application_keypad_enabled(),
            1000 => self.inner.mouse_tracking_enabled(),
            1002 => self.inner.button_event_mouse_enabled(),
            1003 => self.inner.any_event_mouse_enabled(),
            1004 => self.inner.focus_tracking_enabled(),
            1005 => self.inner.get_mouse_encoding() == MouseEncoding::Utf8,
            1006 => self.inner.get_mouse_encoding() == MouseEncoding::SGR,
            1016 => self.inner.get_mouse_encoding() == MouseEncoding::SgrPixels,
            2004 => self.inner.bracketed_paste_enabled(),
            _ => false,
        };
        Ok(enabled)
    }

    pub fn active_screen(&self) -> Result<ActiveScreen, Error> {
        Ok(if self.inner.is_alt_screen_active() {
            ActiveScreen::Alternate
        } else {
            ActiveScreen::Primary
        })
    }

    /// The rows on screen and in history together.
    pub fn total_rows(&self) -> Result<usize, Error> {
        Ok(self.inner.screen().scrollback_rows())
    }

    pub fn cols(&self) -> Result<u16, Error> {
        Ok(u16::try_from(self.inner.get_size().cols).unwrap_or(u16::MAX))
    }

    pub fn rows(&self) -> Result<u16, Error> {
        Ok(u16::try_from(self.inner.get_size().rows).unwrap_or(u16::MAX))
    }

    pub fn cursor_y(&self) -> Result<u16, Error> {
        let y = self.inner.cursor_pos().y.max(0);
        Ok(u16::try_from(y).unwrap_or(u16::MAX))
    }

    pub fn cursor(&self) -> Result<Cursor, Error> {
        let pos = self.inner.cursor_pos();
        let size = self.inner.get_size();
        let in_bounds = pos.y >= 0 && (pos.y as usize) < size.rows;
        let place = in_bounds.then(|| {
            let x = pos.x.min(size.cols.saturating_sub(1));
            (
                u16::try_from(x).unwrap_or(u16::MAX),
                u16::try_from(pos.y).unwrap_or(u16::MAX),
            )
        });
        Ok(Cursor {
            place,
            visible: pos.visibility == CursorVisibility::Visible,
        })
    }

    /// The text between two places, with wrapped lines joined.
    pub fn read_text_screen(&self, start: (u16, u32), end: (u16, u32)) -> Result<String, Error> {
        let screen = self.inner.screen();
        let total = screen.scrollback_rows();
        if total == 0 {
            return Ok(String::new());
        }
        let first = (start.1 as usize).min(total.saturating_sub(1));
        let last = (end.1 as usize).min(total.saturating_sub(1));
        if first > last {
            return Ok(String::new());
        }
        let mut out = String::new();
        screen.with_phys_lines(first..last + 1, |lines| {
            for (offset, line) in lines.iter().enumerate() {
                let row = first + offset;
                let col_start = if row == first {
                    usize::from(start.0)
                } else {
                    0
                };
                let col_end = if row == last {
                    usize::from(end.0) + 1
                } else {
                    line.len()
                };
                let slice = line_plain_slice(line, col_start, col_end);
                let wrapped = line.last_cell_was_wrapped();
                if wrapped {
                    out.push_str(&slice);
                } else {
                    out.push_str(slice.trim_end_matches(' '));
                    if row < last {
                        out.push('\n');
                    }
                }
            }
        });
        while out.ends_with('\n') {
            out.pop();
        }
        Ok(out)
    }

    /// The same with its colors and styles, one line per row.
    pub fn read_ansi_screen(&self, start: (u16, u32), end: (u16, u32)) -> Result<String, Error> {
        let screen = self.inner.screen();
        let total = screen.scrollback_rows();
        if total == 0 {
            return Ok(String::new());
        }
        let first = (start.1 as usize).min(total.saturating_sub(1));
        let last = (end.1 as usize).min(total.saturating_sub(1));
        if first > last {
            return Ok(String::new());
        }
        let mut out = String::new();
        let default_attrs = CellAttributes::blank();
        screen.with_phys_lines(first..last + 1, |lines| {
            for (offset, line) in lines.iter().enumerate() {
                let row = first + offset;
                if offset > 0 {
                    out.push('\n');
                }
                let col_start = if row == first {
                    usize::from(start.0)
                } else {
                    0
                };
                let col_end = if row == last {
                    usize::from(end.0) + 1
                } else {
                    line.len()
                };
                write_ansi_line(&mut out, line, col_start, col_end, &default_attrs);
            }
        });
        Ok(out)
    }
}

fn line_plain_slice(line: &Line, col_start: usize, col_end: usize) -> String {
    let mut text = String::new();
    for cell in line.visible_cells() {
        let idx = cell.cell_index();
        if idx < col_start {
            continue;
        }
        if idx >= col_end {
            break;
        }
        text.push_str(cell.str());
    }
    text
}

fn is_default_blank(text: &str, attrs: &CellAttributes, default_attrs: &CellAttributes) -> bool {
    (text.is_empty() || text == " ") && sgr_equal(attrs, default_attrs)
}

fn sgr_equal(a: &CellAttributes, b: &CellAttributes) -> bool {
    a.intensity() == b.intensity()
        && a.underline() == b.underline()
        && a.blink() == b.blink()
        && a.italic() == b.italic()
        && a.reverse() == b.reverse()
        && a.strikethrough() == b.strikethrough()
        && a.invisible() == b.invisible()
        && a.overline() == b.overline()
        && a.foreground() == b.foreground()
        && a.background() == b.background()
        && a.underline_color() == b.underline_color()
}

fn write_ansi_line(
    out: &mut String,
    line: &Line,
    col_start: usize,
    col_end: usize,
    default_attrs: &CellAttributes,
) {
    let cells: Vec<(String, CellAttributes)> = line
        .visible_cells()
        .filter(|cell| {
            let idx = cell.cell_index();
            idx >= col_start && idx < col_end
        })
        .map(|cell| (cell.str().to_owned(), cell.attrs().clone_sgr_only()))
        .collect();
    let keep = cells
        .iter()
        .rposition(|(text, attrs)| !is_default_blank(text, attrs, default_attrs))
        .map_or(0, |last| last + 1);
    let mut active = default_attrs.clone();
    for (text, attrs) in &cells[..keep] {
        if !sgr_equal(&active, attrs) {
            write_sgr(out, attrs, default_attrs);
            active = attrs.clone();
        }
        out.push_str(text);
    }
    if !sgr_equal(&active, default_attrs) {
        out.push_str("\x1b[0m");
    }
}

fn push_color(codes: &mut Vec<String>, color: ColorAttribute, fg: bool) {
    match color {
        ColorAttribute::Default => {}
        ColorAttribute::PaletteIndex(idx) => {
            if idx < 8 {
                codes.push(format!("{}", if fg { 30 + idx } else { 40 + idx }));
            } else if idx < 16 {
                codes.push(format!(
                    "{}",
                    if fg { 90 + (idx - 8) } else { 100 + (idx - 8) }
                ));
            } else {
                codes.push(format!("{};5;{idx}", if fg { 38 } else { 48 }));
            }
        }
        ColorAttribute::TrueColorWithPaletteFallback(rgba, _)
        | ColorAttribute::TrueColorWithDefaultFallback(rgba) => {
            let (r, g, b, _) = rgba.to_srgb_u8();
            codes.push(format!("{};2;{r};{g};{b}", if fg { 38 } else { 48 }));
        }
    }
}

fn write_sgr(out: &mut String, attrs: &CellAttributes, default_attrs: &CellAttributes) {
    if sgr_equal(attrs, default_attrs) {
        out.push_str("\x1b[0m");
        return;
    }
    let mut codes: Vec<String> = vec!["0".to_owned()];
    match attrs.intensity() {
        Intensity::Bold => codes.push("1".to_owned()),
        Intensity::Half => codes.push("2".to_owned()),
        Intensity::Normal => {}
    }
    if attrs.italic() {
        codes.push("3".to_owned());
    }
    match attrs.underline() {
        Underline::None => {}
        Underline::Single => codes.push("4".to_owned()),
        Underline::Double => codes.push("4:2".to_owned()),
        Underline::Curly => codes.push("4:3".to_owned()),
        Underline::Dotted => codes.push("4:4".to_owned()),
        Underline::Dashed => codes.push("4:5".to_owned()),
    }
    match attrs.blink() {
        Blink::None => {}
        Blink::Slow => codes.push("5".to_owned()),
        Blink::Rapid => codes.push("6".to_owned()),
    }
    if attrs.reverse() {
        codes.push("7".to_owned());
    }
    if attrs.invisible() {
        codes.push("8".to_owned());
    }
    if attrs.strikethrough() {
        codes.push("9".to_owned());
    }
    if attrs.overline() {
        codes.push("53".to_owned());
    }
    push_color(&mut codes, attrs.foreground(), true);
    push_color(&mut codes, attrs.background(), false);
    match attrs.underline_color() {
        ColorAttribute::Default => {}
        ColorAttribute::PaletteIndex(idx) => codes.push(format!("58;5;{idx}")),
        ColorAttribute::TrueColorWithPaletteFallback(rgba, _)
        | ColorAttribute::TrueColorWithDefaultFallback(rgba) => {
            let (r, g, b, _) = rgba.to_srgb_u8();
            codes.push(format!("58;2;{r};{g};{b}"));
        }
    }
    let _ = write!(out, "\x1b[{}m", codes.join(";"));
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
