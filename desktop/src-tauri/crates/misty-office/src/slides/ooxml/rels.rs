use std::collections::BTreeSet;

use crate::slides::ooxml::error::OoxmlError;
use crate::slides::ooxml::limits::OoxmlLimits;
use crate::slides::ooxml::xml::{attr, required, walk, wrong_root};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetMode {
    Internal,
    External,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relationship {
    pub id: String,
    pub rel_type: String,
    pub target: String,
    pub mode: TargetMode,
}

const MAX_REPORTED_ID_BYTES: usize = 64;

impl Relationship {
    pub fn reportable_id(&self) -> Option<&str> {
        let id = self.id.as_str();
        let mut chars = id.chars();
        let first = chars.next()?;
        let starts = first == '_' || first.is_alphabetic();
        let rest = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
        (id.len() <= MAX_REPORTED_ID_BYTES && starts && chars.all(rest)).then_some(id)
    }
}

pub(crate) fn parse_relationships(
    bytes: &[u8],
    part: &str,
    limits: &OoxmlLimits,
) -> Result<Vec<Relationship>, OoxmlError> {
    let mut rels = Vec::new();
    let mut ids = BTreeSet::new();
    walk(bytes, part, limits, |e, depth| {
        let name = e.local_name();
        if depth == 1 {
            return if name.as_ref() == b"Relationships" {
                Ok(())
            } else {
                Err(wrong_root(part, "the root element is not Relationships"))
            };
        }
        if name.as_ref() != b"Relationship" {
            return Ok(());
        }
        if rels.len() >= limits.max_part_relationships {
            return Err(OoxmlError::TooManyRelationships {
                limit: limits.max_part_relationships,
            });
        }
        let id = required(e, b"Id", part)?;
        if !ids.insert(id.clone()) {
            return Err(OoxmlError::MalformedXml {
                part: part.to_owned(),
                reason: "a relationship id is repeated",
            });
        }
        let mode = match attr(e, b"TargetMode", part)?.as_deref() {
            None | Some("Internal") => TargetMode::Internal,
            Some("External") => TargetMode::External,
            Some(_) => {
                return Err(OoxmlError::MalformedXml {
                    part: part.to_owned(),
                    reason: "an unknown target mode",
                });
            }
        };
        rels.push(Relationship {
            id,
            rel_type: required(e, b"Type", part)?,
            target: required(e, b"Target", part)?,
            mode,
        });
        Ok(())
    })?;
    Ok(rels)
}

pub fn resolve_internal(source: &str, target: &str) -> Option<String> {
    let target = target.split('#').next().unwrap_or_default();
    let joined;
    let path = if let Some(absolute) = target.strip_prefix('/') {
        absolute
    } else {
        let dir = source.rfind('/').map_or("", |i| &source[..i]);
        joined = if dir.is_empty() {
            target.to_owned()
        } else {
            format!("{dir}/{target}")
        };
        &joined
    };
    let mut out: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            other => out.push(other),
        }
    }
    (!out.is_empty()).then(|| out.join("/"))
}

pub(crate) fn rels_part_for(part: &str) -> String {
    match part.rfind('/') {
        Some(i) => format!("{}/_rels/{}.rels", &part[..i], &part[i + 1..]),
        None => format!("_rels/{part}.rels"),
    }
}

pub(crate) fn source_of_rels(name: &str) -> Option<String> {
    let stem = name.strip_suffix(".rels")?;
    let (dir, file) = stem.rsplit_once("_rels/")?;
    if !dir.is_empty() && !dir.ends_with('/') {
        return None;
    }
    Some(format!("{dir}{file}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ExternalKind {
    Web,
    Contact,
    PowerPointAction,
    LocalOrUnc,
    Script,
    RelativePath,
    Other,
}

impl ExternalKind {
    pub fn is_openable_link(self) -> bool {
        matches!(self, ExternalKind::Web | ExternalKind::Contact)
    }
}

pub fn classify_external(target: &str) -> ExternalKind {
    let squeezed: String = target
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_control())
        .collect::<String>()
        .to_ascii_lowercase();
    if squeezed.starts_with("\\\\") || squeezed.starts_with("//") {
        return ExternalKind::LocalOrUnc;
    }
    let Some((scheme, _)) = squeezed.split_once(':') else {
        return ExternalKind::RelativePath;
    };
    let is_scheme = scheme.chars().enumerate().all(|(i, c)| {
        c.is_ascii_alphabetic() || (i > 0 && (c.is_ascii_digit() || matches!(c, '+' | '-' | '.')))
    });
    if scheme.is_empty() || !is_scheme {
        return ExternalKind::RelativePath;
    }
    match scheme {
        "http" | "https" => ExternalKind::Web,
        "mailto" | "tel" => ExternalKind::Contact,
        "ppaction" => ExternalKind::PowerPointAction,
        "file" => ExternalKind::LocalOrUnc,
        "javascript" | "vbscript" | "data" | "jscript" | "livescript" => ExternalKind::Script,
        s if s.len() == 1 => ExternalKind::LocalOrUnc,
        _ => ExternalKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_absolute_and_fragment_targets() {
        let s = "ppt/slides/slide1.xml";
        assert_eq!(
            resolve_internal(s, "../media/a.png").unwrap(),
            "ppt/media/a.png"
        );
        assert_eq!(
            resolve_internal(s, "/ppt/theme/theme1.xml").unwrap(),
            "ppt/theme/theme1.xml"
        );
        assert_eq!(
            resolve_internal(s, "slide2.xml#x").unwrap(),
            "ppt/slides/slide2.xml"
        );
        assert_eq!(
            resolve_internal("", "ppt/presentation.xml").unwrap(),
            "ppt/presentation.xml"
        );
    }

    #[test]
    fn a_target_above_the_package_root_does_not_resolve() {
        assert_eq!(
            resolve_internal("ppt/slide.xml", "../../../etc/passwd"),
            None
        );
        assert_eq!(resolve_internal("a.xml", "../b.xml"), None);
    }

    const RELS_OPEN: &str = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\" xmlns:x=\"urn:x\">";

    fn read_rels(body: &str) -> Result<Vec<Relationship>, OoxmlError> {
        let xml = format!("{RELS_OPEN}{body}</Relationships>");
        parse_relationships(xml.as_bytes(), "_rels/.rels", &OoxmlLimits::default())
    }

    #[test]
    fn a_foreign_attribute_does_not_shadow_the_plain_one() {
        for body in [
            "<Relationship x:Target=\"evil.xml\" Id=\"a\" Type=\"t\" Target=\"good.xml\"/>",
            "<Relationship Id=\"a\" Type=\"t\" Target=\"good.xml\" x:Target=\"evil.xml\"/>",
            "<Relationship Id=\"a\" Type=\"t\" Target=\"good.xml\" xmlns:Target=\"urn:evil\"/>",
        ] {
            let rels = read_rels(body).unwrap();
            assert_eq!(rels[0].target, "good.xml", "{body}");
        }
    }

    #[test]
    fn a_foreign_attribute_does_not_stand_in_for_a_missing_one() {
        for body in [
            "<Relationship Id=\"a\" Type=\"t\" x:Target=\"evil.xml\"/>",
            "<Relationship x:Id=\"a\" Type=\"t\" Target=\"good.xml\"/>",
            "<Relationship Id=\"a\" x:Type=\"t\" Target=\"good.xml\"/>",
        ] {
            assert_eq!(
                read_rels(body).unwrap_err().code(),
                "SLIDES-XML-0004",
                "{body}"
            );
        }
    }

    #[test]
    fn a_foreign_target_mode_does_not_make_a_relationship_external() {
        let rels = read_rels(
            "<Relationship Id=\"a\" Type=\"t\" Target=\"g.xml\" x:TargetMode=\"External\"/>",
        )
        .unwrap();
        assert_eq!(rels[0].mode, TargetMode::Internal);
    }

    #[test]
    fn only_a_short_ncname_id_may_be_reported() {
        let rel = |id: &str| Relationship {
            id: id.to_owned(),
            rel_type: String::new(),
            target: String::new(),
            mode: TargetMode::Internal,
        };
        for id in ["rId1", "R2c3", "_a", "a-b.c_d", "\u{e9}t\u{e9}"] {
            assert_eq!(rel(id).reportable_id(), Some(id), "{id}");
        }
        let long = "a".repeat(MAX_REPORTED_ID_BYTES + 1);
        for id in [
            "",
            "1a",
            "a b",
            "a:b",
            "<x>",
            "a\n",
            "-a",
            ".a",
            "a/b",
            long.as_str(),
        ] {
            assert_eq!(rel(id).reportable_id(), None, "{id:?}");
        }
        assert!(
            rel(&"a".repeat(MAX_REPORTED_ID_BYTES))
                .reportable_id()
                .is_some()
        );
    }

    #[test]
    fn rels_paths_map_both_ways() {
        assert_eq!(rels_part_for(""), "_rels/.rels");
        assert_eq!(
            rels_part_for("ppt/presentation.xml"),
            "ppt/_rels/presentation.xml.rels"
        );
        assert_eq!(
            source_of_rels("ppt/_rels/presentation.xml.rels").unwrap(),
            "ppt/presentation.xml"
        );
        assert_eq!(source_of_rels("_rels/.rels").unwrap(), "");
        assert_eq!(source_of_rels("ppt/slide.xml"), None);
        assert_eq!(source_of_rels("ppt/not_rels/a.xml.rels"), None);
    }

    #[test]
    fn classification_sees_through_disguises() {
        use ExternalKind::*;
        for (t, want) in [
            ("https://example.com/a", Web),
            ("HTTP://example.com", Web),
            ("mailto:a@example.com", Contact),
            ("ppaction://hlinkshowjump?jump=nextslide", PowerPointAction),
            ("\\\\attacker\\share\\a.png", LocalOrUnc),
            ("//attacker/share", LocalOrUnc),
            ("file:///C:/secret.txt", LocalOrUnc),
            ("C:\\secret.txt", LocalOrUnc),
            ("javascript:alert(1)", Script),
            ("  JaVa\tScRiPt:alert(1)", Script),
            ("java\u{1}script:alert(1)", Script),
            ("data:text/html,x", Script),
            ("vbscript:x", Script),
            ("movie.mp4", RelativePath),
            ("media/a:b.png", RelativePath),
            ("ftp://example.com", Other),
        ] {
            assert_eq!(classify_external(t), want, "{t:?}");
        }
    }

    #[test]
    fn only_web_and_contact_are_openable() {
        assert!(ExternalKind::Web.is_openable_link());
        assert!(ExternalKind::Contact.is_openable_link());
        for k in [
            ExternalKind::Script,
            ExternalKind::LocalOrUnc,
            ExternalKind::Other,
            ExternalKind::RelativePath,
            ExternalKind::PowerPointAction,
        ] {
            assert!(!k.is_openable_link());
        }
    }
}
