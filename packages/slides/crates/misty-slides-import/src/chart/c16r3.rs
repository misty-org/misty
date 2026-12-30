// Generated once from ms-odrawxml-31.xsd by a tool that is not in this repository. Edit by hand, with care.
//! The reader for this namespace's types.

#[allow(unused_imports)] // Each namespace uses its own few of these.
use misty_slides_model::chart::{c16r3::*, OpenList, Open};
#[allow(unused_imports)]
use misty_slides_model::chart::{c, c14, c15, c16, c16r3, cdr, cdr14, cs, cx};
#[allow(unused_imports)]
use misty_slides_model::properties::Float64;

#[allow(unused_imports)]
use super::{ChartBound, ChartReader, K, Res, percent_or_number, NS_C, NS_C14, NS_C15, NS_C16, NS_C16AC, NS_C16R2, NS_C16R3, NS_CDR, NS_CDR14, NS_CS, NS_CX, NS_MC};
#[allow(unused_imports)]
use crate::properties::Elem;
#[allow(unused_imports)]
use crate::properties::ns;

impl ChartReader<'_, '_> {
    pub(crate) fn c16r3_boolean_false(&mut self, el: &Elem) -> Res<BooleanFalse> {
        let mut e = el.clone();
        let mut out = BooleanFalse::default();
        out.val = self.qualified_attr::<bool>(&mut e, NS_C16R3, "val", false)?;
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

    pub(crate) fn c16r3_data_display_options16(&mut self, el: &Elem) -> Res<DataDisplayOptions16> {
        let e = el.clone();
        let mut out = DataDisplayOptions16::default();
        self.r.finish(&e);
        for child in self.r.children(el)? {
            match child.local.as_str() {
                "dispNaAsBlank" if child.in_namespace(NS_C16R3) => {
                    if out.disp_na_as_blank.is_some() {
                        self.dup(&child);
                    } else {
                        out.disp_na_as_blank = Some(Box::new(self.c16r3_boolean_false(&child)?));
                    }
                }
                _ => self.other(&child),
            }
        }
        Ok(out)
    }

}
