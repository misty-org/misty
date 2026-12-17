// Generated from @misty/ui/styles/theme.css by node tasks/terminal_theme.ts.
// Leave sidebar_bg reset so xterm supplies the active Misty surface.
use super::state::Palette;
use ratatui::style::Color;

pub(super) fn dark() -> Palette {
    Palette {
        accent_fg: None,
        sidebar_bg: Color::Reset,
        accent: Color::Rgb(247, 247, 248),
        panel_bg: Color::Rgb(15, 15, 17),
        active_row_bg: Color::Rgb(38, 38, 42),
        selection_bg: Color::Rgb(58, 58, 64),
        surface0: Color::Rgb(42, 42, 48),
        surface1: Color::Rgb(58, 58, 64),
        surface_dim: Color::Rgb(28, 28, 32),
        overlay0: Color::Rgb(138, 138, 147),
        overlay1: Color::Rgb(162, 162, 170),
        text: Color::Rgb(230, 230, 233),
        subtext0: Color::Rgb(200, 200, 205),
        mauve: Color::Rgb(197, 138, 249),
        green: Color::Rgb(129, 201, 149),
        yellow: Color::Rgb(253, 214, 99),
        red: Color::Rgb(226, 128, 110),
        blue: Color::Rgb(138, 180, 248),
        teal: Color::Rgb(120, 217, 236),
        peach: Color::Rgb(252, 173, 112),
    }
}

pub(super) fn light() -> Palette {
    Palette {
        accent_fg: None,
        sidebar_bg: Color::Reset,
        accent: Color::Rgb(17, 17, 20),
        panel_bg: Color::Rgb(251, 251, 252),
        active_row_bg: Color::Rgb(228, 228, 232),
        selection_bg: Color::Rgb(216, 216, 222),
        surface0: Color::Rgb(205, 205, 212),
        surface1: Color::Rgb(216, 216, 222),
        surface_dim: Color::Rgb(224, 224, 229),
        overlay0: Color::Rgb(107, 107, 116),
        overlay1: Color::Rgb(95, 95, 104),
        text: Color::Rgb(38, 38, 42),
        subtext0: Color::Rgb(43, 43, 48),
        mauve: Color::Rgb(147, 52, 230),
        green: Color::Rgb(30, 142, 62),
        yellow: Color::Rgb(227, 116, 0),
        red: Color::Rgb(180, 72, 58),
        blue: Color::Rgb(26, 115, 232),
        teal: Color::Rgb(0, 123, 131),
        peach: Color::Rgb(250, 144, 62),
    }
}
