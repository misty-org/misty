//! Tier 1I export: every row of TIMING and TRANS is in a fixture and comes back from the
//! model; real decks are a fixed point; an edit changes only what it names; a forced rewrite
//! of timing and transitions reads back the same and validates; both branches of
//! `mc:AlternateContent` stay; what would leave a deck wrong is refused with nothing saved.

use misty_slides_export::slide::patch_slide_part;
use misty_slides_import::properties::{Findings, ImportLimits};
use misty_slides_import::slide::{SlideLimits, import_slide_part};
use misty_slides_model::presentation::Percentage;
use misty_slides_model::slide::{SlideKind, SlidePart};
use misty_slides_model::timing::*;
use misty_slides_model::transition::*;
use misty_slides_ooxml::{OoxmlLimits, Relationship, TargetMode, XmlTree};

/// Every node a slide's plain timing holds, to change.
fn timing_of(part: &mut SlidePart) -> &mut SlideTiming {
    match part.timing.as_mut().unwrap() {
        Slot::Plain(timing) => timing,
        other => panic!("{other:?}"),
    }
}

/// A shape only in a branch the resolver did not take is still a shape. `hostile` is not it:
/// a real shape in `mc:Choice`, targeted, and the edit elsewhere in the tree.
#[test]
fn a_target_on_a_shape_in_the_branch_not_taken_is_not_dangling() {
    const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main""#;
    let xml = format!(
        r#"<p:sld {NS}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><mc:AlternateContent><mc:Choice Requires="p14"><p:sp><p:nvSpPr><p:cNvPr id="7" name="c"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/></p:sp></mc:Choice><mc:Fallback><p:sp><p:nvSpPr><p:cNvPr id="8" name="f"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/></p:sp></mc:Fallback></mc:AlternateContent></p:spTree></p:cSld><p:timing><p:bldLst><p:bldP spid="7" grpId="0"/></p:bldLst></p:timing></p:sld>"#
    );
    let part = read_part(xml.as_bytes());
    let mut wanted = part.clone();
    timing_of(&mut wanted)
        .bld_lst
        .as_mut()
        .unwrap()
        .push(BuildEntry::Paragraph(BuildParagraph {
            target: BuildTarget {
                spid: Some(7),
                grp_id: Some(1),
                ui_expand: None,
            },
            ..BuildParagraph::default()
        }));
    let bytes = patch_part(&xml, &wanted).unwrap();
    assert_eq!(read_part(&bytes), wanted);
    let mut bad = part.clone();
    timing_of(&mut bad).bld_lst.as_mut().unwrap()[0] = BuildEntry::Paragraph(BuildParagraph {
        target: BuildTarget {
            spid: Some(404),
            grp_id: Some(0),
            ui_expand: None,
        },
        ..BuildParagraph::default()
    });
    assert_eq!(patch_part(&xml, &bad).unwrap_err(), "SLIDES-SLE-0005");
}

fn read_part(xml: &[u8]) -> SlidePart {
    let tree = XmlTree::parse(xml, "s.xml", &OoxmlLimits::default()).unwrap();
    let import = ImportLimits::default();
    let mut findings = Findings::new(import.max_findings);
    let mut color = misty_slides_import::color::Findings::default();
    import_slide_part(
        &tree,
        "s.xml",
        &sound_rels(),
        SlideKind::Slide,
        0,
        &SlideLimits::default(),
        &import,
        &mut findings,
        &mut color,
    )
    .unwrap()
}

fn sound_rels() -> Vec<Relationship> {
    vec![Relationship {
        id: "rId1".to_owned(),
        rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/audio"
            .to_owned(),
        target: "../media/s.wav".to_owned(),
        mode: TargetMode::Internal,
    }]
}

fn patch_part(xml: &str, to: &SlidePart) -> Result<Vec<u8>, String> {
    let mut tree = XmlTree::parse(xml.as_bytes(), "s.xml", &OoxmlLimits::default()).unwrap();
    patch_slide_part(
        &mut tree,
        "s.xml",
        false,
        &sound_rels(),
        to,
        &SlideLimits::default(),
        &ImportLimits::default(),
        &OoxmlLimits::default(),
    )
    .map_err(|e| e.code().to_owned())?;
    Ok(tree.to_bytes())
}

const BARE: &str = r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld></p:sld>"#;

#[test]
fn what_would_leave_a_deck_wrong_is_refused_and_nothing_is_saved() {
    let base = read_part(BARE.as_bytes());
    let with = |change: fn(&mut SlidePart)| {
        let mut part = base.clone();
        change(&mut part);
        patch_part(BARE, &part)
    };
    let vortex = || {
        Box::new(SlideTransition {
            effect: Some(TransitionEffect::Vortex(SideDirectionTransition::default())),
            ..SlideTransition::default()
        })
    };

    // A newer effect outside a branch requiring it.
    let mut part = base.clone();
    part.transition = Some(Slot::Plain(vortex()));
    assert_eq!(patch_part(BARE, &part).unwrap_err(), "SLIDES-EXP-0009");
    // In a branch requiring something else.
    let mut part = base.clone();
    part.transition = Some(Slot::Alternate(Alternates {
        branches: vec![AlternateBranch {
            requires: Some("p15".to_owned()),
            is_choice: true,
            value: Some(vortex()),
        }],
        selected: None,
    }));
    assert_eq!(patch_part(BARE, &part).unwrap_err(), "SLIDES-EXP-0009");
    // `p14:dur` outside a branch.
    assert_eq!(
        with(|p| {
            p.transition = Some(Slot::Plain(Box::new(SlideTransition {
                p14_dur: Some("100".to_owned()),
                ..SlideTransition::default()
            })))
        })
        .unwrap_err(),
        "SLIDES-EXP-0009"
    );
    // A branch requiring a prefix nothing declares.
    assert_eq!(
        with(|p| {
            p.timing = Some(Slot::Alternate(Alternates {
                branches: vec![AlternateBranch {
                    requires: Some("nope".to_owned()),
                    is_choice: true,
                    value: Some(Box::default()),
                }],
                selected: None,
            }))
        })
        .unwrap_err(),
        "SLIDES-EXP-0009"
    );
    // Asking for what the reader could not read.
    assert_eq!(
        with(|p| p.timing = Some(Slot::Unread)).unwrap_err(),
        "SLIDES-EXP-0009"
    );
    // The selected branch has to be what the resolver says: the read-back holds it.
    assert_eq!(
        with(|p| {
            p.timing = Some(Slot::Alternate(Alternates {
                branches: vec![
                    AlternateBranch {
                        requires: Some("p14".to_owned()),
                        is_choice: true,
                        value: Some(Box::default()),
                    },
                    AlternateBranch {
                        requires: None,
                        is_choice: false,
                        value: Some(Box::default()),
                    },
                ],
                selected: Some(0),
            }))
        })
        .unwrap_err(),
        "SLIDES-EXP-0007"
    );
    // A tree built by hand deeper than the reader would believe.
    let mut node = TimeNode::Par(ContainerTimeNode::default());
    for _ in 0..TimingBound::DEPTH {
        node = TimeNode::Par(ContainerTimeNode {
            common: Some(CommonTimeNode {
                child_tn_lst: Some(vec![node]),
                ..CommonTimeNode::default()
            }),
        });
    }
    let mut part = base.clone();
    part.timing = Some(Slot::Plain(Box::new(SlideTiming {
        tn_lst: Some(vec![node]),
        bld_lst: None,
    })));
    assert_eq!(patch_part(BARE, &part).unwrap_err(), "SLIDES-EXP-0008");
    // A value the reader would not believe: the read-back refuses, `accel` here.
    let mut part = base.clone();
    part.timing = Some(Slot::Plain(Box::new(SlideTiming {
        tn_lst: Some(vec![TimeNode::Par(ContainerTimeNode {
            common: Some(CommonTimeNode {
                accel: Some(Percentage(500_000)),
                ..CommonTimeNode::default()
            }),
        })]),
        bld_lst: None,
    })));
    assert_eq!(patch_part(BARE, &part).unwrap_err(), "SLIDES-EXP-0007");
    // A sound relationship the part does not have.
    let mut part = base.clone();
    part.transition = Some(Slot::Plain(Box::new(SlideTransition {
        snd_ac: Some(TransitionSoundAction::Start(TransitionStartSound {
            looping: None,
            snd: Some(EmbeddedSound {
                rel_id: Some("rId99".to_owned()),
                ..EmbeddedSound::default()
            }),
        })),
        ..SlideTransition::default()
    })));
    assert_eq!(patch_part(BARE, &part).unwrap_err(), "SLIDES-EXP-0003");
    // And one it does have goes through.
    let mut part = base.clone();
    part.transition = Some(Slot::Plain(Box::new(SlideTransition {
        snd_ac: Some(TransitionSoundAction::Start(TransitionStartSound {
            looping: Some(true),
            snd: Some(EmbeddedSound {
                rel_id: Some("rId1".to_owned()),
                name: Some("s".to_owned()),
                built_in: None,
            }),
        })),
        ..SlideTransition::default()
    })));
    let bytes = patch_part(BARE, &part).unwrap();
    assert_eq!(read_part(&bytes), part);
}

struct TimingBound;
impl TimingBound {
    const DEPTH: usize = 40;
}

/// A branch shared with other content is left: it is not all this edit's to remove.
#[test]
fn removing_from_alternate_content_that_holds_more_is_refused() {
    const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main""#;
    let xml = format!(
        r#"<p:sld {NS}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld><mc:AlternateContent><mc:Choice Requires="p14"><p:transition/><p:timing/></mc:Choice></mc:AlternateContent></p:sld>"#
    );
    let mut part = read_part(xml.as_bytes());
    assert!(matches!(part.timing, Some(Slot::Alternate(_))));
    assert!(matches!(part.transition, Some(Slot::Alternate(_))));
    part.transition = None;
    assert_eq!(patch_part(&xml, &part).unwrap_err(), "SLIDES-EXP-0009");
}

/// No text from a model in a refusal.
#[test]
fn nothing_from_timing_reaches_an_export_message() {
    let base = read_part(BARE.as_bytes());
    let mut part = base.clone();
    part.timing = Some(Slot::Plain(Box::new(SlideTiming {
        tn_lst: Some(vec![TimeNode::Cmd(CommandBehavior {
            cmd: Some("SECRET\u{1}".to_owned()),
            ..CommandBehavior::default()
        })]),
        bld_lst: None,
    })));
    let mut tree = XmlTree::parse(BARE.as_bytes(), "s.xml", &OoxmlLimits::default()).unwrap();
    let err = patch_slide_part(
        &mut tree,
        "s.xml",
        false,
        &[],
        &part,
        &SlideLimits::default(),
        &ImportLimits::default(),
        &OoxmlLimits::default(),
    )
    .unwrap_err();
    assert_eq!(err.code(), "SLIDES-EXP-0001");
    assert!(!format!("{err}").contains("SECRET"));
}

// --- F4 and the validator on what was written --------------------------------------
