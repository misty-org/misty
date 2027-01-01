// SPDX-License-Identifier: Apache-2.0

use std::sync::Once;

use resvg::tiny_skia::Pixmap;

static ENV: Once = Once::new();

fn env() {
    ENV.call_once(|| {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/notes/model/fixtures/fonts"
        );
        // SAFETY: every test calls this first and `Once` blocks the others until it returns, so
        // no other thread reads the environment concurrently.
        unsafe {
            std::env::set_var("MISTY_CANVAS_SYSTEM_FONTS", "0");
            std::env::set_var(
                "MISTY_CANVAS_FONT_DIRS",
                format!("/nonexistent/fonts:{dir}"),
            );
        }
    });
}

fn render(c: char) -> Pixmap {
    env();
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\" viewBox=\"0 0 64 64\" \
         font-family=\"Geist, ui-sans-serif, sans-serif\"><text x=\"8\" y=\"48\" font-size=\"40\" fill=\"#000\">{c}</text></svg>"
    );
    let png = misty_office::notes::model::board::to_png(&svg, 1.0).expect("png");
    Pixmap::decode_png(&png).expect("valid png")
}

fn ink(pm: &Pixmap) -> usize {
    pm.pixels().iter().filter(|p| p.red() < 128).count()
}

fn diff(a: &Pixmap, b: &Pixmap) -> usize {
    a.pixels()
        .iter()
        .zip(b.pixels())
        .filter(|(x, y)| x.red().abs_diff(y.red()) > 64)
        .count()
}

fn missing() -> Pixmap {
    render('\u{10FFFD}')
}

fn assert_drawn(c: char) {
    let (pm, tofu) = (render(c), missing());
    assert!(ink(&pm) > 40, "{c:?} drew nothing ({} dark px)", ink(&pm));
    assert!(
        diff(&pm, &tofu) > 40,
        "{c:?} renders as the missing-glyph box ({} px differ)",
        diff(&pm, &tofu)
    );
}

#[test]
fn check_mark_renders() {
    assert_drawn('✓');
    assert_drawn('✗');
}

#[test]
fn arrows_render() {
    assert_drawn('→');
    assert_drawn('⇒');
}

#[test]
fn dingbats_and_shapes_render() {
    for c in ['★', '☐', '☑', '⚠', '➜'] {
        assert_drawn(c);
    }
}

#[test]
fn cjk_renders_from_font_dirs() {
    assert_drawn('中');
    assert_drawn('文');
}
