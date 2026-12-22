//! Tier 1D import: slides, layouts, masters, notes, placeholders and shape trees.

use misty_slides_import::slide::SlideLimits;
use misty_slides_ooxml::OoxmlLimits;

// --- T1D-03 ---------------------------------------------------------------------------

/// The default cannot be crossed: a package with that many parts is refused on open. If
/// these two ever change places, `max_parts` needs a fixture of its own.
#[test]
fn the_default_part_bound_is_behind_the_package_entry_bound() {
    let entries = OoxmlLimits::default().package.max_entries;
    assert!(SlideLimits::default().max_parts > entries);
}
