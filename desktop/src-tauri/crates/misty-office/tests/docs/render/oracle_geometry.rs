#[derive(Clone, Copy, Debug, PartialEq)]
struct PageGeom {
    size: [i32; 2],
    content_bbox: Option<[i32; 4]>,
    excluded_extent: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ContentGate {
    Live,
    StaleReference,
}

const TOLERANCE_TWIPS: i32 = 40;

const EDGES: [&str; 4] = ["x0", "y0", "x1", "y1"];

#[derive(Clone, Copy, Debug)]
struct Divergence {
    page: usize,
    edge: &'static str,
    delta: i32,
    row: &'static str,
}

fn geometry_diffs(
    ours: &[PageGeom],
    oracle: &[PageGeom],
    tolerance: i32,
    gate: ContentGate,
    divergences: &[Divergence],
) -> Vec<String> {
    let mut diffs = Vec::new();
    if ours.len() != oracle.len() {
        diffs.push(format!(
            "page count: ours={} oracle={}",
            ours.len(),
            oracle.len()
        ));
        return diffs;
    }
    for (index, (a, b)) in ours.iter().zip(oracle).enumerate() {
        for (axis, (av, bv)) in a.size.iter().zip(&b.size).enumerate() {
            if (av - bv).abs() > tolerance {
                let dim = if axis == 0 { "width" } else { "height" };
                diffs.push(format!("page {}: {dim} ours={av} oracle={bv}", index + 1));
            }
        }
        if gate == ContentGate::StaleReference {
            continue;
        }
        if (a.excluded_extent - b.excluded_extent).abs() > tolerance {
            diffs.push(format!(
                "page {}: font-parity excluded extent ours={} oracle={} \
                 (the two renderers disagree about which text the pinned faces cover)",
                index + 1,
                a.excluded_extent,
                b.excluded_extent
            ));
        }
        match (a.content_bbox, b.content_bbox) {
            (Some(a_box), Some(b_box)) => {
                for (edge, (av, bv)) in a_box.iter().zip(&b_box).enumerate() {
                    let registered = divergences
                        .iter()
                        .find(|d| d.page == index + 1 && d.edge == EDGES[edge]);
                    let expected = bv + registered.map_or(0, |d| d.delta);
                    if (av - expected).abs() > tolerance {
                        let known = registered.map_or(String::new(), |d| {
                            format!(
                                " (registered divergence {:+} from {}, expected {expected}; \
                                 see KNOWN_DIVERGENCES)",
                                d.delta, d.row
                            )
                        });
                        diffs.push(format!(
                            "page {}: content {} ours={av} oracle={bv}{known}",
                            index + 1,
                            EDGES[edge]
                        ));
                    }
                }
            }
            (a_box, b_box) if a_box != b_box => diffs.push(format!(
                "page {}: content presence ours={} oracle={}",
                index + 1,
                a_box.is_some(),
                b_box.is_some()
            )),
            _ => {}
        }
    }
    diffs
}

#[derive(Clone, Debug)]
struct OracleReference {
    schema: u64,
    fonts: Vec<String>,
    pages: Vec<PageGeom>,
}

const ORACLE_LIBREOFFICE_VERSION: &str = "26.2.4.2";

const ORACLE_NON_PARITY_FONTS: &[&str] = &["Symbol"];

fn embedded_fonts_are_pinned(fonts: &[String]) -> bool {
    const PINNED_PREFIXES: [&str; 5] = [
        "LiberationSans",
        "LiberationSerif",
        "LiberationMono",
        "Carlito",
        "Caladea",
    ];
    if fonts.is_empty() {
        return false;
    }
    let mut pinned_seen = false;
    for font in fonts {
        let base = font.split('-').next().unwrap_or(font);
        if PINNED_PREFIXES.contains(&base) {
            pinned_seen = true;
        } else if !ORACLE_NON_PARITY_FONTS.contains(&base) {
            return false;
        }
    }
    pinned_seen
}

fn toolchain_matches_the_pin(toolchain: &str) -> bool {
    toolchain.contains(ORACLE_LIBREOFFICE_VERSION)
}

fn parse_oracle_geometry(text: &str) -> OracleReference {
    let value: serde_json::Value =
        serde_json::from_str(text).expect("oracle geometry is valid JSON");
    let schema = value["schema"].as_u64().unwrap_or(1);
    let fonts = value["fonts"]
        .as_array()
        .map(|fonts| {
            fonts
                .iter()
                .map(|font| font.as_str().expect("font names are strings").to_owned())
                .collect()
        })
        .unwrap_or_default();
    let pages = value["pages"]
        .as_array()
        .expect("oracle geometry has a pages array")
        .iter()
        .map(|page| {
            let size = page["sizeTwips"].as_array().expect("page sizeTwips array");
            let content_bbox = page["contentBboxTwips"].as_array().map(|bbox| {
                [
                    bbox[0].as_i64().unwrap() as i32,
                    bbox[1].as_i64().unwrap() as i32,
                    bbox[2].as_i64().unwrap() as i32,
                    bbox[3].as_i64().unwrap() as i32,
                ]
            });
            PageGeom {
                size: [
                    size[0].as_i64().unwrap() as i32,
                    size[1].as_i64().unwrap() as i32,
                ],
                content_bbox,
                excluded_extent: page["excludedExtentTwips"].as_i64().unwrap_or(0) as i32,
            }
        })
        .collect();
    OracleReference {
        schema,
        fonts,
        pages,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: i32, h: i32, bbox: Option<[i32; 4]>) -> PageGeom {
        PageGeom {
            size: [w, h],
            content_bbox: bbox,
            excluded_extent: 0,
        }
    }

    const PLAIN: &[Divergence] = &[];

    #[test]
    fn identical_geometry_has_no_diffs() {
        let g = vec![page(12240, 15840, Some([1440, 1440, 10800, 14400]))];
        assert!(geometry_diffs(&g, &g, TOLERANCE_TWIPS, ContentGate::Live, PLAIN).is_empty());
    }

    #[test]
    fn within_tolerance_is_accepted_but_beyond_is_reported() {
        let ours = vec![page(12240, 15840, Some([1440, 1440, 10800, 14400]))];
        let close = vec![page(12240, 15840, Some([1470, 1410, 10770, 14430]))];
        assert!(
            geometry_diffs(&ours, &close, TOLERANCE_TWIPS, ContentGate::Live, PLAIN).is_empty()
        );
        let far = vec![page(12240, 15840, Some([1440, 1440, 11000, 14400]))];
        let diffs = geometry_diffs(&ours, &far, TOLERANCE_TWIPS, ContentGate::Live, PLAIN);
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].contains("content x1"), "got {diffs:?}");
    }

    #[test]
    fn page_count_and_size_mismatches_are_reported() {
        let one = vec![page(12240, 15840, None)];
        let two = vec![page(12240, 15840, None), page(12240, 15840, None)];
        assert_eq!(
            geometry_diffs(&one, &two, TOLERANCE_TWIPS, ContentGate::Live, PLAIN).len(),
            1
        );

        let wide = vec![page(15840, 15840, None)];
        let diffs = geometry_diffs(&one, &wide, TOLERANCE_TWIPS, ContentGate::Live, PLAIN);
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].contains("width"), "got {diffs:?}");
    }

    #[test]
    fn a_different_font_parity_excluded_extent_is_reported() {
        let ours = vec![page(12240, 15840, Some([1440, 1440, 10800, 14400]))];
        let mut oracle = ours.clone();
        oracle[0].excluded_extent = 14;
        assert!(
            geometry_diffs(&ours, &oracle, TOLERANCE_TWIPS, ContentGate::Live, PLAIN).is_empty()
        );
        oracle[0].excluded_extent = 276;
        let diffs = geometry_diffs(&ours, &oracle, TOLERANCE_TWIPS, ContentGate::Live, PLAIN);
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].contains("excluded extent"), "got {diffs:?}");
    }

    #[test]
    fn a_registered_divergence_recentres_one_edge_without_widening_the_band() {
        let registered: &[Divergence] = &[Divergence {
            page: 1,
            edge: "y1",
            delta: 263,
            row: "ROW-L-21",
        }];
        let oracle = vec![page(12240, 15840, Some([1440, 1440, 10800, 3501]))];
        let ours = vec![page(12240, 15840, Some([1440, 1440, 10800, 3764]))];
        assert!(
            geometry_diffs(
                &ours,
                &oracle,
                TOLERANCE_TWIPS,
                ContentGate::Live,
                registered
            )
            .is_empty()
        );
        assert_eq!(
            geometry_diffs(&ours, &oracle, TOLERANCE_TWIPS, ContentGate::Live, PLAIN).len(),
            1
        );
        let worse = vec![page(12240, 15840, Some([1440, 1440, 10800, 3900]))];
        assert_eq!(
            geometry_diffs(
                &worse,
                &oracle,
                TOLERANCE_TWIPS,
                ContentGate::Live,
                registered
            )
            .len(),
            1
        );
        let fixed = vec![page(12240, 15840, Some([1440, 1440, 10800, 3501]))];
        let diffs = geometry_diffs(
            &fixed,
            &oracle,
            TOLERANCE_TWIPS,
            ContentGate::Live,
            registered,
        );
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].contains("registered divergence"), "got {diffs:?}");
        let other_edge = vec![page(12240, 15840, Some([1440, 1703, 10800, 3764]))];
        assert_eq!(
            geometry_diffs(
                &other_edge,
                &oracle,
                TOLERANCE_TWIPS,
                ContentGate::Live,
                registered
            )
            .len(),
            1
        );
    }

    #[test]
    fn a_stale_reference_gates_only_page_size_and_count() {
        let ours = vec![page(12240, 15840, Some([1440, 1440, 10800, 14400]))];
        let mut stale = vec![page(12240, 15840, Some([0, 0, 12240, 15840]))];
        stale[0].excluded_extent = 7000;
        assert!(
            geometry_diffs(
                &ours,
                &stale,
                TOLERANCE_TWIPS,
                ContentGate::StaleReference,
                PLAIN
            )
            .is_empty()
        );
        stale[0].size = [15840, 15840];
        let diffs = geometry_diffs(
            &ours,
            &stale,
            TOLERANCE_TWIPS,
            ContentGate::StaleReference,
            PLAIN,
        );
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].contains("width"), "got {diffs:?}");
    }

    #[test]
    fn a_schema_stamp_is_read_and_defaults_to_the_first_schema() {
        let v3 = parse_oracle_geometry(
            r#"{"schema":3,"fonts":["LiberationSerif"],"pages":[{"sizeTwips":[1,2],
               "contentBboxTwips":null,"excludedLines":2,"excludedExtentTwips":571}]}"#,
        );
        assert_eq!(v3.schema, 3);
        assert_eq!(v3.fonts, ["LiberationSerif"]);
        assert_eq!(v3.pages[0].excluded_extent, 571);
        let v1 =
            parse_oracle_geometry(r#"{"pages":[{"sizeTwips":[1,2],"contentBboxTwips":null}]}"#);
        assert_eq!(v1.schema, 1);
        assert!(v1.fonts.is_empty());
        assert_eq!(v1.pages[0].excluded_extent, 0);
    }
}

#[cfg(test)]
mod provenance_tests {
    use super::{ORACLE_LIBREOFFICE_VERSION, embedded_fonts_are_pinned, toolchain_matches_the_pin};

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_reference_shaped_only_with_pinned_faces_is_trusted() {
        assert!(embedded_fonts_are_pinned(&names(&[
            "LiberationSans-Bold",
            "LiberationSerif",
        ])));
        assert!(embedded_fonts_are_pinned(&names(&[
            "Caladea-BoldItalic",
            "Carlito",
            "LiberationMono",
        ])));
    }

    #[test]
    fn the_list_bullet_face_is_allowed_because_both_sides_exclude_its_lines() {
        assert!(embedded_fonts_are_pinned(&names(&[
            "LiberationSerif",
            "Symbol"
        ])));
    }

    #[test]
    fn a_single_substituted_face_voids_the_whole_reference() {
        assert!(!embedded_fonts_are_pinned(&names(&[
            "DejaVuSans",
            "LiberationSerif",
        ])));
        assert!(!embedded_fonts_are_pinned(&names(&["TimesNewRomanPSMT"])));
        assert!(!embedded_fonts_are_pinned(&names(&[
            "LiberationSansNarrow-Bold"
        ])));
    }

    #[test]
    fn missing_font_provenance_is_not_trust() {
        assert!(!embedded_fonts_are_pinned(&[]));
        assert!(!embedded_fonts_are_pinned(&names(&["Symbol"])));
    }

    #[test]
    fn the_pinned_libreoffice_build_is_accepted() {
        let recorded = format!("LibreOffice {ORACLE_LIBREOFFICE_VERSION} 0229ac93fcf0d7cbc63\n");
        assert!(toolchain_matches_the_pin(&recorded));
    }

    #[test]
    fn a_different_libreoffice_build_voids_the_reference() {
        assert!(!toolchain_matches_the_pin(
            "LibreOffice 24.2.7.2 420(Build:2)\n"
        ));
        assert!(!toolchain_matches_the_pin(""));
    }
}
