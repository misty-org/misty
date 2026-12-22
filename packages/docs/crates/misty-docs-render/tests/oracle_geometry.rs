//! Phase H2 of the oracle visual-fidelity harness (docs/94): diff our page
//! geometry against a pinned **LibreOffice** reference.
//!
//! Unlike the self-referential H1 snapshot (which locks *our own* geometry), H2
//! compares against an independent oracle: LibreOffice renders each corpus
//! fixture to PDF, and `scripts/oracle/extract-geometry.sh` reduces the PDF word
//! boxes to a per-page reference committed under `fixtures/oracle/<id>.geom.json`.
//! This test imports the same fixture, paginates it, reduces our composed text to
//! the *same quantity*, and asserts the two agree within a tolerance band.
//!
//! # The compared quantity: the text region, not the block boxes
//!
//! Both sides reduce a page to the union, over every painted piece of text, of
//!
//! ```text
//! x: [pen start of the first non-space glyph, pen end of the last non-space glyph]
//! y: [baseline − face ascent,                 baseline + face descent]
//! ```
//!
//! That is exactly what `pdftotext -bbox` reports per *word*. Despite the
//! extraction script once calling it "the inked text region", poppler's word box
//! is **not** ink: `yMin`/`yMax` come from the PDF font descriptor's
//! ascent/descent scaled to the run's size, and `xMin`/`xMax` are pen positions,
//! not outline extents. Measured on the corpus fixture, LibreOffice's
//! `The quick brown fox …` word boxes are 13.284pt tall, and Liberation Serif's
//! ascent+descent at 12pt is (1824+443)/2048 × 12pt = 13.284pt — lowercase ink is
//! nowhere near that tall. Our shaped runs carry the same two numbers
//! (`GlyphRun::ascent`/`descent`, per run, from the same faces), so the oracle's
//! quantity is reproducible **exactly**; there is no ink-vs-layout fudge factor
//! and none is applied.
//!
//! This is the bug the gate first caught. Our side used to union
//! `page.placed[].rect` — paragraph **box** rects, a different quantity that
//! includes `w:spacing` before/after and spans the whole flowed column width. On
//! the corpus fixture that alone mis-measured `y0` by −241 twips (the heading's
//! `w:spacing@before="240"`), `y1` by +284 (the last paragraph's `after="283"`),
//! and `x1` by +4420 (the column width instead of the longest line).
//!
//! # Font-parity scoping: lines the pinned faces cannot shape are excluded
//!
//! docs/94's font-parity argument — both renderers shape with the bundled
//! metric-compatible faces (Liberation/Carlito/Caladea), so advances match — holds
//! only for the code points those faces **cover**. The corpus fixture also
//! contains CJK (`日本語`) and Arabic (`العربية`) runs, which none of them covers:
//! the oracle container substitutes whatever its base image happens to provide and
//! we intern a dynamic fallback face, so those runs' advances are unpinnable — and,
//! because a wider substitute shifts everything after it on the same line, so are
//! the positions of the Latin words that follow. That, and not a layout error, is
//! the whole of the remaining 1014-twip `x1` gap: our Latin geometry matches
//! LibreOffice's to the twip (the 24pt heading ends at 6919 in both).
//!
//! So both sides group their text boxes into lines (by vertical overlap) and drop
//! any line that contains text the pinned faces cannot shape — the oracle by code
//! point, we by resolved face. The **vertical extent** the dropped lines occupy is
//! itself compared, within the same tolerance as every edge, so the filter cannot
//! silently swallow a line the oracle still measured.
//!
//! The extent rather than the line *count* is gated, and that is a measured
//! decision. Line grouping is per-renderer: on `real-producer-table-list`
//! LibreOffice's two bullet lines sit 0.8pt apart and group as two, while our list
//! marker's box is tall enough to overlap the following line, so the same two lines
//! group as one. The counts then read 1 vs 2 with no fidelity difference behind
//! them, whereas the extents are 557 and 571 twips — a 14-twip agreement. The
//! extent still moves by a whole line height (≈276 twips at body size) the moment
//! an exclusion eats content the other side measured, which is the property the
//! filter needs. `excludedLines` stays in the reference as review context and is
//! not compared.
//!
//! # Residual and tolerance
//!
//! With both sides measuring the text region over the pinned-parity lines, the
//! corpus fixture's residual is:
//!
//! | edge | ours | oracle | Δ | cause |
//! |------|------|--------|---|-------|
//! | `x0` | 1134 | 1136 | 2 | LibreOffice rounds the PDF text origin to 0.1pt |
//! | `y0` | 814 | 808 | 6 | half-leading (below) |
//! | `x1` | 6919 | 6919 | 0 | — |
//! | `y1` | 2472 | 2467 | 5 | half-leading (below) |
//!
//! The vertical residual is **not** an ink inset; it is leading distribution.
//! `parley` centers a face's line gap around the text box (half above the ascent),
//! LibreOffice puts all of it below the descent, so every baseline of ours sits
//! `lineGap / 2` lower. For the bundled faces `lineGap ≈ 0.0327 em`, i.e. ≈0.016 em
//! of offset: 4 twips at 12pt, 8 at 24pt, and it grows linearly with the largest
//! font on the page.
//!
//! [`TOLERANCE_TWIPS`] is therefore sized to bound that term over a realistic font
//! range rather than to clear today's numbers — see its comment.
//!
//! # Known divergences are registered, not absorbed
//!
//! Some edges are genuinely out of tolerance against LibreOffice, and the answer
//! is neither to raise [`TOLERANCE_TWIPS`] nor to edit the reference: each is
//! listed in [`KNOWN_DIVERGENCES`] with its measured delta and the tracker row that
//! owns it. Which fixtures pass and which deviate, edge by edge, is published in
//! `fixtures/oracle/REPORT.md`, generated from the committed references by
//! `the_published_oracle_report_is_current` and refused when stale. A registered edge is compared against `oracle + delta` within the
//! *same* 40-twip band, so the gate still fails if that edge moves at all — in
//! either direction, a fix included, which is what forces the entry to be revisited
//! rather than to rot. `known_divergences_are_still_divergent` additionally refuses
//! an entry small enough that the plain comparison would have passed, so the
//! registry cannot grow into a general slack allowance.
//!
//! # Blessing protocol
//!
//! The reference files are produced by running `scripts/oracle/extract-geometry.sh`
//! under a pinned LibreOffice ([`ORACLE_LIBREOFFICE_VERSION`]) — in CI by the
//! `.github/workflows/oracle-geometry.yml` re-bless job, which is deliberately not
//! part of the hermetic main CI. A gated fixture with no trustworthy committed
//! reference **fails** the comparison — it used to be skipped, which is how the
//! gate sat inert — and one whose reference predates the current extraction
//! semantics ([`ORACLE_SCHEMA`]) is compared only on page count and page size — the
//! two quantities no schema bump has changed — until the re-bless job regenerates
//! it. Never hand-edit a blessed reference.
//!
//! `the_oracle_gate_is_armed` asserts the same thing independently of the
//! comparison (and on Windows, where the comparison is skipped): every fixture in
//! [`ORACLE_FIXTURES`] has a trustworthy, current-schema reference, CI runs the
//! gate on pull requests, and the re-bless job regenerates every reference this
//! file reads. Deleting, staling or voiding a reference fails the build instead of
//! turning the gate back off. That is the docs/94 and
//! skill §9 rule — prose may only describe this as a CI gate while a test proves
//! it is armed — and it is the whole content of backlog row FID-P-01, which
//! existed because the workflow was written, merged, described as protecting
//! rendering fidelity, and never once run.

/// One page's oracle-comparable geometry, in twips: the page size, the bounding
/// box of its comparable text (`[x0, y0, x1, y1]`), and the vertical extent of the
/// lines dropped as unshapeable by the pinned faces. Page-level rather than
/// per-block so it survives the absence of a stable block correspondence between
/// the two renderers while still catching gross placement/extent errors.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PageGeom {
    size: [i32; 2],
    content_bbox: Option<[i32; 4]>,
    excluded_extent: i32,
}

/// Whether a committed reference still speaks the current extraction semantics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ContentGate {
    /// The reference is at [`ORACLE_SCHEMA`]: the text region is compared.
    Live,
    /// The reference predates it: only page count and size are compared, because
    /// its `contentBboxTwips` measures a quantity this test no longer produces.
    StaleReference,
}

/// The placement tolerance (twips).
///
/// This is a bound on the *known* residual (see the module docs), not a number
/// picked to clear a failing case. Two terms contribute:
///
/// - **≈2 twips** of PDF coordinate rounding — LibreOffice writes text origins at
///   0.1pt resolution.
/// - **`lineGap / 2` of the largest face on the page** — `parley` splits a face's
///   line gap around the text box, LibreOffice puts it all below the descent. For
///   the bundled metric-compatible faces `lineGap ≈ 0.0327 em`, so this is
///   ≈0.016 em: 4 twips at 12pt, 8 at 24pt, 16 at 48pt.
///
/// 40 twips (2pt) therefore holds for any face in the bundle up to ≈115pt, with
/// ~5× headroom over the corpus fixture's observed 6-twip worst edge. It is *not*
/// enough slack to hide a real layout error: the mis-measurement this gate first
/// caught was 241–4420 twips, and a one-line vertical slip at body size is 276.
///
/// If a future fixture legitimately needs more than this, add the *reason* here —
/// do not raise the number to make a red edge green.
const TOLERANCE_TWIPS: i32 = 40;

/// The content-bbox edges, in the order they are stored.
const EDGES: [&str; 4] = ["x0", "y0", "x1", "y1"];

/// One content-bbox edge on which our layout is known to disagree with the oracle
/// by more than [`TOLERANCE_TWIPS`], recorded so the rest of that fixture can
/// still be gated.
///
/// This is **not** a tolerance. `delta` re-centres the comparison for exactly one
/// edge of one page of one fixture; the 40-twip band around it is unchanged, so
/// the edge is still pinned to ±2pt and any movement — including the divergence
/// being fixed — fails the gate and forces the entry to be re-reviewed.
#[derive(Clone, Copy, Debug)]
struct Divergence {
    fixture: &'static str,
    page: usize,
    edge: &'static str,
    /// `ours − oracle`, in twips, as measured when the entry was added.
    delta: i32,
    /// The tracker row that owns closing it.
    row: &'static str,
    /// What is actually different, in one line.
    reason: &'static str,
}

/// Every human-readable geometry discrepancy between `ours` and the `oracle`
/// reference beyond `tolerance`, after shifting each edge listed in
/// `divergences` by its registered delta. Empty ⇒ the two agree.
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

/// A committed oracle reference: the extraction semantics it was produced with,
/// the faces the producing PDF embedded, plus its per-page geometry.
#[derive(Clone, Debug)]
struct OracleReference {
    schema: u64,
    fonts: Vec<String>,
    pages: Vec<PageGeom>,
}

/// The LibreOffice build a reference must have been produced by.
///
/// This is not decoration. `ubuntu-24.04` ships LibreOffice 24.2.7.2, and
/// LibreOffice's own text layout moved between that and 26.2.4.2 by **558-629
/// twips** on three of this corpus's fixtures — an order of magnitude more than
/// [`TOLERANCE_TWIPS`]. Measured directly: on `real-producer-hyperlinks` our
/// right edge is 4869, LibreOffice 26.2.4.2 says 4867 (2 twips, inside
/// tolerance), and 24.2.7.2 says 5468.
///
/// So "pinned LibreOffice" cannot mean "whatever the runner image happens to
/// ship" — at this tolerance that is not an oracle, it is a moving target. The
/// re-bless job records the build it used into `fixtures/oracle/.toolchain`, and
/// a reference produced by a different one is refused below rather than compared.
///
/// Raising this constant is a deliberate act: it means re-blessing every
/// reference against the new build and reviewing the geometry diff.
const ORACLE_LIBREOFFICE_VERSION: &str = "26.2.4.2";

/// Faces that may legitimately appear in an oracle PDF without being one of the
/// pinned metric-compatible families.
///
/// `Symbol` is LibreOffice's list-bullet face. Its glyphs live in the private-use
/// area (`U+F0B7`), which the extraction script's coverage ranges exclude and our
/// side excludes by resolved face, so every line it touches is dropped from the
/// comparison on both sides before any advance is compared. Nothing else belongs
/// here: adding a face means asserting that its text is either metric-identical
/// to ours or excluded on both sides, and that claim needs review.
const ORACLE_NON_PARITY_FONTS: &[&str] = &["Symbol"];

/// Whether every face the producing PDF embedded is one the comparison can stand
/// behind: a pinned metric-compatible family, or a reviewed non-parity face whose
/// lines both sides exclude.
///
/// This reads provenance off the **artifact** rather than off the producing
/// environment, which is the point. The previous check parsed an `fc-match`
/// transcript, which (a) only describes the machine, not the document, and (b) is
/// meaningless on macOS, where LibreOffice ships and uses its own bundled copies
/// of exactly these families and fontconfig answers for the system's fonts
/// instead. A reference with no fonts recorded proves nothing and is not trusted.
fn embedded_fonts_are_pinned(fonts: &[String]) -> bool {
    /// PostScript-style names, as `pdffonts` prints them with the subset prefix
    /// stripped: the family with spaces removed, optionally `-<style>`.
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

/// Whether the recorded `soffice --version` output names the pinned build.
///
/// Substring rather than equality: the real output carries a build hash and a
/// build id after the version (`LibreOffice 26.2.4.2 0229ac93...`), and neither
/// is stable enough to assert.
fn toolchain_matches_the_pin(toolchain: &str) -> bool {
    toolchain.contains(ORACLE_LIBREOFFICE_VERSION)
}

/// Parses the oracle geometry JSON (the shape `extract-geometry.sh` emits):
/// `{ "schema": 3, "fonts": [..], "pages": [ { "sizeTwips": [w,h],
/// "contentBboxTwips": [x0,y0,x1,y1] | null, "excludedLines": n,
/// "excludedExtentTwips": n } ] }`.
/// Kept dependency-free (no serde) so the harness stays light; a malformed file
/// is a hard error (a produced reference must be well-formed). Fields added by a
/// later schema are read leniently so an older reference still parses far enough
/// for the page-size comparison to stay live.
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

    /// No registered divergence: the plain comparison.
    const PLAIN: &[Divergence] = &[];

    #[test]
    fn identical_geometry_has_no_diffs() {
        let g = vec![page(12240, 15840, Some([1440, 1440, 10800, 14400]))];
        assert!(geometry_diffs(&g, &g, TOLERANCE_TWIPS, ContentGate::Live, PLAIN).is_empty());
    }

    #[test]
    fn within_tolerance_is_accepted_but_beyond_is_reported() {
        let ours = vec![page(12240, 15840, Some([1440, 1440, 10800, 14400]))];
        // Every edge nudged by 30 twips (< 40 tolerance): still a match.
        let close = vec![page(12240, 15840, Some([1470, 1410, 10770, 14430]))];
        assert!(
            geometry_diffs(&ours, &close, TOLERANCE_TWIPS, ContentGate::Live, PLAIN).is_empty()
        );
        // One edge pushed 200 twips out: reported.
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
        // Grouping noise (the bullet-line case: 557 vs 571) stays inside the band…
        oracle[0].excluded_extent = 14;
        assert!(
            geometry_diffs(&ours, &oracle, TOLERANCE_TWIPS, ContentGate::Live, PLAIN).is_empty()
        );
        // …a whole excluded body line does not.
        oracle[0].excluded_extent = 276;
        let diffs = geometry_diffs(&ours, &oracle, TOLERANCE_TWIPS, ContentGate::Live, PLAIN);
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].contains("excluded extent"), "got {diffs:?}");
    }

    #[test]
    fn a_registered_divergence_recentres_one_edge_without_widening_the_band() {
        let registered: &[Divergence] = &[Divergence {
            fixture: "f",
            page: 1,
            edge: "y1",
            delta: 263,
            row: "FID-L-21",
            reason: "test",
        }];
        let oracle = vec![page(12240, 15840, Some([1440, 1440, 10800, 3501]))];
        // Exactly the registered divergence: accepted.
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
        // Unregistered (the raw comparison) the same numbers are a failure, so the
        // entry is load-bearing rather than decorative.
        assert_eq!(
            geometry_diffs(&ours, &oracle, TOLERANCE_TWIPS, ContentGate::Live, PLAIN).len(),
            1
        );
        // The divergence getting WORSE is still caught…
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
        // …and so is it being FIXED, which is the point: the entry must then be
        // deleted deliberately, not left to rot.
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
        // Only the registered edge moves; every other edge keeps the plain band.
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
        // A schema-1 reference's content bbox measures a different quantity, so
        // comparing it would be meaningless — but the page box still must match.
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
        // A reference written before the stamp existed is schema 1, and carries
        // neither font provenance nor an excluded extent.
        let v1 =
            parse_oracle_geometry(r#"{"pages":[{"sizeTwips":[1,2],"contentBboxTwips":null}]}"#);
        assert_eq!(v1.schema, 1);
        assert!(v1.fonts.is_empty());
        assert_eq!(v1.pages[0].excluded_extent, 0);
    }
}

/// Guards on reference PROVENANCE — the two ways a reference can look valid and
/// be worthless. Both have happened: a reference was produced with a substituted
/// font, and a reference was produced by a LibreOffice two years older than the
/// one the engine agrees with.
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
        // LibreOffice draws `w:numFmt="bullet"` markers from Symbol at U+F0B7.
        // The extractor's coverage ranges exclude that code point and our side
        // excludes the line by resolved face, so no Symbol advance is ever
        // compared — see ORACLE_NON_PARITY_FONTS.
        assert!(embedded_fonts_are_pinned(&names(&[
            "LiberationSerif",
            "Symbol"
        ])));
    }

    #[test]
    fn a_single_substituted_face_voids_the_whole_reference() {
        // What actually happened: the packages were installed, fontconfig
        // resolved something else, and nothing noticed until the geometry came
        // back ~17% wide. Reading the faces off the PDF catches it whatever the
        // producing machine's font configuration claimed.
        assert!(!embedded_fonts_are_pinned(&names(&[
            "DejaVuSans",
            "LiberationSerif",
        ])));
        assert!(!embedded_fonts_are_pinned(&names(&["TimesNewRomanPSMT"])));
        // Liberation Sans Narrow is a different family, not a narrow style of a
        // pinned one, and is not metric-compatible with anything we bundle.
        assert!(!embedded_fonts_are_pinned(&names(&[
            "LiberationSansNarrow-Bold"
        ])));
    }

    #[test]
    fn missing_font_provenance_is_not_trust() {
        // A reference recording no faces proves nothing about what produced it.
        assert!(!embedded_fonts_are_pinned(&[]));
        // Nor does one recording only the allowed non-parity face: every line it
        // touches is excluded, so there would be nothing left to compare.
        assert!(!embedded_fonts_are_pinned(&names(&["Symbol"])));
    }

    #[test]
    fn the_pinned_libreoffice_build_is_accepted() {
        let recorded = format!("LibreOffice {ORACLE_LIBREOFFICE_VERSION} 0229ac93fcf0d7cbc63\n");
        assert!(toolchain_matches_the_pin(&recorded));
    }

    #[test]
    fn a_different_libreoffice_build_voids_the_reference() {
        // The exact build `ubuntu-24.04` ships, which produced references
        // 558-629 twips wide on three fixtures.
        assert!(!toolchain_matches_the_pin(
            "LibreOffice 24.2.7.2 420(Build:2)\n"
        ));
        assert!(!toolchain_matches_the_pin(""));
    }
}
