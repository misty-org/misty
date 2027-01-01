use crate::slides::model::retained::RetainedObject;

pub(crate) fn controls_unchanged(before: &[RetainedObject], after: &[RetainedObject]) -> bool {
    before == after
}

pub(crate) fn object_unchanged(
    before: Option<&RetainedObject>,
    after: Option<&RetainedObject>,
) -> bool {
    before == after
}
