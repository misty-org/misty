use serde::{Deserialize, Serialize};

use crate::sheets::model::ids::{FormulaHandle, StyleId};
use crate::sheets::model::value::CellValue;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CellFlags(u8);

impl CellFlags {
    pub const SPILL_ANCHOR: u8 = 1 << 1;
    pub const SPILL_CHILD: u8 = 1 << 2;
    pub const FILE_CACHED: u8 = 1 << 3;

    pub fn new() -> Self {
        Self(0)
    }

    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }

    pub fn contains(&self, flag: u8) -> bool {
        self.0 & flag == flag
    }

    pub fn insert(&mut self, flag: u8) {
        self.0 |= flag;
    }

    pub fn remove(&mut self, flag: u8) {
        self.0 &= !flag;
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cell {
    pub value: CellValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<StyleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<FormulaHandle>,
    #[serde(default, skip_serializing_if = "CellFlags::is_empty")]
    pub flags: CellFlags,
}

impl Cell {
    pub fn value(value: CellValue) -> Self {
        Self {
            value,
            ..Self::default()
        }
    }

    pub fn is_blank(&self) -> bool {
        self.value.is_empty()
            && self.style.is_none()
            && self.formula.is_none()
            && self.flags.is_empty()
    }
}
