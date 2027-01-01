// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn initials_come_from_the_first_two_words() {
    assert_eq!(derive_initials("Ada Lovelace"), "AL");
    assert_eq!(derive_initials("  ada   byron lovelace "), "AB");
    assert_eq!(derive_initials("Ada"), "A");
    assert_eq!(derive_initials(""), "");
}
