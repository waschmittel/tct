//! Terminal capability detection and degradation.
//!
//! The UI is authored for a modern truecolor emulator; limited terminals —
//! chiefly the Linux console (`TERM=linux`) — get a degraded rendering:
//! RGB colors are quantized to a palette the terminal can show, and glyphs
//! missing from console fonts (heavy box drawing, check marks) are swapped
//! for ones that exist. Detection runs once at startup (`TermCaps::detect`);
//! everything else keys off the resulting value, so tests can pin either
//! tier explicitly.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use ratatui::widgets::BorderType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSupport {
    /// 24-bit RGB passes through unchanged.
    TrueColor,
    /// RGB is quantized to the xterm 256-color palette (emulators that
    /// don't advertise truecolor via `COLORTERM`).
    Ansi256,
    /// Everything is quantized to the 16 ANSI colors (Linux console — the
    /// kernel VT would map richer SGR sequences to its 16-color palette
    /// itself, collapsing pastels to white and dark backgrounds to black).
    /// Chromatic colors keep their hue (`nearest_ansi16`).
    Ansi16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermCaps {
    pub color: ColorSupport,
    /// Whether the terminal font has glyphs beyond the CP437-ish console
    /// repertoire (heavy box drawing, ✓). False on the Linux console.
    pub rich_glyphs: bool,
}

impl TermCaps {
    /// Modern emulator: truecolor, full glyph repertoire.
    pub fn full() -> Self {
        Self {
            color: ColorSupport::TrueColor,
            rich_glyphs: true,
        }
    }

    /// Linux console: 16 colors, console-font glyphs only.
    pub fn linux_tty() -> Self {
        Self {
            color: ColorSupport::Ansi16,
            rich_glyphs: false,
        }
    }

    /// Detect from the environment. `TERM=linux` wins (the console cannot
    /// be upgraded by `COLORTERM`); otherwise `COLORTERM` advertising
    /// truecolor selects full support, and anything else gets the safe
    /// 256-color middle tier.
    pub fn detect() -> Self {
        Self::from_env(
            std::env::var("TERM").ok().as_deref(),
            std::env::var("COLORTERM").ok().as_deref(),
        )
    }

    fn from_env(term: Option<&str>, colorterm: Option<&str>) -> Self {
        if term == Some("linux") {
            return Self::linux_tty();
        }
        let truecolor = colorterm.is_some_and(|c| c.contains("truecolor") || c.contains("24bit"));
        Self {
            color: if truecolor {
                ColorSupport::TrueColor
            } else {
                ColorSupport::Ansi256
            },
            rich_glyphs: true,
        }
    }

    /// Background for the selected card. On the bottom tier the highlight
    /// is pinned to a palette color explicitly instead of trusting the
    /// quantizer to keep the subtle truecolor tone distinguishable from
    /// the plain black background.
    pub fn selection_bg(&self) -> Color {
        match self.color {
            ColorSupport::Ansi16 => Color::DarkGray,
            _ => Color::Rgb(40, 40, 55),
        }
    }

    /// Border of the selected card. Heavy box-drawing glyphs are missing
    /// from console fonts; double-line glyphs are in every VGA font.
    pub fn selected_border_type(&self) -> BorderType {
        if self.rich_glyphs {
            BorderType::Thick
        } else {
            BorderType::Double
        }
    }

    /// Scrollbar thumb glyph. Left half block has a width between the full
    /// block and the thick border line, keeping the outer frame flush.
    pub fn scrollbar_thumb(&self) -> &'static str {
        "▌"
    }

    /// Checklist "done" marker.
    pub fn check_mark(&self) -> &'static str {
        if self.rich_glyphs { "✓" } else { "x" }
    }

    /// Reduce a single color to what the terminal can display.
    pub fn adapt_color(&self, color: Color) -> Color {
        match (self.color, color) {
            (ColorSupport::TrueColor, c) => c,
            (ColorSupport::Ansi256, Color::Rgb(r, g, b)) => {
                Color::Indexed(nearest_indexed(r, g, b))
            }
            (ColorSupport::Ansi256, c) => c,
            (ColorSupport::Ansi16, Color::Rgb(r, g, b)) => nearest_ansi16(r, g, b),
            (ColorSupport::Ansi16, Color::Indexed(i)) => {
                let (r, g, b) = indexed_to_rgb(i);
                nearest_ansi16(r, g, b)
            }
            (ColorSupport::Ansi16, c) => c,
        }
    }

    /// Post-process a rendered frame: quantize every cell's colors. Doing
    /// this on the finished buffer keeps the hundreds of style sites in the
    /// UI unaware of terminal tiers (only styles whose *quantized* form is
    /// unusable — see `selection_bg` — need site-level handling).
    pub fn adapt_buffer(&self, buf: &mut Buffer) {
        if self.color == ColorSupport::TrueColor {
            return;
        }
        for cell in buf.content.iter_mut() {
            cell.fg = self.adapt_color(cell.fg);
            cell.bg = self.adapt_color(cell.bg);
        }
    }
}

/// How far [`TermCaps::dim`] fades text toward the background.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dim {
    Light,
    Medium,
    Strong,
}

impl Dim {
    /// The share of each color channel that stays.
    fn keep(self) -> f32 {
        match self {
            Self::Light => 0.6,
            Self::Medium => 0.4,
            Self::Strong => 0.22,
        }
    }
}

/// The default foreground assumed for blending: light gray on a dark
/// background (ADR-0039 assumes a dark terminal; nothing is queried).
const DEFAULT_FG: (u8, u8, u8) = (208, 208, 208);

impl TermCaps {
    /// Fade the cells of `area` toward a black background, keeping their
    /// hues (the focus mode's fringe rows). The 16-color console would
    /// quantize faded colors back to their bright family, and it has two
    /// levels only: `Light` and `Medium` are its half-bright attribute,
    /// `Strong` dark gray.
    pub fn dim(&self, buf: &mut Buffer, area: Rect, dim: Dim) {
        let area = area.intersection(buf.area);
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                let cell = &mut buf[(x, y)];
                if self.color == ColorSupport::Ansi16 {
                    match dim {
                        Dim::Light | Dim::Medium => cell.modifier.insert(Modifier::DIM),
                        Dim::Strong => cell.fg = Color::DarkGray,
                    }
                } else {
                    cell.fg = fade(rgb_of(cell.fg).unwrap_or(DEFAULT_FG), dim);
                    if let Some(bg) = rgb_of(cell.bg) {
                        cell.bg = fade(bg, dim);
                    }
                }
            }
        }
    }
}

/// `color` as RGB (named colors as the VGA palette, indexed ones as xterm's);
/// `None` for the terminal's default.
fn rgb_of(color: Color) -> Option<(u8, u8, u8)> {
    match color {
        Color::Reset => None,
        Color::Rgb(r, g, b) => Some((r, g, b)),
        Color::Indexed(i) => Some(indexed_to_rgb(i)),
        named => Some(ansi16_rgb(named)),
    }
}

fn fade((r, g, b): (u8, u8, u8), dim: Dim) -> Color {
    let k = dim.keep();
    let f = |v: u8| (f32::from(v) * k).round() as u8;
    Color::Rgb(f(r), f(g), f(b))
}

/// The 16 ANSI colors with their conventional VGA palette values, used as
/// quantization targets on 16-color terminals.
const ANSI16: [(Color, (u8, u8, u8)); 16] = [
    (Color::Black, (0, 0, 0)),
    (Color::Red, (170, 0, 0)),
    (Color::Green, (0, 170, 0)),
    (Color::Yellow, (170, 85, 0)),
    (Color::Blue, (0, 0, 170)),
    (Color::Magenta, (170, 0, 170)),
    (Color::Cyan, (0, 170, 170)),
    (Color::Gray, (170, 170, 170)),
    (Color::DarkGray, (85, 85, 85)),
    (Color::LightRed, (255, 85, 85)),
    (Color::LightGreen, (85, 255, 85)),
    (Color::LightYellow, (255, 255, 85)),
    (Color::LightBlue, (85, 85, 255)),
    (Color::LightMagenta, (255, 85, 255)),
    (Color::LightCyan, (85, 255, 255)),
    (Color::White, (255, 255, 255)),
];

fn dist2(a: (u8, u8, u8), b: (u8, u8, u8)) -> u32 {
    let dr = a.0 as i32 - b.0 as i32;
    let dg = a.1 as i32 - b.1 as i32;
    let db = a.2 as i32 - b.2 as i32;
    (dr * dr + dg * dg + db * db) as u32
}

/// Below this chroma (max − min channel) a color counts as gray.
const MIN_CHROMA: u8 = 32;

/// Hue families of the console palette: anchor hue, dark and light member.
/// VGA "yellow" is brown (170,85,0), which makes it the orange; purple and
/// pink get their own anchors so that labels of those hues stay apart.
const HUE_FAMILIES: [(f64, Color, Color); 8] = [
    (0.0, Color::Red, Color::LightRed),
    (30.0, Color::Yellow, Color::Yellow),
    (60.0, Color::Yellow, Color::LightYellow),
    (120.0, Color::Green, Color::LightGreen),
    (180.0, Color::Cyan, Color::LightCyan),
    (225.0, Color::Blue, Color::LightBlue),
    (270.0, Color::Blue, Color::Magenta),
    (325.0, Color::Magenta, Color::LightMagenta),
];

/// The 16-color stand-in for an RGB color. Nearest RGB alone would put
/// every pastel (light, low chroma) on Gray or White, so labels and board
/// accents could no longer be told apart by color: a chromatic color picks
/// its hue family first and only then the nearer of the family's dark and
/// light member. Grays stay on the gray ramp.
fn nearest_ansi16(r: u8, g: u8, b: u8) -> Color {
    let nearest = |candidates: &[Color]| {
        *candidates
            .iter()
            .min_by_key(|c| dist2((r, g, b), ansi16_rgb(**c)))
            .unwrap()
    };
    if r.max(g).max(b) - r.min(g).min(b) < MIN_CHROMA {
        return nearest(&[Color::Black, Color::DarkGray, Color::Gray, Color::White]);
    }
    let (hue, _, _) = crate::model::label::rgb_to_hsl(r, g, b);
    let hue_dist = |anchor: f64| {
        let d = (hue - anchor).abs();
        d.min(360.0 - d)
    };
    let &(_, dark, light) = HUE_FAMILIES
        .iter()
        .min_by(|a, b| hue_dist(a.0).total_cmp(&hue_dist(b.0)))
        .unwrap();
    nearest(&[dark, light])
}

fn ansi16_rgb(color: Color) -> (u8, u8, u8) {
    ANSI16
        .iter()
        .find(|(c, _)| *c == color)
        .map(|(_, rgb)| *rgb)
        .expect("one of the 16 ANSI colors")
}

/// First index of the xterm 6×6×6 color cube (indices 16–231).
const CUBE_START: u8 = 16;
/// Channel levels of the color cube.
const CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
/// First index of the xterm grayscale ramp (indices 232–255): 24 grays
/// from `GRAY_FIRST` up in steps of `GRAY_STEP` (8..=238).
const GRAY_START: u8 = 232;
const GRAY_FIRST: u8 = 8;
const GRAY_STEP: u8 = 10;
const GRAY_LEVELS: u8 = 24;

fn nearest_cube_level(v: u8) -> usize {
    CUBE_LEVELS
        .iter()
        .enumerate()
        .min_by_key(|&(_, &l)| (v as i32 - l as i32).abs())
        .map(|(i, _)| i)
        .unwrap()
}

/// Nearest xterm-256 index: best of the color cube and the grayscale ramp.
fn nearest_indexed(r: u8, g: u8, b: u8) -> u8 {
    let (qr, qg, qb) = (
        nearest_cube_level(r),
        nearest_cube_level(g),
        nearest_cube_level(b),
    );
    let cube_idx = CUBE_START + (36 * qr + 6 * qg + qb) as u8;
    let cube_rgb = (CUBE_LEVELS[qr], CUBE_LEVELS[qg], CUBE_LEVELS[qb]);

    let mean = (r as i32 + g as i32 + b as i32) / 3;
    let last_offset = ((GRAY_LEVELS - 1) * GRAY_STEP) as i32;
    let rounded_offset = (mean - GRAY_FIRST as i32).clamp(0, last_offset) + GRAY_STEP as i32 / 2;
    let gray_step = (rounded_offset / GRAY_STEP as i32) as u8;
    let gray_idx = GRAY_START + gray_step;
    let gray_v = GRAY_FIRST + GRAY_STEP * gray_step;

    if dist2((r, g, b), (gray_v, gray_v, gray_v)) < dist2((r, g, b), cube_rgb) {
        gray_idx
    } else {
        cube_idx
    }
}

/// RGB value of an xterm-256 palette index (for further reduction to 16).
fn indexed_to_rgb(i: u8) -> (u8, u8, u8) {
    match i {
        0..CUBE_START => ANSI16[i as usize].1,
        CUBE_START..GRAY_START => {
            let c = (i - CUBE_START) as usize;
            (
                CUBE_LEVELS[c / 36],
                CUBE_LEVELS[c / 6 % 6],
                CUBE_LEVELS[c % 6],
            )
        }
        GRAY_START..=u8::MAX => {
            let v = GRAY_FIRST + GRAY_STEP * (i - GRAY_START);
            (v, v, v)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dimmed(caps: TermCaps, fg: Color, bg: Color, dim: Dim) -> ratatui::buffer::Cell {
        let area = Rect::new(0, 0, 2, 1);
        let mut buf = Buffer::empty(area);
        buf[(0, 0)].set_fg(fg).set_bg(bg);
        caps.dim(&mut buf, Rect::new(0, 0, 1, 1), dim);
        assert_eq!(
            buf[(1, 0)],
            ratatui::buffer::Cell::default(),
            "outside the area"
        );
        buf[(0, 0)].clone()
    }

    #[test]
    fn dimming_fades_toward_black_in_three_steps_keeping_the_hue() {
        let caps = TermCaps::full();
        let fg = |dim| dimmed(caps, Color::Rgb(200, 100, 0), Color::Reset, dim).fg;
        assert_eq!(fg(Dim::Light), Color::Rgb(120, 60, 0));
        assert_eq!(fg(Dim::Medium), Color::Rgb(80, 40, 0));
        assert_eq!(fg(Dim::Strong), Color::Rgb(44, 22, 0));
        let light = dimmed(caps, Color::Rgb(200, 100, 0), Color::Reset, Dim::Light);
        assert_eq!(
            light.bg,
            Color::Reset,
            "the background stays the terminal's"
        );
        // The default foreground counts as light gray; named and indexed
        // colors as their palette values; a set background fades too.
        let cell = dimmed(caps, Color::Reset, Color::Indexed(236), Dim::Medium);
        assert_eq!(cell.fg, Color::Rgb(83, 83, 83));
        assert_eq!(cell.bg, Color::Rgb(19, 19, 19));
        assert_eq!(
            dimmed(caps, Color::Red, Color::Reset, Dim::Strong).fg,
            Color::Rgb(37, 0, 0)
        );
    }

    #[test]
    fn the_console_dims_with_its_attribute_and_dark_gray() {
        let caps = TermCaps::linux_tty();
        for dim in [Dim::Light, Dim::Medium] {
            let cell = dimmed(caps, Color::Cyan, Color::Reset, dim);
            assert_eq!(cell.fg, Color::Cyan);
            assert!(cell.modifier.contains(Modifier::DIM));
        }
        let strong = dimmed(caps, Color::Cyan, Color::Reset, Dim::Strong);
        assert_eq!(strong.fg, Color::DarkGray);
    }

    #[test]
    fn detect_linux_term_is_bottom_tier() {
        let caps = TermCaps::from_env(Some("linux"), None);
        assert_eq!(caps, TermCaps::linux_tty());
        // COLORTERM cannot upgrade the console.
        let caps = TermCaps::from_env(Some("linux"), Some("truecolor"));
        assert_eq!(caps, TermCaps::linux_tty());
    }

    #[test]
    fn detect_colorterm_selects_truecolor() {
        for adv in ["truecolor", "24bit"] {
            let caps = TermCaps::from_env(Some("xterm-256color"), Some(adv));
            assert_eq!(caps, TermCaps::full());
        }
    }

    #[test]
    fn detect_without_colorterm_is_middle_tier() {
        let caps = TermCaps::from_env(Some("xterm-256color"), None);
        assert_eq!(caps.color, ColorSupport::Ansi256);
        assert!(caps.rich_glyphs);
    }

    #[test]
    fn ansi16_quantizes_to_nearest_palette_entry() {
        assert_eq!(nearest_ansi16(0, 0, 0), Color::Black);
        assert_eq!(nearest_ansi16(255, 85, 85), Color::LightRed);
        assert_eq!(nearest_ansi16(200, 0, 10), Color::Red);
        assert_eq!(nearest_ansi16(250, 250, 250), Color::White);
    }

    /// Every palette entry maps onto itself.
    #[test]
    fn ansi16_palette_round_trips() {
        for (color, (r, g, b)) in ANSI16 {
            assert_eq!(nearest_ansi16(r, g, b), color, "({r}, {g}, {b})");
        }
    }

    /// Near-grays stay gray, light or dark: no tint is invented.
    #[test]
    fn ansi16_grays_stay_gray() {
        let grays = [Color::Black, Color::DarkGray, Color::Gray, Color::White];
        for (r, g, b) in [(40, 40, 40), (40, 40, 55), (120, 128, 124), (200, 200, 210)] {
            let c = nearest_ansi16(r, g, b);
            assert!(grays.contains(&c), "({r}, {g}, {b}) -> {c:?}");
        }
        assert_eq!(nearest_ansi16(40, 40, 40), Color::Black);
        assert_eq!(nearest_ansi16(235, 235, 240), Color::White);
    }

    /// Pastel labels and accents keep a chromatic color of their hue, and
    /// different named pastels stay different.
    #[test]
    fn ansi16_named_pastels_stay_distinct() {
        use crate::model::label::LabelColor::*;
        let expected = [
            (Red, Color::LightRed),
            (Orange, Color::Yellow),
            (Yellow, Color::LightYellow),
            (Green, Color::LightGreen),
            (Blue, Color::LightBlue),
            (Purple, Color::Magenta),
            (Pink, Color::LightMagenta),
            (Cyan, Color::LightCyan),
        ];
        for (pastel, ansi) in expected {
            let (r, g, b) = pastel.to_rgb();
            assert_eq!(nearest_ansi16(r, g, b), ansi, "{pastel:?}");
        }
    }

    /// The first eight generated pastels (each kept apart from the ones
    /// before, as for new labels and boards) map to eight different colors.
    #[test]
    fn ansi16_generated_pastels_stay_distinct() {
        use crate::model::label::LabelColor;
        let mut pastels: Vec<LabelColor> = Vec::new();
        let mut ansi = Vec::new();
        for _ in 0..8 {
            let pastel = LabelColor::generate_pastel(&pastels);
            let (r, g, b) = pastel.to_rgb();
            let c = nearest_ansi16(r, g, b);
            assert!(!ansi.contains(&c), "{pastel:?} -> {c:?} after {ansi:?}");
            pastels.push(pastel);
            ansi.push(c);
        }
    }

    /// The five alert colors (GitHub dark theme) stay five colors.
    #[test]
    fn ansi16_alert_colors_stay_distinct() {
        use crate::alert::Alert;
        let kinds = [
            Alert::Note,
            Alert::Tip,
            Alert::Important,
            Alert::Caution,
            Alert::Warning,
        ];
        let ansi: Vec<Color> = kinds
            .iter()
            .map(|k| TermCaps::linux_tty().adapt_color(k.tui_color()))
            .collect();
        for (i, c) in ansi.iter().enumerate() {
            assert!(!ansi[..i].contains(c), "{ansi:?}");
        }
    }

    /// The selection highlight must never collapse into the plain black
    /// background on the bottom tier — pinned explicitly to DarkGray.
    #[test]
    fn selection_bg_stays_visible_on_bottom_tier() {
        assert_eq!(TermCaps::linux_tty().selection_bg(), Color::DarkGray);
        assert_ne!(
            TermCaps::linux_tty().adapt_color(TermCaps::linux_tty().selection_bg()),
            Color::Black
        );
    }

    #[test]
    fn ansi256_quantizes_rgb_to_indexed() {
        let caps = TermCaps {
            color: ColorSupport::Ansi256,
            rich_glyphs: true,
        };
        // Exact cube color maps onto the cube…
        assert_eq!(
            caps.adapt_color(Color::Rgb(95, 135, 175)),
            Color::Indexed(16 + 36 + 6 * 2 + 3)
        );
        // …and near-grays land on the grayscale ramp.
        match caps.adapt_color(Color::Rgb(40, 40, 42)) {
            Color::Indexed(i) => assert!((232..=255).contains(&i), "expected gray ramp, got {i}"),
            other => panic!("expected Indexed, got {other:?}"),
        }
    }

    /// Every cube and ramp entry quantizes back onto itself.
    #[test]
    fn indexed_round_trips_through_rgb() {
        for i in CUBE_START..=u8::MAX {
            let (r, g, b) = indexed_to_rgb(i);
            assert_eq!(nearest_indexed(r, g, b), i, "index {i} = ({r}, {g}, {b})");
        }
    }

    #[test]
    fn ansi16_reduces_indexed_via_rgb() {
        let caps = TermCaps::linux_tty();
        // 196 is pure red in the cube (255,0,0) — nearest VGA color is
        // the dark red (170,0,0).
        assert_eq!(caps.adapt_color(Color::Indexed(196)), Color::Red);
        assert_eq!(caps.adapt_color(Color::Indexed(255)), Color::White);
    }

    #[test]
    fn truecolor_passes_rgb_through() {
        let c = Color::Rgb(1, 2, 3);
        assert_eq!(TermCaps::full().adapt_color(c), c);
    }

    #[test]
    fn named_colors_untouched_on_all_tiers() {
        for caps in [TermCaps::full(), TermCaps::linux_tty()] {
            assert_eq!(caps.adapt_color(Color::Cyan), Color::Cyan);
        }
    }

    #[test]
    fn glyph_fallbacks() {
        assert_eq!(TermCaps::full().check_mark(), "✓");
        assert_eq!(TermCaps::linux_tty().check_mark(), "x");
        assert_eq!(TermCaps::full().selected_border_type(), BorderType::Thick);
        assert_eq!(
            TermCaps::linux_tty().selected_border_type(),
            BorderType::Double
        );
        assert_eq!(TermCaps::full().scrollbar_thumb(), "▌");
        assert_eq!(TermCaps::linux_tty().scrollbar_thumb(), "▌");
    }

    #[test]
    fn adapt_buffer_leaves_no_rgb_behind() {
        use ratatui::style::Style;
        let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, 4, 1));
        buf.set_string(
            0,
            0,
            "test",
            Style::default()
                .fg(Color::Rgb(1, 2, 3))
                .bg(Color::Rgb(4, 5, 6)),
        );
        TermCaps::linux_tty().adapt_buffer(&mut buf);
        for cell in buf.content.iter() {
            assert!(!matches!(cell.fg, Color::Rgb(..)));
            assert!(!matches!(cell.bg, Color::Rgb(..)));
        }
    }
}
