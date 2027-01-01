use crate::docs::rtf::limits::enforce;
use crate::docs::rtf::{RtfError, RtfLimits};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Token<'a> {
    GroupStart,
    GroupEnd,
    ControlWord {
        name: &'a str,
        parameter: Option<i32>,
    },
    ControlSymbol(u8),
    HexByte(u8),
    Text(&'a [u8]),
}

#[derive(Debug)]
pub(crate) struct Lexer<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Lexer<'a> {
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    pub(crate) fn next_token(&mut self) -> Result<Option<Token<'a>>, RtfError> {
        loop {
            let Some(&byte) = self.bytes.get(self.position) else {
                return Ok(None);
            };
            match byte {
                b'{' => {
                    self.position += 1;
                    return Ok(Some(Token::GroupStart));
                }
                b'}' => {
                    self.position += 1;
                    return Ok(Some(Token::GroupEnd));
                }
                b'\\' => return self.lex_escape().map(Some),
                b'\r' | b'\n' => {
                    self.position += 1;
                }
                0 => {
                    self.position += 1;
                }
                _ => {
                    let start = self.position;
                    while let Some(&next) = self.bytes.get(self.position) {
                        if matches!(next, b'{' | b'}' | b'\\' | b'\r' | b'\n' | 0) {
                            break;
                        }
                        self.position += 1;
                    }
                    return Ok(Some(Token::Text(&self.bytes[start..self.position])));
                }
            }
        }
    }

    pub(crate) fn take_binary(&mut self, length: usize) -> Result<&'a [u8], RtfError> {
        let end = self
            .position
            .checked_add(length)
            .filter(|end| *end <= self.bytes.len())
            .ok_or(RtfError::Malformed {
                reason: "a \\bin payload declares more bytes than the stream holds",
            })?;
        let payload = &self.bytes[self.position..end];
        self.position = end;
        Ok(payload)
    }

    fn lex_escape(&mut self) -> Result<Token<'a>, RtfError> {
        debug_assert_eq!(self.bytes.get(self.position), Some(&b'\\'));
        self.position += 1;
        let Some(&byte) = self.bytes.get(self.position) else {
            return Err(RtfError::Malformed {
                reason: "the stream ends in a backslash",
            });
        };
        if byte.is_ascii_alphabetic() {
            return self.lex_control_word();
        }
        self.position += 1;
        match byte {
            b'\'' => self.lex_hex_byte(),
            b'\r' | b'\n' => {
                if byte == b'\r' && self.bytes.get(self.position) == Some(&b'\n') {
                    self.position += 1;
                }
                Ok(Token::ControlWord {
                    name: "par",
                    parameter: None,
                })
            }
            _ => Ok(Token::ControlSymbol(byte)),
        }
    }

    fn lex_control_word(&mut self) -> Result<Token<'a>, RtfError> {
        let start = self.position;
        while self
            .bytes
            .get(self.position)
            .is_some_and(u8::is_ascii_alphabetic)
        {
            self.position += 1;
            enforce(
                "rtf_control_word_bytes",
                self.position - start,
                RtfLimits::MAX_CONTROL_WORD_BYTES,
            )?;
        }
        let name = std::str::from_utf8(&self.bytes[start..self.position]).map_err(|_| {
            RtfError::Malformed {
                reason: "a control word contains a non-ASCII byte",
            }
        })?;

        let negative = self.bytes.get(self.position) == Some(&b'-');
        if negative {
            self.position += 1;
        }
        let digits_start = self.position;
        while self
            .bytes
            .get(self.position)
            .is_some_and(u8::is_ascii_digit)
        {
            self.position += 1;
            enforce(
                "rtf_parameter_digits",
                self.position - digits_start,
                RtfLimits::MAX_PARAMETER_DIGITS,
            )?;
        }
        let parameter = if self.position > digits_start {
            let text =
                std::str::from_utf8(&self.bytes[digits_start..self.position]).map_err(|_| {
                    RtfError::Malformed {
                        reason: "a control-word parameter contains a non-ASCII byte",
                    }
                })?;
            let magnitude: i64 = text.parse().unwrap_or(i64::from(i32::MAX));
            let signed = if negative { -magnitude } else { magnitude };
            Some(signed.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
        } else if negative {
            None
        } else {
            None
        };

        if self.bytes.get(self.position) == Some(&b' ') {
            self.position += 1;
        }
        Ok(Token::ControlWord { name, parameter })
    }

    fn lex_hex_byte(&mut self) -> Result<Token<'a>, RtfError> {
        let high = self.hex_digit()?;
        let low = self.hex_digit()?;
        Ok(Token::HexByte((high << 4) | low))
    }

    fn hex_digit(&mut self) -> Result<u8, RtfError> {
        let byte = self
            .bytes
            .get(self.position)
            .copied()
            .ok_or(RtfError::Malformed {
                reason: "the stream ends inside a \\'hh escape",
            })?;
        let value = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            _ => {
                return Err(RtfError::Malformed {
                    reason: "a \\'hh escape is not followed by two hex digits",
                });
            }
        };
        self.position += 1;
        Ok(value)
    }
}

#[must_use]
pub fn is_rtf(bytes: &[u8]) -> bool {
    let mut rest = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let mut skipped = 0_usize;
    while let Some((first, tail)) = rest.split_first() {
        if !first.is_ascii_whitespace() || skipped >= 16 {
            break;
        }
        rest = tail;
        skipped += 1;
    }
    let Some(mut rest) = rest.strip_prefix(b"{") else {
        return false;
    };
    skipped = 0;
    while let Some((first, tail)) = rest.split_first() {
        if !first.is_ascii_whitespace() || skipped >= 16 {
            break;
        }
        rest = tail;
        skipped += 1;
    }
    rest.starts_with(b"\\rtf")
}
