use core::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FormulaError {
    UnexpectedChar(char),
    UnterminatedString,
    UnterminatedSheet,
    UnexpectedToken(String),
    TrailingInput,
    InvalidReference(String),
    TooDeep { limit: u32 },
    TooLarge { limit: usize },
}

impl FormulaError {
    pub fn code(&self) -> &'static str {
        "SHEETS-FML-0001"
    }
}

impl fmt::Display for FormulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] ", self.code())?;
        match self {
            FormulaError::UnexpectedChar(c) => write!(f, "unexpected character {c:?}"),
            FormulaError::UnterminatedString => write!(f, "unterminated string literal"),
            FormulaError::UnterminatedSheet => write!(f, "unterminated quoted sheet name"),
            FormulaError::UnexpectedToken(t) => write!(f, "unexpected token: {t}"),
            FormulaError::TrailingInput => write!(f, "trailing input after expression"),
            FormulaError::InvalidReference(r) => write!(f, "invalid reference: {r:?}"),
            FormulaError::TooDeep { limit } => {
                write!(f, "the expression nests deeper than {limit} levels")
            }
            FormulaError::TooLarge { limit } => {
                write!(f, "the array constant holds more than {limit} elements")
            }
        }
    }
}

impl std::error::Error for FormulaError {}
