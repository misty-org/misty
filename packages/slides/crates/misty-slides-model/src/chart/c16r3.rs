// Generated once from ms-odrawxml-31.xsd by a tool that is not in this repository. Edit by hand, with care.
//! Plain typed values for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use super::{AxisId, ExtItem, Open, OpenList, Retained};
#[allow(unused_imports)]
use crate::color::Color;
#[allow(unused_imports)]
use crate::drawing::ShapeProperties;
#[allow(unused_imports)]
use crate::properties::{Float64, token_enum};
#[allow(unused_imports)]
use crate::text::TextBody;

/// `c16r3:CT_BooleanFalse`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BooleanFalse {
    /// `val`.
    pub val: Option<bool>,
}

/// `c16r3:CT_DataDisplayOptions16`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataDisplayOptions16 {
    /// `dispNaAsBlank`.
    pub disp_na_as_blank: Option<Box<BooleanFalse>>,
}

