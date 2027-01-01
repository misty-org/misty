use misty_office::slides::import::slide::SlideLimits;
use misty_office::slides::ooxml::OoxmlLimits;

#[test]
fn the_default_part_bound_is_behind_the_package_entry_bound() {
    let entries = OoxmlLimits::default().package.max_entries;
    assert!(SlideLimits::default().max_parts > entries);
}
