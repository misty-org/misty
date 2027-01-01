use std::error::Error;
use std::fmt;
use std::str::FromStr;

const MAX_FORMAT_ID_BYTES: usize = 128;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct FormatId(String);

impl FormatId {
    pub fn new(value: impl Into<String>) -> Result<Self, FormatIdError> {
        let value = value.into();
        let valid = !value.is_empty()
            && value.len() <= MAX_FORMAT_ID_BYTES
            && value.bytes().all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'.' | b'-' | b'_')
            });
        if !valid {
            return Err(FormatIdError);
        }
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FormatId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for FormatId {
    type Err = FormatIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FormatIdError;

impl fmt::Display for FormatIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("format id is empty, over-limit, or contains unsupported characters")
    }
}

impl Error for FormatIdError {}

pub mod formats {
    pub const DOCX: &str = "org.openxmlformats.wordprocessingml.document";
    pub const ODT: &str = "org.oasis.opendocument.text";
    pub const NORMALIZED_JSON: &str = "org.misty.normalized-json";
    pub const RTF: &str = "application.rtf";
    pub const TEXT: &str = "text.plain";
    pub const PDF: &str = "application.pdf";
    pub const MARKDOWN: &str = "text.markdown";
    pub const HTML: &str = "text.html";
    pub const DOTX: &str = "org.openxmlformats.wordprocessingml.template";
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FormatDescriptor {
    pub id: FormatId,
    pub display_name: String,
    pub mime_types: Vec<String>,
    pub extensions: Vec<String>,
    pub can_import: bool,
    pub can_export: bool,
    pub exact_if_unchanged: bool,
    pub preserve_when_safe: bool,
}

impl FormatDescriptor {
    #[must_use]
    pub(crate) fn matches_hint(&self, file_name: Option<&str>, mime: Option<&str>) -> bool {
        let mime_match = mime.is_some_and(|hint| {
            self.mime_types
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(hint.trim()))
        });
        let extension_match = file_name
            .and_then(|name| name.rsplit_once('.').map(|(_, extension)| extension))
            .is_some_and(|hint| {
                self.extensions
                    .iter()
                    .any(|candidate| candidate.eq_ignore_ascii_case(hint))
            });
        mime_match || extension_match
    }
}

#[cfg(test)]
mod tests {
    use super::{FormatId, FormatIdError};

    #[test]
    fn format_ids_are_strict_and_stable() {
        let id = FormatId::new("vendor.example-format_1").unwrap();
        assert_eq!(id.as_str(), "vendor.example-format_1");
        assert_eq!(FormatId::new("Vendor.Format"), Err(FormatIdError));
        assert_eq!(FormatId::new(""), Err(FormatIdError));
        assert_eq!(FormatId::new("a/b"), Err(FormatIdError));
    }
}
