use iced::Font;

/// Geist (SIL OFL 1.1, `assets/fonts/geist/LICENSE`), the artifact
/// design's `--font-sans`. The name is the family stored in the TTF's name
/// table. Set as the application default font in `main.rs`, so every widget
/// without an explicit `.font()` uses it.
pub const DEFAULT: Font = Font::with_name("Geist");
/// Bundled Lucide icon font (`assets/fonts/lucide.ttf`); loaded at app
/// start in `main.rs`. Icons are drawn with this, never the text font.
/// Fixed-width face for column-aligned plain text (payslips).
pub const MONO: Font = Font::MONOSPACE;

pub const ICONS: Font = Font::with_name("lucide");
/// Weight 500: buttons, table headings, active nav rows, field labels.
pub const MEDIUM: Font = Font {
    weight: iced::font::Weight::Medium,
    ..DEFAULT
};
/// Weight 600: card and dialog headings, badges' counts, stat deltas.
pub const SEMIBOLD: Font = Font {
    weight: iced::font::Weight::Semibold,
    ..DEFAULT
};
/// Weight 700: page titles and large figures.
pub const BOLD: Font = Font {
    weight: iced::font::Weight::Bold,
    ..DEFAULT
};

pub const REGULAR_TTF: &[u8] = include_bytes!("../../assets/fonts/geist/Geist-Regular.ttf");
pub const MEDIUM_TTF: &[u8] = include_bytes!("../../assets/fonts/geist/Geist-Medium.ttf");
pub const SEMIBOLD_TTF: &[u8] = include_bytes!("../../assets/fonts/geist/Geist-SemiBold.ttf");
pub const BOLD_TTF: &[u8] = include_bytes!("../../assets/fonts/geist/Geist-Bold.ttf");
/// The Lucide icon font, the face behind [`ICONS`].
pub const ICONS_TTF: &[u8] = include_bytes!("../../assets/fonts/lucide.ttf");

/// Every font the app uses, embedded in the binary at compile time so
/// nothing is read from disk or the system at runtime. `main.rs` loads
/// each one once at startup.
pub const EMBEDDED: [&[u8]; 5] = [REGULAR_TTF, MEDIUM_TTF, SEMIBOLD_TTF, BOLD_TTF, ICONS_TTF];

pub fn button_size() -> f32 {
    super::typography::label()
}

pub fn label_size() -> f32 {
    super::typography::label()
}

/// The brand marks (`logo.rs`) are embedded here with the fonts, the one
/// place that embeds binary assets.
pub const WORDMARK_SVG: &[u8] = include_bytes!("../../assets/logo/wordmark.svg");
pub const MARK_SVG: &[u8] = include_bytes!("../../assets/logo/mark.svg");

#[cfg(test)]
mod tests {
    use super::*;

    fn family_name(font: Font) -> &'static str {
        match font.family {
            iced::font::Family::Name(name) => name,
            other => panic!("expected a named family, got {other:?}"),
        }
    }

    /// The family a face is matched by: the typographic family (name id
    /// 16) when it has one -- Geist Medium is family "Geist" there, but
    /// "Geist Medium" in the legacy id-1 field -- else the plain family.
    fn parsed_family(data: &[u8]) -> String {
        let face = ttf_parser::Face::parse(data, 0).expect("embedded font parses");
        let find = |id: u16| {
            face.names()
                .into_iter()
                .find(|n| n.name_id == id && n.is_unicode())
                .and_then(|n| n.to_string())
        };
        find(ttf_parser::name_id::TYPOGRAPHIC_FAMILY)
            .or_else(|| find(ttf_parser::name_id::FAMILY))
            .expect("embedded font has a family name")
    }

    #[test]
    fn every_embedded_font_is_non_empty_and_parses() {
        for data in EMBEDDED {
            assert!(!data.is_empty());
            ttf_parser::Face::parse(data, 0).expect("embedded font parses");
        }
    }

    #[test]
    fn font_constants_name_the_family_inside_each_embedded_ttf() {
        assert_eq!(parsed_family(REGULAR_TTF), family_name(DEFAULT));
        assert_eq!(parsed_family(BOLD_TTF), family_name(BOLD));
        assert_eq!(parsed_family(MEDIUM_TTF), family_name(MEDIUM));
        assert_eq!(parsed_family(SEMIBOLD_TTF), family_name(SEMIBOLD));
        assert_eq!(parsed_family(ICONS_TTF), family_name(ICONS));
    }

    #[test]
    fn regular_and_bold_are_real_weight_files() {
        let regular = ttf_parser::Face::parse(REGULAR_TTF, 0).unwrap();
        let bold = ttf_parser::Face::parse(BOLD_TTF, 0).unwrap();
        assert_eq!(regular.weight(), ttf_parser::Weight::Normal);
        assert_eq!(bold.weight(), ttf_parser::Weight::Bold);
        assert_eq!(BOLD.weight, iced::font::Weight::Bold);
        let medium = ttf_parser::Face::parse(MEDIUM_TTF, 0).unwrap();
        let semibold = ttf_parser::Face::parse(SEMIBOLD_TTF, 0).unwrap();
        assert_eq!(medium.weight(), ttf_parser::Weight::Medium);
        assert_eq!(semibold.weight(), ttf_parser::Weight::SemiBold);
    }
}
