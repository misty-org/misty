#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackageLimits {
    pub max_input_bytes: u64,
    pub max_entries: usize,
    pub max_total_uncompressed: u64,
    pub max_expansion_ratio: u64,
    pub max_path_bytes: usize,
}

impl Default for PackageLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 1 << 30,
            max_entries: 50_000,
            max_total_uncompressed: 4u64 << 30,
            max_expansion_ratio: 1000,
            max_path_bytes: 4096,
        }
    }
}
