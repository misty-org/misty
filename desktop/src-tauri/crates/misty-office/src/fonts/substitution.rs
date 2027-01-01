#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SubstituteKind {
    Bundled,
    MetricCompatible,
    Generic,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BundledFamily {
    pub name: &'static str,
    pub generic: &'static str,
}

pub const ROBOTO: BundledFamily = BundledFamily {
    name: "Roboto",
    generic: "sans-serif",
};
pub const CALADEA: BundledFamily = BundledFamily {
    name: "Caladea",
    generic: "serif",
};
pub const CARLITO: BundledFamily = BundledFamily {
    name: "Carlito",
    generic: "sans-serif",
};
pub const LIBERATION_SANS: BundledFamily = BundledFamily {
    name: "Liberation Sans",
    generic: "sans-serif",
};
pub const LIBERATION_SERIF: BundledFamily = BundledFamily {
    name: "Liberation Serif",
    generic: "serif",
};
pub const LIBERATION_MONO: BundledFamily = BundledFamily {
    name: "Liberation Mono",
    generic: "monospace",
};

#[derive(Clone, Copy, Debug)]
pub struct Substitute {
    pub family: &'static BundledFamily,
    pub kind: SubstituteKind,
}

#[must_use]
pub fn substitute(family: &str) -> Option<Substitute> {
    let key = family.trim().to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    Some(known_family(&key).unwrap_or_else(|| Substitute {
        family: crate::fonts::cjk::east_asian(family).map_or_else(
            || classify_generic(&key),
            |(_, style)| match style {
                crate::fonts::cjk::Style::Sans => &LIBERATION_SANS,
                crate::fonts::cjk::Style::Serif => &LIBERATION_SERIF,
            },
        ),
        kind: SubstituteKind::Generic,
    }))
}

fn known_family(key: &str) -> Option<Substitute> {
    let bundled = |family| {
        Some(Substitute {
            family,
            kind: SubstituteKind::Bundled,
        })
    };
    let metric = |family| {
        Some(Substitute {
            family,
            kind: SubstituteKind::MetricCompatible,
        })
    };
    let generic = |family| {
        Some(Substitute {
            family,
            kind: SubstituteKind::Generic,
        })
    };
    match key {
        "roboto" => bundled(&ROBOTO),
        "caladea" => bundled(&CALADEA),
        "carlito" => bundled(&CARLITO),
        "liberation sans" => bundled(&LIBERATION_SANS),
        "liberation serif" => bundled(&LIBERATION_SERIF),
        "liberation mono" => bundled(&LIBERATION_MONO),
        "arial" | "arial narrow" | "arial black" | "helvetica" | "helvetica neue"
        | "nimbus sans" | "nimbus sans l" | "arimo" => metric(&LIBERATION_SANS),
        "times new roman" | "times" | "nimbus roman" | "nimbus roman no9 l" | "tinos" => {
            metric(&LIBERATION_SERIF)
        }
        "courier new" | "courier" | "nimbus mono" | "nimbus mono l" | "cousine" => {
            metric(&LIBERATION_MONO)
        }
        "calibri" => metric(&CARLITO),
        "cambria" => metric(&CALADEA),
        "ubuntu" | "tahoma" | "verdana" | "segoe" | "segoe ui" | "open sans" | "trebuchet ms"
        | "century gothic" | "sans-serif" | "sans serif" => generic(&LIBERATION_SANS),
        "georgia" | "pt serif" | "old standard tt" | "garamond" | "adobe garamond" | "minion"
        | "minion pro" | "book antiqua" | "palatino" | "palatino linotype" | "constantia"
        | "serif" => generic(&LIBERATION_SERIF),
        "consolas" | "menlo" | "monaco" | "sf mono" | "cascadia code" | "cascadia mono"
        | "andale mono" | "lucida console" | "monospace" => generic(&LIBERATION_MONO),
        _ => None,
    }
}

fn classify_generic(key: &str) -> &'static BundledFamily {
    if key.contains("mono") {
        &LIBERATION_MONO
    } else if key.contains("sans") {
        &LIBERATION_SANS
    } else if key.contains("serif") {
        &LIBERATION_SERIF
    } else {
        &LIBERATION_SANS
    }
}

#[must_use]
pub fn css_stack(requested: &str) -> String {
    css_stack_for(requested, crate::fonts::cjk::default_region())
}

#[must_use]
pub fn css_stack_for(requested: &str, region: crate::fonts::cjk::Region) -> String {
    use crate::fonts::cjk::{Style, Variant, css_family, east_asian};
    let req = requested.trim();
    let own = east_asian(req);
    let (region, style) = own.unwrap_or_else(|| {
        let serif = substitute(req).is_some_and(|s| s.family.generic == "serif");
        (region, if serif { Style::Serif } else { Style::Sans })
    });
    let cjk: Vec<String> = Variant::new(region, style, false)
        .chain()
        .iter()
        .map(|v| format!("\"{}\"", css_family(v.region, v.style)))
        .collect();
    let cjk = cjk.join(", ");
    let Some(sub) = substitute(req) else {
        return format!("\"{}\", {cjk}, {}", ROBOTO.name, ROBOTO.generic);
    };
    let quoted = req.replace('\\', "\\\\").replace('"', "\\\"");
    if own.is_some() {
        let first = css_family(region, style);
        let rest = cjk.replacen(&format!("\"{first}\", "), "", 1);
        format!(
            "\"{first}\", \"{quoted}\", \"{}\", {rest}, {}",
            sub.family.name, sub.family.generic
        )
    } else if sub.family.name.eq_ignore_ascii_case(req) {
        format!("\"{}\", {cjk}, {}", sub.family.name, sub.family.generic)
    } else {
        format!(
            "\"{}\", \"{quoted}\", {cjk}, {}",
            sub.family.name, sub.family.generic
        )
    }
}

pub const PICKER_FAMILIES: &[&str] = &[
    "Andale Mono",
    "Arial",
    "Arial Black",
    "Arial Narrow",
    "Book Antiqua",
    "Caladea",
    "Calibri",
    "Cambria",
    "Carlito",
    "Cascadia Code",
    "Cascadia Mono",
    "Century Gothic",
    "Consolas",
    "Constantia",
    "Courier New",
    "Garamond",
    "Georgia",
    "Helvetica",
    "Helvetica Neue",
    "Liberation Mono",
    "Liberation Sans",
    "Liberation Serif",
    "Lucida Console",
    "Menlo",
    "Monaco",
    "Open Sans",
    "PT Serif",
    "Palatino Linotype",
    "Roboto",
    "SF Mono",
    "Segoe UI",
    "Tahoma",
    "Times New Roman",
    "Trebuchet MS",
    "Ubuntu",
    "Verdana",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_and_metric_partners() {
        assert_eq!(substitute("Carlito").unwrap().kind, SubstituteKind::Bundled);
        let calibri = substitute("Calibri").unwrap();
        assert_eq!(calibri.family.name, "Carlito");
        assert_eq!(calibri.kind, SubstituteKind::MetricCompatible);
        assert_eq!(substitute("Arial").unwrap().family.name, "Liberation Sans");
        assert_eq!(
            substitute("TIMES NEW ROMAN").unwrap().family.name,
            "Liberation Serif"
        );
        assert_eq!(
            substitute("Courier New").unwrap().family.name,
            "Liberation Mono"
        );
        assert_eq!(substitute("Cambria").unwrap().family.name, "Caladea");
    }

    #[test]
    fn picker_families_are_all_explicitly_known() {
        for name in PICKER_FAMILIES {
            let key = name.to_ascii_lowercase();
            assert!(
                known_family(&key).is_some(),
                "picker family {name:?} is not in the substitution table"
            );
        }
    }

    #[test]
    fn picker_families_are_sorted_and_unique() {
        let mut sorted = PICKER_FAMILIES.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted, PICKER_FAMILIES.to_vec());
    }

    #[test]
    fn generic_classification() {
        assert_eq!(
            substitute("Georgia").unwrap().family.name,
            "Liberation Serif"
        );
        assert_eq!(
            substitute("Consolas").unwrap().family.name,
            "Liberation Mono"
        );
        assert_eq!(
            substitute("Verdana").unwrap().family.name,
            "Liberation Sans"
        );
        assert_eq!(
            substitute("Foo Mono").unwrap().family.name,
            "Liberation Mono"
        );
        assert_eq!(
            substitute("Whatever Sans").unwrap().family.name,
            "Liberation Sans"
        );
        assert_eq!(
            substitute("Some Serif").unwrap().family.name,
            "Liberation Serif"
        );
        assert_eq!(
            substitute("Totally Unknown").unwrap().family.name,
            "Liberation Sans"
        );
        assert_eq!(
            substitute("Totally Unknown").unwrap().kind,
            SubstituteKind::Generic
        );
    }

    #[test]
    fn blank_is_none() {
        assert!(substitute("").is_none());
        assert!(substitute("   ").is_none());
    }

    #[test]
    fn css_stack_shape() {
        use crate::fonts::cjk::Region;
        const JP: &str = "\"Misty CJK JP Sans\", \"Misty CJK SC Sans\", \
                          \"Misty CJK TC Sans\", \"Misty CJK KR Sans\"";
        assert_eq!(
            css_stack_for("Calibri", Region::Jp),
            format!("\"Carlito\", \"Calibri\", {JP}, sans-serif")
        );
        assert_eq!(
            css_stack_for("Arial", Region::Jp),
            format!("\"Liberation Sans\", \"Arial\", {JP}, sans-serif")
        );
        assert_eq!(
            css_stack_for("Carlito", Region::Jp),
            format!("\"Carlito\", {JP}, sans-serif")
        );
        assert_eq!(
            css_stack_for("", Region::Jp),
            format!("\"Roboto\", {JP}, sans-serif")
        );
        assert!(
            css_stack_for("Calibri", Region::Kr)
                .contains("\"Calibri\", \"Misty CJK KR Sans\", \"Misty CJK JP Sans\"")
        );
        assert!(
            css_stack_for("Times New Roman", Region::Jp)
                .contains("\"Times New Roman\", \"Misty CJK JP Serif\"")
        );
        assert_eq!(
            css_stack_for("ＭＳ 明朝", Region::Kr),
            "\"Misty CJK JP Serif\", \"ＭＳ 明朝\", \"Liberation Serif\", \
             \"Misty CJK SC Serif\", \"Misty CJK TC Serif\", \
             \"Misty CJK KR Serif\", serif"
        );
        assert!(css_stack_for("Evil\" Font", Region::Jp).contains("\"Evil\\\" Font\""));
    }
}
