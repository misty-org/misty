// SPDX-License-Identifier: Apache-2.0

//! Guards for [`conform`]: who the order says wrote a comment or a tracked change.
//!
//! Every guard creates its condition: a document whose comment and suggestion belong to "Ada
//! Lovelace", minted in the document's space (namespace 7), and a sender "Bob Stone" minting in
//! namespace 9. The mutations that drove each guard red are recorded in the commit message.

use super::*;

#[test]
fn initials_come_from_the_first_two_words() {
    assert_eq!(derive_initials("Ada Lovelace"), "AL");
    assert_eq!(derive_initials("  ada   byron lovelace "), "AB");
    assert_eq!(derive_initials("Ada"), "A");
    assert_eq!(derive_initials(""), "");
}
