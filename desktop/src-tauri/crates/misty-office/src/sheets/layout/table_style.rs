use crate::sheets::model::Workbook;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableStyleColors {
    pub header_fill: String,
    pub header_text: String,
    pub body_fill: String,
    pub body_text: String,
    pub band_fill: String,
    pub border: String,
}

fn accent_slot(name: &str) -> Option<usize> {
    let split = name.len() - name.chars().rev().take_while(char::is_ascii_digit).count();
    let n: usize = name.get(split..)?.parse().ok()?;
    if n == 0 {
        return None;
    }
    match (n - 1) % 7 {
        0 => None,
        p => Some(3 + p),
    }
}

fn rgb(hex: &str) -> (f64, f64, f64) {
    let h = hex.trim_start_matches('#');
    let h = if h.len() == 8 { &h[2..] } else { h };
    let at = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f64;
    if h.len() < 6 {
        return (0.0, 0.0, 0.0);
    }
    (at(0), at(2), at(4))
}

fn tint(hex: &str, t: f64) -> String {
    let (r, g, b) = rgb(hex);
    let mix = |c: f64| {
        let v = if t >= 0.0 {
            c + (255.0 - c) * t
        } else {
            c * (1.0 + t)
        };
        v.round().clamp(0.0, 255.0) as u8
    };
    format!("{:02X}{:02X}{:02X}", mix(r), mix(g), mix(b))
}

fn wants_light_text(hex: &str) -> bool {
    let (r, g, b) = rgb(hex);
    (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0 < 0.6
}

#[must_use]
pub fn table_style_colors(workbook: &Workbook, name: &str) -> TableStyleColors {
    let base = accent_slot(name)
        .map(|slot| workbook.theme_slot(slot))
        .unwrap_or_else(|| workbook.theme_slot(1))
        .to_owned();

    let family = if name.contains("Dark") {
        Family::Dark
    } else if name.contains("Medium") {
        Family::Medium
    } else {
        Family::Light
    };

    match family {
        Family::Medium => TableStyleColors {
            header_text: if wants_light_text(&base) {
                "FFFFFF".to_owned()
            } else {
                "000000".to_owned()
            },
            body_fill: "FFFFFF".to_owned(),
            body_text: "000000".to_owned(),
            band_fill: tint(&base, 0.80),
            border: tint(&base, 0.35),
            header_fill: base,
        },
        Family::Light => TableStyleColors {
            header_fill: "FFFFFF".to_owned(),
            header_text: tint(&base, -0.25),
            body_fill: "FFFFFF".to_owned(),
            body_text: "000000".to_owned(),
            band_fill: tint(&base, 0.88),
            border: base,
        },
        Family::Dark => TableStyleColors {
            header_text: "FFFFFF".to_owned(),
            body_fill: tint(&base, 0.75),
            body_text: "000000".to_owned(),
            band_fill: tint(&base, 0.55),
            border: tint(&base, -0.55),
            header_fill: tint(&base, -0.35),
        },
    }
}

enum Family {
    Light,
    Medium,
    Dark,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheets::model::Id;

    fn wb() -> Workbook {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.theme_colors = [
            "FFFFFF", "000000", "E7E6E6", "44546A", "4472C4", "ED7D31", "A5A5A5", "FFC000",
            "5B9BD5", "70AD47", "0563C1", "954F72",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        wb
    }

    #[test]
    fn medium2_is_accent1_and_the_accents_cycle_every_seven() {
        assert_eq!(accent_slot("TableStyleMedium2"), Some(4));
        assert_eq!(accent_slot("TableStyleMedium7"), Some(9));
        assert_eq!(accent_slot("TableStyleMedium1"), None);
        assert_eq!(accent_slot("TableStyleMedium8"), None);
        assert_eq!(accent_slot("TableStyleMedium9"), Some(4));
        assert_eq!(accent_slot("TableStyleLight2"), Some(4));
    }

    #[test]
    fn a_medium_style_paints_its_accent_and_a_wash_of_it() {
        let c = table_style_colors(&wb(), "TableStyleMedium2");
        assert_eq!(c.header_fill, "4472C4", "accent1 verbatim");
        assert_eq!(c.header_text, "FFFFFF", "white on a mid blue");
        let (r, g, b) = rgb(&c.band_fill);
        assert!(b > g && g > r, "still blue-ish: {}", c.band_fill);
        assert!(b > 200.0, "and light: {}", c.band_fill);
    }

    #[test]
    fn a_different_style_number_gives_a_different_colour() {
        let green = table_style_colors(&wb(), "TableStyleMedium7");
        let blue = table_style_colors(&wb(), "TableStyleMedium2");
        assert_ne!(green.header_fill, blue.header_fill);
        assert_eq!(green.header_fill, "70AD47");
    }

    #[test]
    fn an_unknown_name_falls_back_to_the_neutral_rather_than_guessing() {
        let c = table_style_colors(&wb(), "SomeCustomStyle");
        assert_eq!(c.header_fill, "FFFFFF", "Light family, neutral base");
        let n = table_style_colors(&wb(), "");
        assert_eq!(n.header_fill, "FFFFFF");
    }

    #[test]
    fn the_body_is_light_so_a_dark_theme_does_not_stripe_a_dark_block() {
        for name in ["TableStyleMedium2", "TableStyleLight2", "TableStyleDark2"] {
            let c = table_style_colors(&wb(), name);
            assert!(!wants_light_text(&c.body_fill), "{name} body must be light");
            assert!(!wants_light_text(&c.band_fill), "{name} band must be light");
            assert_eq!(c.body_text, "000000", "{name}");
        }
    }

    #[test]
    fn a_light_header_takes_dark_text() {
        let mut w = wb();
        w.theme_colors[4] = "FFF2CC".to_owned();
        let c = table_style_colors(&w, "TableStyleMedium2");
        assert_eq!(c.header_text, "000000", "black on a pale fill");
    }
}
