// Adapted from Herdr fc0f99a5 src/pane/cursor.rs (Apache-2.0).
// Only observe the DECSCUSR sequences written by src/protocol/render_ansi.rs.
// Keep the exact shape, including its blink bit. Ghostty and xterm have
// different defaults, so copying Ghostty's inferred style would change a
// session that never explicitly selected one.

#[derive(Default)]
enum State {
    #[default]
    Ground,
    Escape,
    Csi,
    Parameter(u8),
    Space(u8),
    SoftReset,
}

#[derive(Default)]
pub(super) struct TuiCursor {
    state: State,
    shape: u8,
}

impl TuiCursor {
    pub(super) fn new(id: &str) -> Option<Self> {
        (protocol::valid_tui_id(id) || super::paired_tui(id)).then(Self::default)
    }

    // One fixed-size state per Herdr client. The PTY can split an escape
    // sequence between arbitrary reads. Never retain or replay input bytes.
    pub(super) fn observe(&mut self, mut bytes: &[u8]) {
        use State::*;
        while !bytes.is_empty() {
            if matches!(self.state, Ground) {
                let Some(escape) = bytes.iter().position(|&b| b == 0x1b) else {
                    return;
                };
                bytes = &bytes[escape..];
            }
            self.state = match (&self.state, bytes[0]) {
                (_, 0x1b) => Escape,
                (Escape, b'[') => Csi,
                (Csi, digit @ b'0'..=b'6') => Parameter(digit - b'0'),
                (Csi, b' ') => Space(0),
                (Parameter(n), b' ') => Space(*n),
                (Space(n), b'q') => {
                    self.shape = *n;
                    Ground
                }
                (Csi, b'!') => SoftReset,
                (SoftReset, b'p') | (Escape, b'c') => {
                    self.shape = 0;
                    Ground
                }
                _ => Ground,
            };
            bytes = &bytes[1..];
        }
    }

    pub(super) fn append(&self, frame: &mut Vec<u8>) {
        if self.shape != 0 {
            frame.extend_from_slice(&[0x1b, b'[', b'0' + self.shape, b' ', b'q']);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn herdr_cursor_keeps_all_six_blink_variants_split_across_reads() {
        let mut cursor = TuiCursor::default();
        for n in 1..=6 {
            let set = format!("\x1b[{n} q");
            for b in set.bytes() {
                cursor.observe(&[b]);
            }
            cursor.observe(b"\x1b[?25l\x1b[7 q\x1b[12 q\x1b[?2 q\x1b[5;r");
            let mut frame = Vec::new();
            cursor.append(&mut frame);
            assert_eq!(frame, set.as_bytes());
        }
    }

    #[test]
    fn herdr_cursor_reset_and_defaults_leave_the_viewer_style_alone() {
        let mut frame = Vec::new();
        let mut cursor = TuiCursor::default();
        cursor.append(&mut frame);
        for reset in ["\x1b[0 q", "\x1b[ q", "\x1bc", "\x1b[!p"] {
            cursor.observe(b"\x1b[4 q");
            cursor.observe(reset.as_bytes());
            cursor.append(&mut frame);
        }
        assert!(frame.is_empty());
        assert!(TuiCursor::new("mode-terminal-abc").is_none());
        assert!(TuiCursor::new("tui-paired-owner-herdr-client").is_none());
    }
}
