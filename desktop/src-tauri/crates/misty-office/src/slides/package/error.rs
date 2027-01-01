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
    DuplicatePart { path: String },
    PartTooLarge { name: String, size: u64, limit: u64 },
    RewriteFailed,
    NotAPackage,
    PartNotFound { name: String },
    Cancelled { name: String },
}

impl PackageError {
    pub fn code(&self) -> &'static str {
        match self {
            PackageError::InputTooLarge { .. } => "SLIDES-PKG-0001",
            PackageError::TooManyEntries { .. } => "SLIDES-PKG-0002",
            PackageError::ExpansionTooLarge { .. }
            | PackageError::ExpansionRatioExceeded { .. } => "SLIDES-PKG-0003",
            PackageError::PathTooLong { .. } | PackageError::UnsafePath { .. } => "SLIDES-PKG-0004",
            PackageError::NotAPackage => "SLIDES-PKG-0005",
            PackageError::PartNotFound { .. } => "SLIDES-PKG-0006",
            PackageError::DuplicatePart { .. } => "SLIDES-PKG-0007",
            PackageError::RewriteFailed => "SLIDES-PKG-0008",
            PackageError::PartTooLarge { .. } => "SLIDES-PKG-0009",
            PackageError::Cancelled { .. } => "SLIDES-PKG-0010",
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
            PackageError::DuplicatePart { path } => write!(f, "duplicate part name: {path:?}"),
            PackageError::PartTooLarge { name, size, limit } => {
                write!(
                    f,
                    "part {name:?} declares {size} bytes, over the limit {limit}"
                )
            }
            PackageError::RewriteFailed => write!(f, "could not write the package"),
            PackageError::NotAPackage => write!(f, "not a valid ZIP/OPC package"),
            PackageError::PartNotFound { name } => write!(f, "part not found: {name:?}"),
            PackageError::Cancelled { name } => {
                write!(f, "reading part {name:?} stopped by the time budget")
            }
        }
    }
}

impl std::error::Error for PackageError {}
