use crate::sheets::package::PackageLimits;

#[derive(Debug, Clone, Copy)]
pub struct OoxmlLimits {
    pub package: PackageLimits,
    pub max_xml_elements: usize,
    pub max_xml_depth: usize,
    pub spreadsheet: SpreadsheetLimits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpreadsheetLimits {
    pub max_populated_cells: usize,
    pub max_shared_strings: usize,
    pub max_defined_names: usize,
    pub max_merged_ranges: usize,
}

impl Default for SpreadsheetLimits {
    fn default() -> Self {
        Self {
            max_populated_cells: 8_000_000,
            max_shared_strings: 2_000_000,
            max_defined_names: 100_000,
            max_merged_ranges: 1_000_000,
        }
    }
}

impl Default for OoxmlLimits {
    fn default() -> Self {
        Self {
            package: PackageLimits::default(),
            max_xml_elements: 10_000_000,
            max_xml_depth: 256,
            spreadsheet: SpreadsheetLimits::default(),
        }
    }
}
