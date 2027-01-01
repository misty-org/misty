use core::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PackageError {
    InputTooLarge { size: u64, limit: u64 },
    TooManyEntries { count: usize, limit: usize },
    ExpansionTooLarge { total: u64, limit: u64 },
    ExpansionRatioExceeded { ratio: u64, limit: u64 },
    PathTooLong { len: usize, limit: usize },
    UnsafePath { path: String },
    NotAPackage,
    PartNotFound { name: String },
}

impl PackageError {
    pub fn code(&self) -> &'static str {
        match self {
            PackageError::InputTooLarge { .. } => "SHEETS-PKG-0001",
            PackageError::TooManyEntries { .. } => "SHEETS-PKG-0002",
            PackageError::ExpansionTooLarge { .. }
            | PackageError::ExpansionRatioExceeded { .. } => "SHEETS-PKG-0003",
            PackageError::PathTooLong { .. } | PackageError::UnsafePath { .. } => "SHEETS-PKG-0004",
            PackageError::NotAPackage => "SHEETS-PKG-0005",
            PackageError::PartNotFound { .. } => "SHEETS-PKG-0006",
        }
    }
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] ", self.code())?;
        match self {
            PackageError::InputTooLarge { size, limit } => {
                write!(f, "input too large: {size} bytes exceeds limit {limit}")
            }
            PackageError::TooManyEntries { count, limit } => {
                write!(f, "too many entries: {count} exceeds limit {limit}")
            }
            PackageError::ExpansionTooLarge { total, limit } => {
                write!(
                    f,
                    "expanded size too large: {total} bytes exceeds limit {limit}"
                )
            }
            PackageError::ExpansionRatioExceeded { ratio, limit } => {
                write!(
                    f,
                    "expansion ratio too high: {ratio}:1 exceeds limit {limit}:1"
                )
            }
            PackageError::PathTooLong { len, limit } => {
                write!(f, "entry path too long: {len} bytes exceeds limit {limit}")
            }
            PackageError::UnsafePath { path } => write!(f, "unsafe entry path: {path:?}"),
            PackageError::NotAPackage => write!(f, "not a valid ZIP/OPC package"),
            PackageError::PartNotFound { name } => write!(f, "part not found: {name:?}"),
        }
    }
}

impl std::error::Error for PackageError {}
