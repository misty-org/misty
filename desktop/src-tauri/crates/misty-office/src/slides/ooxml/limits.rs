use crate::slides::package::PackageLimits;

#[derive(Debug, Clone, Copy)]
pub struct OoxmlLimits {
    pub package: PackageLimits,
    pub max_xml_part_bytes: usize,
    pub max_xml_elements: usize,
    pub max_xml_depth: usize,
    pub max_xml_attributes: usize,
    pub max_part_relationships: usize,
    pub max_total_relationships: usize,
    pub max_content_types: usize,
    pub max_color_transforms: usize,
    pub max_theme_list_entries: usize,
    pub max_color_findings: usize,
}

impl Default for OoxmlLimits {
    fn default() -> Self {
        Self {
            package: PackageLimits::default(),
            max_xml_part_bytes: 256 << 20,
            max_xml_elements: 20_000_000,
            max_xml_depth: 256,
            max_xml_attributes: 1024,
            max_part_relationships: 200_000,
            max_total_relationships: 2_000_000,
            max_content_types: 200_000,
            max_color_transforms: 64,
            max_theme_list_entries: 4096,
            max_color_findings: 1024,
        }
    }
}
