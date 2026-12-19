use ratatui::style::Color;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub name: &'static str,
    pub accent: Color,
    pub accent_secondary: Color,
    pub border: Color,
    pub border_active: Color,
    pub header_fg: Color,
    pub header_bg: Color,
    pub row_highlight_bg: Color,
    pub row_highlight_fg: Color,
    pub text: Color,
    pub muted: Color,
    pub ok: Color,
    pub warn: Color,
    pub danger: Color,
    pub cpu_spark: Color,
    pub mem_spark: Color,
    pub swap_bar: Color,
}

pub const THEMES: &[Theme] = &[
    Theme {
        name: "Ocean",
        accent: Color::Cyan,
        accent_secondary: Color::LightBlue,
        border: Color::DarkGray,
        border_active: Color::Cyan,
        header_fg: Color::Black,
        header_bg: Color::Cyan,
        row_highlight_bg: Color::Rgb(32, 64, 88),
        row_highlight_fg: Color::White,
        text: Color::Reset,
        muted: Color::DarkGray,
        ok: Color::Green,
        warn: Color::Yellow,
        danger: Color::LightRed,
        cpu_spark: Color::Cyan,
        mem_spark: Color::LightMagenta,
        swap_bar: Color::Blue,
    },
    Theme {
        name: "Emerald",
        accent: Color::LightGreen,
        accent_secondary: Color::Green,
        border: Color::DarkGray,
        border_active: Color::LightGreen,
        header_fg: Color::Black,
        header_bg: Color::LightGreen,
        row_highlight_bg: Color::Rgb(22, 68, 42),
        row_highlight_fg: Color::White,
        text: Color::Reset,
        muted: Color::DarkGray,
        ok: Color::LightGreen,
        warn: Color::Yellow,
        danger: Color::LightRed,
        cpu_spark: Color::LightGreen,
        mem_spark: Color::Cyan,
        swap_bar: Color::Yellow,
    },
    Theme {
        name: "Amber",
        accent: Color::Rgb(255, 184, 77),
        accent_secondary: Color::Yellow,
        border: Color::DarkGray,
        border_active: Color::Rgb(255, 184, 77),
        header_fg: Color::Black,
        header_bg: Color::Rgb(255, 184, 77),
        row_highlight_bg: Color::Rgb(84, 56, 20),
        row_highlight_fg: Color::White,
        text: Color::Reset,
        muted: Color::DarkGray,
        ok: Color::LightGreen,
        warn: Color::Rgb(255, 184, 77),
        danger: Color::LightRed,
        cpu_spark: Color::Rgb(255, 184, 77),
        mem_spark: Color::LightYellow,
        swap_bar: Color::LightRed,
    },
    Theme {
        name: "High Contrast",
        accent: Color::White,
        accent_secondary: Color::LightCyan,
        border: Color::Gray,
        border_active: Color::White,
        header_fg: Color::Black,
        header_bg: Color::White,
        row_highlight_bg: Color::White,
        row_highlight_fg: Color::Black,
        text: Color::White,
        muted: Color::Gray,
        ok: Color::LightGreen,
        warn: Color::LightYellow,
        danger: Color::LightRed,
        cpu_spark: Color::LightCyan,
        mem_spark: Color::LightMagenta,
        swap_bar: Color::LightBlue,
    },
];

impl Theme {
    /// Choose a load color (green / yellow / red) based on a 0..100 percentage.
    pub fn load_color(&self, percent: f32) -> Color {
        if percent >= 75.0 {
            self.danger
        } else if percent >= 40.0 {
            self.warn
        } else {
            self.ok
        }
    }
}
