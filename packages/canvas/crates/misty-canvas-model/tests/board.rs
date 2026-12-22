// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

//! Board rendering: parity with the web `exportBoardSvg` and headless PNG output.

use serde_json::{Value, json};

/// SVG of a board with these shapes, in this order (ids `s0`, `s1`, …).
fn svg_of(shapes: &[Value]) -> String {
    let mut map = serde_json::Map::new();
    let mut order = vec![];
    for (i, s) in shapes.iter().enumerate() {
        map.insert(format!("s{i}"), s.clone());
        order.push(json!(format!("s{i}")));
    }
    let doc = json!({"boards": {"b": {"shapes": map, "order": order}}});
    misty_canvas_model::board::to_svg(&doc, "b")
}

#[test]
fn tone_fills_on_rect_ellipse_diamond() {
    let svg = svg_of(&[
        json!({"type": "rect", "x": 0, "y": 0, "w": 100, "h": 50, "fill": "blue"}),
        json!({"type": "ellipse", "x": 0, "y": 60, "w": 100, "h": 50, "fill": "green"}),
        json!({"type": "diamond", "x": 0, "y": 120, "w": 100, "h": 50, "fill": "amber"}),
    ]);
    assert!(
        svg.contains(r##"fill="#e6eefd" stroke="#2350c8""##),
        "{svg}"
    );
    assert!(
        svg.contains(r##"fill="#e2f3e8" stroke="#17703f""##),
        "{svg}"
    );
    assert!(
        svg.contains(r##"fill="#fcf0d9" stroke="#8f5300""##),
        "{svg}"
    );
}

#[test]
fn every_tone_maps_and_unknown_tones_fall_back() {
    for (t, bg, fg) in [
        ("gray", "#efefed", "#55555c"),
        ("blue", "#e6eefd", "#2350c8"),
        ("green", "#e2f3e8", "#17703f"),
        ("amber", "#fcf0d9", "#8f5300"),
        ("red", "#fde6e6", "#b12424"),
        ("purple", "#efe8fd", "#6538c4"),
        ("pink", "#fce6f0", "#ad2c66"),
    ] {
        let svg = svg_of(&[json!({"type": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "fill": t})]);
        assert!(
            svg.contains(&format!(r#"fill="{bg}" stroke="{fg}""#)),
            "{t}: {svg}"
        );
    }
    let svg = svg_of(&[
        json!({"type": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "fill": "zz", "stroke": "accent"}),
    ]);
    assert!(
        svg.contains(r##"fill="#ffffff" stroke="#2a5ad7""##),
        "{svg}"
    );
    let svg = svg_of(&[
        json!({"type": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "fill": "blue", "dashed": true}),
    ]);
    assert!(svg.contains(r##"fill="none" stroke="#8b8b95""##), "{svg}");
}

#[test]
fn shape_text_size_and_line_height() {
    let svg = svg_of(&[
        json!({"type": "rect", "x": 0, "y": 0, "w": 300, "h": 100, "size": 20, "text": "a\nb"}),
        json!({"type": "ellipse", "x": 0, "y": 200, "w": 300, "h": 100, "text": "c"}),
    ]);
    assert!(
        svg.contains(r##"<text x="150" y="44.2" font-size="20" text-anchor="middle" fill="#18181b">a</text><text x="150" y="70.2""##),
        "{svg}"
    );
    assert!(svg.contains(r#"font-size="15" font-weight="600""#), "{svg}");
}

#[test]
fn sticky_grows_to_fit_its_text() {
    let svg = svg_of(&[
        json!({"type": "sticky", "x": 0, "y": 0, "w": 150, "h": 60, "text": "a\nb\nc\nd"}),
    ]);
    assert!(
        svg.contains(r##"<rect x="0" y="0" width="150" height="112" rx="6" fill="#fdeaa0"/>"##),
        "{svg}"
    );
    assert!(svg.contains(r#"height="176""#), "{svg}");
}

#[test]
fn connector_label_sits_in_a_pill_at_the_midpoint() {
    let svg = svg_of(&[
        json!({"type": "arrow", "pts": [[0, 0], [100, 0], [100, 100]], "text": " yes <ok> "}),
    ]);
    assert!(
        svg.contains(r##"<rect x="65" y="-11" width="70" height="22" rx="6" fill="#fbfbfa" stroke="#181820" stroke-opacity="0.15"/><text x="100" y="4" font-size="12.5" font-weight="500" text-anchor="middle" fill="#55555e">yes &lt;ok&gt;</text>"##),
        "{svg}"
    );
    let svg = svg_of(&[json!({"type": "arrow", "pts": [[0, 0], [10, 0]], "text": "  "})]);
    assert!(!svg.contains("#fbfbfa"), "{svg}");
}

#[test]
fn elbow_connectors_route_orthogonally() {
    let svg = svg_of(&[
        json!({"type": "rect", "x": 0, "y": 0, "w": 100, "h": 50}),
        json!({"type": "rect", "x": 300, "y": 200, "w": 100, "h": 50}),
        json!({"type": "arrow", "pts": [[0, 0], [1, 1]], "route": "elbow",
               "start": {"shapeId": "s0", "anchor": "right"}, "end": {"shapeId": "s1", "anchor": "left"}}),
    ]);
    assert!(
        svg.contains(r#"d="M100 25 L200 25 L200 225 L300 225""#),
        "{svg}"
    );
}

#[test]
fn label_text_is_escaped() {
    let svg = svg_of(&[
        json!({"type": "arrow", "pts": [[0, 0], [100, 0]], "text": "a&\"\u{7}"}),
        json!({"type": "rect", "x": 0, "y": 0, "w": 300, "h": 40, "text": "<b>"}),
    ]);
    assert!(svg.contains(">a&amp;&quot;</text>"), "{svg}");
    assert!(svg.contains(">&lt;b&gt;</text>"), "{svg}");
}

#[test]
fn empty_and_missing_boards_are_blank_pages() {
    let doc = json!({"boards": {"e": {"shapes": {}, "order": []}}});
    for id in ["e", "nope"] {
        let svg = misty_canvas_model::board::to_svg(&doc, id);
        assert!(svg.contains(r#"viewBox="0 0 320 200""#), "{svg}");
        assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
    }
}

#[test]
fn unsafe_image_hrefs_are_dropped() {
    let doc = json!({"boards": {"b": {"order": ["i"], "shapes": {
        "i": {"type": "image", "x": 0, "y": 0, "w": 10, "h": 10, "src": "javascript:alert(1)"}}}}});
    let svg = misty_canvas_model::board::to_svg(&doc, "b");
    assert!(!svg.contains("javascript:"));
}

fn decode(png: &[u8]) -> resvg::tiny_skia::Pixmap {
    resvg::tiny_skia::Pixmap::decode_png(png).expect("valid png")
}

#[test]
fn png_ignores_remote_and_file_hrefs() {
    // Only data: URLs are decoded; a remote URL or a local path must never be read.
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20"><rect width="20" height="20" fill="white"/><image href="/etc/hosts" width="20" height="20"/><image href="Cargo.toml" width="20" height="20"/></svg>"#;
    let pm = decode(&misty_canvas_model::board::to_png(svg, 1.0).unwrap());
    let p = pm.pixel(10, 10).unwrap();
    assert_eq!((p.red(), p.green(), p.blue()), (255, 255, 255));
}

#[test]
fn png_scale_is_capped() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="5000" height="100" viewBox="0 0 5000 100"/>"#;
    let pm = decode(&misty_canvas_model::board::to_png(svg, 16.0).unwrap());
    assert!(pm.width() <= 16384, "{}", pm.width());
}
