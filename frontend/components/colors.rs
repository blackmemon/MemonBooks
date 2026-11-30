//! Colour tokens -- the single source of every colour in the app.
//!
//! Values come from the artifact design (`docs/artifact-design/`), tokens
//! `--bg --fg --card --pop --mut --mfg --bd --pri --suc --des --war --sb*`
//! in its dark (default) and light variants. Method names predate the
//! artifact and are kept so views do not change; the comment on each
//! method names the artifact token it carries.

use iced::Color;

use super::appearance::{self, Accent};
use super::states;

const fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    fn pick(&self, light: Color, dark: Color) -> Color {
        match self {
            Theme::Light => light,
            Theme::Dark => dark,
        }
    }

    /// The iced palette for this theme, so a widget with no style of its
    /// own (default text, scrollbars, menus) still draws in artifact colours.
    pub fn iced(&self) -> iced::Theme {
        iced::Theme::custom(
            match self {
                Theme::Light => "MemonBooks Light".to_string(),
                Theme::Dark => "MemonBooks Dark".to_string(),
            },
            iced::theme::Palette {
                background: self.page_bg(),
                text: self.text_primary(),
                primary: self.primary(),
                success: self.positive_bg(),
                danger: self.negative_bg(),
            },
        )
    }

    /// The chosen accent as a colour: OKLCH 0.65 on dark and 0.46 on light.
    fn accent_color(&self) -> Option<Color> {
        self.accent_color_of(appearance::accent())
    }

    /// [`Self::accent_color`] for a given accent (graphite has none).
    pub fn accent_color_of(&self, accent: Accent) -> Option<Color> {
        let hue = accent.hue()?;
        let lightness = self.pick_alpha(0.46, 0.65);
        let [r, g, b] = appearance::oklch_to_srgb(lightness, accent.chroma(), hue);
        Some(Color { r, g, b, a: 1.0 })
    }

    /// `--prf`: label on a filled primary control -- white for graphite and
    /// on light accents, near-black on dark accents (`light ? white : black`).
    pub fn accent_front(&self) -> Color {
        self.accent_front_of(appearance::accent())
    }

    /// [`Self::accent_front`] for a given accent.
    pub fn accent_front_of(&self, accent: Accent) -> Color {
        match (accent, self) {
            (Accent::Graphite, _) | (_, Theme::Light) => rgb8(0xFF, 0xFF, 0xFF),
            (_, Theme::Dark) => rgb8(0x01, 0x01, 0x01),
        }
    }

    pub fn transparent(&self) -> Color {
        Color {
            a: 0.0,
            ..Color::BLACK
        }
    }

    // ---- Sidebar (`--sb --sba --sbb --sbt --sbm --sbi`) ----------------

    /// `--sb`: sidebar panel.
    pub fn sidebar_bg(&self) -> Color {
        self.pick(rgb8(0xFF, 0xFF, 0xFF), rgb8(0x04, 0x04, 0x04))
    }

    /// `--sba`: hovered sidebar row.
    pub fn sidebar_hover(&self) -> Color {
        self.pick(rgb8(0xEF, 0xF2, 0xF4), rgb8(0x16, 0x16, 0x16))
    }

    /// `--sba`: active sidebar row (the artifact uses one fill for both;
    /// the active row is told apart by its ink colour and weight).
    pub fn sidebar_active(&self) -> Color {
        self.sidebar_hover()
    }

    /// `--sbt`: sidebar labels.
    pub fn sidebar_text(&self) -> Color {
        self.pick(rgb8(0x1B, 0x23, 0x27), rgb8(0xDB, 0xDF, 0xE1))
    }

    /// `--sbm`: sidebar secondary text and group headings.
    pub fn sidebar_muted(&self) -> Color {
        self.pick(rgb8(0x6A, 0x75, 0x7A), rgb8(0x7D, 0x87, 0x8C))
    }

    /// `--sbi`: sidebar icons.
    pub fn sidebar_icon(&self) -> Color {
        self.pick(rgb8(0x6A, 0x75, 0x7A), rgb8(0x9A, 0xA4, 0xA9))
    }

    /// `--sbb`: sidebar borders and dividers.
    pub fn sidebar_divider(&self) -> Color {
        self.pick(rgb8(0xE2, 0xE6, 0xE8), rgb8(0x24, 0x24, 0x24))
    }

    // ---- Surfaces and text ------------------------------------------------

    /// `--bg`: the page.
    pub fn page_bg(&self) -> Color {
        self.pick(rgb8(0xF9, 0xFA, 0xFB), rgb8(0x01, 0x01, 0x01))
    }

    /// `--card`: cards, tables, inputs.
    pub fn surface(&self) -> Color {
        self.pick(rgb8(0xFF, 0xFF, 0xFF), rgb8(0x14, 0x14, 0x14))
    }

    /// `--pop`: dialogs, drawers, menus and tooltips.
    pub fn popover(&self) -> Color {
        self.pick(rgb8(0xFF, 0xFF, 0xFF), rgb8(0x18, 0x18, 0x18))
    }

    /// `--mut`: muted fill -- secondary buttons, tabs track, row hover.
    pub fn neutral_bg(&self) -> Color {
        self.pick(rgb8(0xEF, 0xF2, 0xF4), rgb8(0x1E, 0x1E, 0x1E))
    }

    /// Hover on a `--mut` fill: the next step, `--bd`.
    pub fn neutral_bg_hover(&self) -> Color {
        self.border()
    }

    /// Input hover and table header fill (`--mut`).
    pub fn surface_hover(&self) -> Color {
        self.neutral_bg()
    }

    /// `--fg`: default text.
    pub fn text_primary(&self) -> Color {
        self.pick(rgb8(0x06, 0x0D, 0x11), rgb8(0xE2, 0xE6, 0xE8))
    }

    /// `--fg`: text on a muted control.
    pub fn neutral_font(&self) -> Color {
        self.text_primary()
    }

    /// `--mfg`: secondary text, placeholders, inactive tabs.
    pub fn neutral_front(&self) -> Color {
        self.pick(rgb8(0x61, 0x6B, 0x70), rgb8(0x86, 0x91, 0x97))
    }

    /// `--bd`: borders and dividers.
    pub fn border(&self) -> Color {
        self.pick(rgb8(0xE2, 0xE6, 0xE8), rgb8(0x29, 0x29, 0x29))
    }

    /// `--bd`.
    pub fn neutral_border(&self) -> Color {
        self.border()
    }

    /// Focus / hover border: `--pri-ink`.
    pub fn neutral_border_hover(&self) -> Color {
        self.primary_ink()
    }

    /// `--trk`: slider and progress rails.
    pub fn track(&self) -> Color {
        self.pick(rgb8(0xE4, 0xE8, 0xEA), rgb8(0xEE, 0xEE, 0xEE))
    }

    /// `--scrim`: the dimmed backdrop behind a dialog or drawer.
    /// The dimmed layer behind dialogs and drawers. The artifact's `--scrim`
    /// is black at 40 % (light) / 60 % (dark) blended in gamma space; iced
    /// blends in linear light, where the same alpha dims far less (white text
    /// stays at 150 of 226 instead of 90). The alphas here give the same
    /// result as the artifact: 0.68 and 0.86 (measured on rendered pairs).
    pub fn scrim(&self) -> Color {
        Color {
            a: self.pick_alpha(0.68, 0.86),
            ..Color::BLACK
        }
    }

    fn pick_alpha(&self, light: f32, dark: f32) -> f32 {
        match self {
            Theme::Light => light,
            Theme::Dark => dark,
        }
    }

    // ---- Primary -------------------------------------------------------

    /// `--pri`: filled primary controls.
    pub fn primary(&self) -> Color {
        self.accent_color().unwrap_or(rgb8(0x4E, 0x4E, 0x52))
    }

    /// `--pri-ink`: primary as text, icon or focus ring (lifted toward
    /// white on dark, plain `--pri` on light).
    pub fn primary_ink(&self) -> Color {
        self.accent_color()
            .unwrap_or_else(|| self.pick(rgb8(0x4E, 0x4E, 0x52), rgb8(0xB5, 0xB5, 0xB6)))
    }

    /// Hover on a primary fill: `brightness(1.08)`.
    pub fn primary_hover(&self) -> Color {
        lift(self.primary())
    }

    /// `alpha` of `--pri` over the surface (the artifact's
    /// `color-mix(in oklab, var(--pri) N%, transparent)`).
    pub fn primary_tint(&self, alpha: f32) -> Color {
        Color {
            a: alpha,
            ..self.primary()
        }
    }

    /// `color-mix(in oklab, a t%, b)`, worked out in sRGB: `t` of `a` over
    /// `b`, opaque.
    pub fn mix(&self, a: Color, b: Color, t: f32) -> Color {
        Color {
            r: a.r * t + b.r * (1.0 - t),
            g: a.g * t + b.g * (1.0 - t),
            b: a.b * t + b.b * (1.0 - t),
            a: 1.0,
        }
    }

    /// Kept for callers that scale a tint; the artifact uses one alpha in
    /// both themes.
    pub fn tint_alpha(&self, alpha: f32) -> f32 {
        alpha
    }

    /// Opacity of a disabled control (`.5`).
    pub fn disabled_alpha(&self) -> f32 {
        states::DISABLED_ALPHA
    }

    // ---- Status (`--suc --des --war`, with `--on-*` labels) -------------

    /// `--suc`: success fill.
    pub fn positive_bg(&self) -> Color {
        self.pick(rgb8(0x00, 0x74, 0x06), rgb8(0x2F, 0x9F, 0x3D))
    }

    pub fn positive_bg_hover(&self) -> Color {
        lift(self.positive_bg())
    }

    /// `--suc` as text or icon.
    pub fn positive_front(&self) -> Color {
        self.positive_bg()
    }

    /// `--on-suc`: label on a success fill.
    pub fn positive_on(&self) -> Color {
        self.pick(rgb8(0xFF, 0xFF, 0xFF), rgb8(0x04, 0x14, 0x0A))
    }

    /// `--des`: destructive fill.
    pub fn negative_bg(&self) -> Color {
        self.pick(rgb8(0xE7, 0x00, 0x0B), rgb8(0xFF, 0x3A, 0x37))
    }

    pub fn negative_bg_hover(&self) -> Color {
        lift(self.negative_bg())
    }

    /// `--des` as text or icon.
    pub fn negative_front(&self) -> Color {
        self.negative_bg()
    }

    /// `--on-des`: label on a destructive fill.
    pub fn negative_on(&self) -> Color {
        self.pick(rgb8(0xFF, 0xFF, 0xFF), rgb8(0x1C, 0x03, 0x02))
    }

    /// `--war`: warning fill.
    pub fn warning_bg(&self) -> Color {
        rgb8(0xED, 0x9A, 0x00)
    }

    /// `--war` as text or icon.
    pub fn warning_front(&self) -> Color {
        self.warning_bg()
    }

    /// `--on-war`: label on a warning fill.
    pub fn warning_on(&self) -> Color {
        rgb8(0x1A, 0x11, 0x00)
    }

    /// `--c3`: informational fill.
    pub fn info_bg(&self) -> Color {
        rgb8(0x23, 0x89, 0xE2)
    }

    /// `--on-info`: label on an informational fill.
    pub fn info_on(&self) -> Color {
        rgb8(0x01, 0x0D, 0x1A)
    }

    // ---- Chart / accent series (`--c1 .. --c5`) -------------------------

    /// `--c1 .. --c5` (series 0..=4, wrapping).
    pub fn series(&self, index: usize) -> Color {
        match index % 5 {
            0 => self.primary_ink(),
            1 => rgb8(0x00, 0x92, 0x94),
            2 => rgb8(0x23, 0x89, 0xE2),
            3 => rgb8(0xD4, 0x8E, 0x00),
            _ => rgb8(0xA9, 0x5C, 0xBB),
        }
    }
}

/// `filter: brightness(1.08)`.
fn lift(color: Color) -> Color {
    Color {
        r: (color.r * 1.08).min(1.0),
        g: (color.g * 1.08).min(1.0),
        b: (color.b * 1.08).min(1.0),
        a: color.a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2.x relative luminance of an opaque colour.
    fn luminance(color: Color) -> f32 {
        let linear = |channel: f32| {
            if channel <= 0.03928 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }

    fn contrast_ratio(a: Color, b: Color) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// The artifact's dark (default) palette, token by token.
    #[test]
    fn dark_theme_matches_the_artifact() {
        let _guard = appearance::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        appearance::set(appearance::Appearance::default());
        let d = Theme::Dark;
        assert_eq!(d.page_bg(), rgb8(0x01, 0x01, 0x01)); // --bg
        assert_eq!(d.text_primary(), rgb8(0xE2, 0xE6, 0xE8)); // --fg
        assert_eq!(d.surface(), rgb8(0x14, 0x14, 0x14)); // --card
        assert_eq!(d.popover(), rgb8(0x18, 0x18, 0x18)); // --pop
        assert_eq!(d.neutral_bg(), rgb8(0x1E, 0x1E, 0x1E)); // --mut
        assert_eq!(d.neutral_front(), rgb8(0x86, 0x91, 0x97)); // --mfg
        assert_eq!(d.neutral_border(), rgb8(0x29, 0x29, 0x29)); // --bd
        assert_eq!(d.primary(), rgb8(0x4E, 0x4E, 0x52)); // --pri
        assert_eq!(d.positive_bg(), rgb8(0x2F, 0x9F, 0x3D)); // --suc
        assert_eq!(d.negative_bg(), rgb8(0xFF, 0x3A, 0x37)); // --des
        assert_eq!(d.warning_bg(), rgb8(0xED, 0x9A, 0x00)); // --war
        assert_eq!(d.sidebar_bg(), rgb8(0x04, 0x04, 0x04)); // --sb
        assert_eq!(d.sidebar_hover(), rgb8(0x16, 0x16, 0x16)); // --sba
        assert_eq!(d.sidebar_divider(), rgb8(0x24, 0x24, 0x24)); // --sbb
        assert_eq!(d.sidebar_text(), rgb8(0xDB, 0xDF, 0xE1)); // --sbt
    }

    /// The artifact's `.apx.light` overrides, token by token.
    #[test]
    fn light_theme_matches_the_artifact() {
        let _guard = appearance::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        appearance::set(appearance::Appearance::default());
        let l = Theme::Light;
        assert_eq!(l.page_bg(), rgb8(0xF9, 0xFA, 0xFB));
        assert_eq!(l.text_primary(), rgb8(0x06, 0x0D, 0x11));
        assert_eq!(l.surface(), Color::WHITE);
        assert_eq!(l.neutral_bg(), rgb8(0xEF, 0xF2, 0xF4));
        assert_eq!(l.neutral_front(), rgb8(0x61, 0x6B, 0x70));
        assert_eq!(l.neutral_border(), rgb8(0xE2, 0xE6, 0xE8));
        assert_eq!(l.primary(), rgb8(0x4E, 0x4E, 0x52));
        assert_eq!(l.primary_ink(), l.primary()); // light: --pri-ink = --pri
        assert_eq!(l.positive_bg(), rgb8(0x00, 0x74, 0x06));
        assert_eq!(l.negative_bg(), rgb8(0xE7, 0x00, 0x0B));
        assert_eq!(l.sidebar_bg(), Color::WHITE);
        assert_eq!(l.sidebar_hover(), rgb8(0xEF, 0xF2, 0xF4));
    }

    #[test]
    fn dark_primary_ink_is_primary_mixed_42_percent_with_white() {
        let _guard = appearance::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        appearance::set(appearance::Appearance::default());
        let ink = Theme::Dark.primary_ink();
        let pri = Theme::Dark.primary();
        for (i, p) in [(ink.r, pri.r), (ink.g, pri.g), (ink.b, pri.b)] {
            assert!((i - (p * 0.42 + 0.58)).abs() < 0.01);
        }
    }

    #[test]
    fn text_and_labels_meet_wcag_aa_in_both_themes() {
        let _guard = appearance::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        appearance::set(appearance::Appearance::default());
        for theme in [Theme::Light, Theme::Dark] {
            for bg in [theme.page_bg(), theme.surface(), theme.popover()] {
                assert!(contrast_ratio(theme.text_primary(), bg) >= 7.0);
                assert!(contrast_ratio(theme.neutral_front(), bg) >= 4.5);
                assert!(contrast_ratio(theme.primary_ink(), bg) >= 4.5);
            }
            assert!(contrast_ratio(theme.accent_front(), theme.primary()) >= 7.0);
            assert!(contrast_ratio(theme.positive_on(), theme.positive_bg()) >= 4.5);
            assert!(contrast_ratio(theme.negative_on(), theme.negative_bg()) >= 4.5);
            assert!(contrast_ratio(theme.warning_on(), theme.warning_bg()) >= 4.5);
            assert!(contrast_ratio(theme.info_on(), theme.info_bg()) >= 4.5);
        }
    }

    #[test]
    fn sidebar_text_is_readable_on_every_sidebar_surface() {
        for theme in [Theme::Light, Theme::Dark] {
            for surface in [theme.sidebar_bg(), theme.sidebar_hover()] {
                assert!(contrast_ratio(theme.sidebar_text(), surface) >= 7.0);
                // `--sbm` on `--sba` in the light artifact is 4.3:1.
                assert!(contrast_ratio(theme.sidebar_muted(), surface) >= 4.0);
            }
        }
    }

    #[test]
    fn dark_theme_differs_from_light_for_every_surface_token() {
        assert_ne!(Theme::Dark.page_bg(), Theme::Light.page_bg());
        assert_ne!(Theme::Dark.surface(), Theme::Light.surface());
        assert_ne!(Theme::Dark.text_primary(), Theme::Light.text_primary());
        assert_ne!(Theme::Dark.neutral_bg(), Theme::Light.neutral_bg());
        assert_ne!(Theme::Dark.neutral_front(), Theme::Light.neutral_front());
        assert_ne!(Theme::Dark.neutral_border(), Theme::Light.neutral_border());
        assert_ne!(Theme::Dark.positive_bg(), Theme::Light.positive_bg());
        assert_ne!(Theme::Dark.negative_bg(), Theme::Light.negative_bg());
        assert_ne!(Theme::Dark.sidebar_bg(), Theme::Light.sidebar_bg());
    }

    #[test]
    fn every_accent_keeps_its_label_and_ink_readable() {
        for accent in appearance::ACCENTS {
            for theme in [Theme::Light, Theme::Dark] {
                let fill = theme
                    .accent_color_of(accent)
                    .unwrap_or_else(|| rgb8(0x4E, 0x4E, 0x52));
                let label = contrast_ratio(theme.accent_front_of(accent), fill);
                assert!(label >= 3.0, "{accent:?} {theme:?} label {label:.2}:1");
                let ink = contrast_ratio(fill, theme.surface());
                if accent != Accent::Graphite {
                    assert!(ink >= 3.0, "{accent:?} {theme:?} ink {ink:.2}:1");
                }
            }
        }
    }
}
