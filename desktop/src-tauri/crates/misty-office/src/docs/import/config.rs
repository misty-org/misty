use crate::docs::import::error::ImportError;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImportMode {
    #[default]
    Semantic,
    Retention,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ImportConfig {
    pub id_namespace: u64,
    pub mode: ImportMode,
    pub max_elements: u64,
    pub max_depth: u64,
    pub max_text_bytes: usize,
    pub recover: bool,
}

impl ImportConfig {
    const HARD_MAX_ELEMENTS: u64 = 50_000_000;
    const HARD_MAX_DEPTH: u64 = 4_096;
    const HARD_MAX_TEXT_BYTES: usize = 256 * 1024 * 1024;

    pub(crate) fn validate(self) -> Result<(), ImportError> {
        if self.id_namespace == 0
            || self.max_elements > Self::HARD_MAX_ELEMENTS
            || self.max_depth > Self::HARD_MAX_DEPTH
            || self.max_text_bytes > Self::HARD_MAX_TEXT_BYTES
        {
            return Err(ImportError::InvalidConfig);
        }
        Ok(())
    }
}

impl Default for ImportConfig {
    fn default() -> Self {
        Self {
            id_namespace: 1,
            mode: ImportMode::Semantic,
            max_elements: 5_000_000,
            max_depth: 512,
            max_text_bytes: 64 * 1024 * 1024,
            recover: false,
        }
    }
}
