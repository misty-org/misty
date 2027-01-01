#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SvgBlip {
    pub embed: Option<String>,
    pub link: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OEmbed {
    pub o_embed_url: Option<String>,
    pub media_type: Option<String>,
    pub pic_locks_auto_for_o_embed: Option<bool>,
    pub ext_uri: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageFormula {
    pub formula: Option<String>,
    pub ext_uri: Option<String>,
}
