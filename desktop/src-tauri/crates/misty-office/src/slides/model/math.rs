pub mod schema;

use crate::slides::model::text::TextItem;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextMath {
    pub items: Vec<MathItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MathItem {
    OMath(Box<schema::OMath>),
    OMathPara(Box<schema::OMathPara>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InlineMath {
    pub math: Option<TextMath>,
    pub alternate: Option<MathAlternate>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MathAlternate {
    pub requires: Option<String>,
    pub fallback: Option<Vec<TextItem>>,
}
