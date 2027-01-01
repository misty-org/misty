use core::fmt;

#[derive(Debug)]
#[non_exhaustive]
pub enum ExportError {
    Package(String),
}

impl ExportError {
    pub fn code(&self) -> &'static str {
        "SHEETS-EXP-0001"
    }
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExportError::Package(msg) => write!(f, "[{}] packaging failed: {msg}", self.code()),
        }
    }
}

impl std::error::Error for ExportError {}

impl From<zip::result::ZipError> for ExportError {
    fn from(err: zip::result::ZipError) -> Self {
        ExportError::Package(err.to_string())
    }
}

impl From<std::io::Error> for ExportError {
    fn from(err: std::io::Error) -> Self {
        ExportError::Package(err.to_string())
    }
}
