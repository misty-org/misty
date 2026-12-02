use std::sync::RwLock;

const TONES: [(u8, u8, u8); 7] = [
    (0x4f, 0x86, 0xe8),
    (0x3f, 0xa4, 0x63),
    (0xe8, 0x83, 0x3a),
    (0x8b, 0x5c, 0xf6),
    (0xe0, 0x55, 0x9b),
    (0xd9, 0xa2, 0x1b),
    (0x14, 0xa3, 0x9a),
];
static TEXT: RwLock<(u8, u8, u8)> = RwLock::new((0xe0, 0xe0, 0xe0));
const TONE_SHARE: f64 = 0.72;

fn text() -> (u8, u8, u8) {
    *TEXT.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn hex_rgb(text: &str) -> Option<(u8, u8, u8)> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some((channel(0)?, channel(2)?, channel(4)?))
}

#[tauri::command]
pub fn browser_agent_tone_text(webview: tauri::Webview, text: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    let rgb = hex_rgb(&text).ok_or("The text color is a #rrggbb color.")?;
    *TEXT
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = rgb;
    Ok(())
}

fn mixed(tone: u8, text: u8) -> f64 {
    (f64::from(tone) * TONE_SHARE + f64::from(text) * (1.0 - TONE_SHARE)) / 255.0
}

pub(crate) fn agent_rgb(agent_id: Option<&str>) -> (f64, f64, f64) {
    let index = match agent_id.filter(|id| !id.is_empty()) {
        None => 0,
        Some(id) => {
            let mut hash: i32 = 0;
            let mut units = [0u16; 2];
            for character in id.chars() {
                let first = character.encode_utf16(&mut units)[0];
                hash = hash.wrapping_mul(31).wrapping_add(i32::from(first));
            }
            (i64::from(hash).abs() % TONES.len() as i64) as usize
        }
    };
    let tone = TONES[index];
    let text = text();
    (
        mixed(tone.0, text.0),
        mixed(tone.1, text.1),
        mixed(tone.2, text.2),
    )
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn agent_css(agent_id: Option<&str>) -> String {
    let (red, green, blue) = agent_rgb(agent_id);
    format!(
        "{},{},{}",
        (red * 255.0).round(),
        (green * 255.0).round(),
        (blue * 255.0).round()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_keeps_the_tone_the_window_gives_it() {
        assert_eq!(agent_rgb(None), agent_rgb(Some("")));
        assert_eq!(agent_rgb(Some("otto")), agent_rgb(Some("otto")));
        let (red, green, blue) = agent_rgb(Some("a"));
        assert!(
            (0.0..=1.0).contains(&red)
                && (0.0..=1.0).contains(&green)
                && (0.0..=1.0).contains(&blue)
        );
    }

    #[test]
    fn reads_only_a_six_digit_color() {
        assert_eq!(hex_rgb("#1F1F1F"), Some((0x1f, 0x1f, 0x1f)));
        assert_eq!(hex_rgb("1f1f1f"), None);
        assert_eq!(hex_rgb("#fff"), None);
        assert_eq!(hex_rgb("#gggggg"), None);
    }
}
