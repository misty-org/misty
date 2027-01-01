use crate::docs::rtf::RtfError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RtfLimits {
    pub max_input_bytes: usize,
    pub max_group_depth: usize,
    pub max_paragraphs: usize,
    pub max_inline_nodes: usize,
    pub max_text_scalar_values: usize,
    pub max_table_rows: usize,
    pub max_table_cells: usize,
    pub max_fonts: usize,
    pub max_colors: usize,
    pub max_list_definitions: usize,
    pub max_pictures: usize,
    pub max_picture_bytes: usize,
    pub max_total_picture_bytes: usize,
    pub max_findings: usize,
}

impl RtfLimits {
    pub const HARD_MAX_INPUT_BYTES: usize = 256 * 1024 * 1024;
    pub const HARD_MAX_GROUP_DEPTH: usize = 1024;
    pub const HARD_MAX_PARAGRAPHS: usize = 4_000_000;
    pub const HARD_MAX_INLINE_NODES: usize = 32_000_000;
    pub const HARD_MAX_TEXT_SCALAR_VALUES: usize = 200_000_000;
    pub const HARD_MAX_TABLE_ROWS: usize = 1_000_000;
    pub const HARD_MAX_TABLE_CELLS: usize = 4_000_000;
    pub const HARD_MAX_FONTS: usize = 65_536;
    pub const HARD_MAX_COLORS: usize = 65_536;
    pub const HARD_MAX_LIST_DEFINITIONS: usize = 65_536;
    pub const HARD_MAX_PICTURES: usize = 65_536;
    pub const HARD_MAX_PICTURE_BYTES: usize = 128 * 1024 * 1024;
    pub const HARD_MAX_TOTAL_PICTURE_BYTES: usize = 256 * 1024 * 1024;
    pub const HARD_MAX_FINDINGS: usize = 65_536;

    pub const MAX_CONTROL_WORD_BYTES: usize = 32;
    pub const MAX_PARAMETER_DIGITS: usize = 10;

    pub fn validate(self) -> Result<(), RtfError> {
        for (limit, configured, ceiling) in [
            (
                "rtf_input_bytes",
                self.max_input_bytes,
                Self::HARD_MAX_INPUT_BYTES,
            ),
            (
                "rtf_group_depth",
                self.max_group_depth,
                Self::HARD_MAX_GROUP_DEPTH,
            ),
            (
                "rtf_paragraphs",
                self.max_paragraphs,
                Self::HARD_MAX_PARAGRAPHS,
            ),
            (
                "rtf_inline_nodes",
                self.max_inline_nodes,
                Self::HARD_MAX_INLINE_NODES,
            ),
            (
                "rtf_text_scalar_values",
                self.max_text_scalar_values,
                Self::HARD_MAX_TEXT_SCALAR_VALUES,
            ),
            (
                "rtf_table_rows",
                self.max_table_rows,
                Self::HARD_MAX_TABLE_ROWS,
            ),
            (
                "rtf_table_cells",
                self.max_table_cells,
                Self::HARD_MAX_TABLE_CELLS,
            ),
            ("rtf_fonts", self.max_fonts, Self::HARD_MAX_FONTS),
            ("rtf_colors", self.max_colors, Self::HARD_MAX_COLORS),
            (
                "rtf_list_definitions",
                self.max_list_definitions,
                Self::HARD_MAX_LIST_DEFINITIONS,
            ),
            ("rtf_pictures", self.max_pictures, Self::HARD_MAX_PICTURES),
            (
                "rtf_picture_bytes",
                self.max_picture_bytes,
                Self::HARD_MAX_PICTURE_BYTES,
            ),
            (
                "rtf_total_picture_bytes",
                self.max_total_picture_bytes,
                Self::HARD_MAX_TOTAL_PICTURE_BYTES,
            ),
            ("rtf_findings", self.max_findings, Self::HARD_MAX_FINDINGS),
        ] {
            if configured > ceiling {
                return Err(RtfError::LimitAboveCeiling {
                    limit,
                    configured: configured as u64,
                    ceiling: ceiling as u64,
                });
            }
        }
        Ok(())
    }
}

impl Default for RtfLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 64 * 1024 * 1024,
            max_group_depth: 128,
            max_paragraphs: 262_144,
            max_inline_nodes: 2_000_000,
            max_text_scalar_values: 20_000_000,
            max_table_rows: 100_000,
            max_table_cells: 500_000,
            max_fonts: 4_096,
            max_colors: 4_096,
            max_list_definitions: 4_096,
            max_pictures: 4_096,
            max_picture_bytes: 32 * 1024 * 1024,
            max_total_picture_bytes: 64 * 1024 * 1024,
            max_findings: 4_096,
        }
    }
}

pub(crate) fn enforce(
    limit: &'static str,
    observed: usize,
    allowed: usize,
) -> Result<(), RtfError> {
    if observed > allowed {
        return Err(RtfError::LimitExceeded {
            limit,
            observed: observed as u64,
            allowed: allowed as u64,
        });
    }
    Ok(())
}
