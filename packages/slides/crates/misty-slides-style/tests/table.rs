//! Tier 1G resolution: which style a table takes, and the order part styles apply in
//! (`MS-OI29500` 2.1.1265). Grid positions only: nothing here measures.

use misty_slides_model::table::TablePartKind as K;

#[test]
fn the_part_order_is_the_one_mso_oi29500_lists() {
    let listed = [
        "wholeTbl", "band1H", "band2H", "band1V", "band2V", "lastCol", "firstCol", "lastRow",
        "seCell", "swCell", "firstRow", "neCell", "nwCell",
    ];
    let ours: Vec<&str> = K::ALL.iter().map(|k| k.as_xml()).collect();
    assert_eq!(ours, listed);
}
