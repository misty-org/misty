use super::{ in_window, BrowserPointerNavigation,
};
use tauri::LogicalPosition;

#[test]
fn a_pointer_in_a_page_is_reported_where_the_page_sits_in_its_window() {
    let pointer = BrowserPointerNavigation {
        x: 12.5,
        y: 4.0,
        inside: true,
    };
    assert_eq!(
        in_window(LogicalPosition::new(240.0, 48.0), &pointer),
        (252.5, 52.0)
    );
}
