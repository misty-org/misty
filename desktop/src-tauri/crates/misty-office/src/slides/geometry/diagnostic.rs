const MAX_KEPT: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Diagnostic {
    UnknownOperator,
    WrongOperandCount,
    UnknownGuide,
    TooLong,
    UnknownAdjust,
    TooManyAdjusts,
    PathWithoutMoveTo,
}

impl Diagnostic {
    pub fn code(self) -> &'static str {
        match self {
            Self::UnknownOperator => "SLIDES-GEF-0001",
            Self::WrongOperandCount => "SLIDES-GEF-0002",
            Self::UnknownGuide => "SLIDES-GEF-0003",
            Self::TooLong => "SLIDES-GEF-0004",
            Self::UnknownAdjust => "SLIDES-GEF-0005",
            Self::TooManyAdjusts => "SLIDES-GEF-0006",
            Self::PathWithoutMoveTo => "SLIDES-GEF-0007",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Diagnostics {
    kept: Vec<Diagnostic>,
    total: usize,
}

impl Diagnostics {
    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.total = self.total.saturating_add(1);
        if self.kept.len() < MAX_KEPT {
            self.kept.push(diagnostic);
        }
    }

    pub fn kept(&self) -> &[Diagnostic] {
        &self.kept
    }

    pub fn total(&self) -> usize {
        self.total
    }

    pub fn is_empty(&self) -> bool {
        self.total == 0
    }
}
