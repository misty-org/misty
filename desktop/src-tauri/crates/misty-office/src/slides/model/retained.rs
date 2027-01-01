#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetainedKind {
    OleEmbedded,
    OleLinked,
    Control,
    Model3d,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedObject {
    pub kind: RetainedKind,
    pub spid: Option<String>,
    pub display_name: Option<String>,
    pub prog_id: Option<String>,
    pub show_as_icon: Option<bool>,
    pub img_w: Option<i64>,
    pub img_h: Option<i64>,
    pub rel_id: Option<String>,
    pub fallback_rel_id: Option<String>,
}

impl RetainedObject {
    pub fn new(kind: RetainedKind) -> Self {
        Self {
            kind,
            spid: None,
            display_name: None,
            prog_id: None,
            show_as_icon: None,
            img_w: None,
            img_h: None,
            rel_id: None,
            fallback_rel_id: None,
        }
    }
}
