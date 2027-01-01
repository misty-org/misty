// SPDX-License-Identifier: Apache-2.0

use crate::docs::model::v1::{Document, Person};

#[must_use]
pub(crate) fn with_person(document: &Document, person: Person) -> Document {
    let mut copy = document.clone();
    copy.definitions_mut().people.push(person);
    copy
}
