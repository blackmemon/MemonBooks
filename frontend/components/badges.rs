//! Badges and tones from the artifact design. A status pill (`.bd`) is a
//! solid fill with its `--on-*` label, 22 px high, radius `--r-6`, 12 px
//! medium text. [`tone_colors`] is the soft variant used by icon boxes,
//! timeline dots and plain coloured text: the tone at 18 % over the
//! surface with the tone itself as ink (`.tone0 .. .tone5`).

use iced::widget::text::IntoFragment;
use iced::widget::{container, row, text, Space};
use iced::{Background, Border, Color, Element, Length, Theme as IcedTheme};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::{fonts, icons, spacing, states, typography};

/// `.bd`: a solid status pill -- the tone's fill, its `--on-*` label.
pub fn status_pill<'a, M: 'a>(
    theme: Theme,
    label: impl IntoFragment<'a>,
    tone: BadgeTone,
) -> Element<'a, M> {
    container(
        text(label)
            .size(typography::caption())
            .font(fonts::MEDIUM)
            .color(solid_colors(theme, tone).1),
    )
    .padding([spacing::SPACE_4, spacing::SPACE_8])
    .style(pill(theme, tone))
    .into()
}

/// `.bd.sm`: the small pill of a table cell -- 20 px high, 11 px text,
/// 6 px side padding.
pub fn status_pill_sm<'a, M: 'a>(
    theme: Theme,
    label: impl IntoFragment<'a>,
    tone: BadgeTone,
) -> Element<'a, M> {
    container(
        text(label)
            .size(typography::filter_count())
            .font(fonts::MEDIUM)
            .color(solid_colors(theme, tone).1),
    )
    .padding([spacing::SPACE_3, spacing::SPACE_6])
    .style(pill(theme, tone))
    .into()
}

/// `.bd.sm.pro`: the small solid `--pri` pill (the tree's "Current" tag).
pub fn primary_pill_sm<'a, M: 'a>(theme: Theme, label: impl IntoFragment<'a>) -> Element<'a, M> {
    container(text(label).size(typography::filter_count()).font(fonts::MEDIUM).color(theme.accent_front()))
        .padding([spacing::SPACE_3, spacing::SPACE_6])
        .style(move |_: &IcedTheme| container::Style {
            background: Some(Background::Color(theme.primary())),
            border: Border { radius: states::RADIUS_SM.into(), ..Border::default() },
            ..container::Style::default()
        })
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
    Positive,
    Negative,
    Warning,
    /// `.bd.info`: the blue pill (Approved, Leave, Renewed).
    Info,
    Neutral,
}

/// `(background, foreground)` for a solid pill: `.bd.ok / .bad / .warn /
/// .mut` -- the fill and its `--on-*` label.
pub fn solid_colors(theme: Theme, tone: BadgeTone) -> (Color, Color) {
    match tone {
        BadgeTone::Positive => (theme.positive_bg(), theme.positive_on()),
        BadgeTone::Negative => (theme.negative_bg(), theme.negative_on()),
        BadgeTone::Warning => (theme.warning_bg(), theme.warning_on()),
        BadgeTone::Info => (theme.info_bg(), theme.info_on()),
        BadgeTone::Neutral => (theme.neutral_bg(), theme.neutral_font()),
    }
}

/// `(background, ink)` for the soft variant: the tone at 18 % as the
/// background, the tone itself as the ink (`.tone1`..`.tone5`).
pub fn tone_colors(theme: Theme, tone: BadgeTone) -> (Color, Color) {
    let ink = match tone {
        BadgeTone::Positive => theme.positive_front(),
        BadgeTone::Negative => theme.negative_front(),
        BadgeTone::Warning => theme.warning_front(),
        BadgeTone::Info => theme.info_bg(),
        BadgeTone::Neutral => theme.neutral_front(),
    };
    let background = match tone {
        BadgeTone::Neutral => theme.neutral_bg(),
        _ => Color { a: SOFT_TONE_ALPHA, ..ink },
    };
    (background, ink)
}

/// Opacity of a tone's soft background (`color-mix(.. 18%, transparent)`).
const SOFT_TONE_ALPHA: f32 = 0.18;

/// `.nb`: a count next to a tab label -- `--pri` at 18 % when `active`,
/// `--mut` otherwise.
pub fn count(theme: Theme, active: bool) -> impl Fn(&IcedTheme) -> container::Style {
    move |_iced_theme: &IcedTheme| container::Style {
        background: Some(Background::Color(if active {
            theme.primary_tint(SOFT_TONE_ALPHA)
        } else {
            theme.neutral_bg()
        })),
        border: Border {
            radius: states::RADIUS_BADGE.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `.bd`: the solid pill, radius `--r-6`; the neutral tone also has a
/// `--bd` border. Pair the text with `solid_colors(..).1`.
pub fn pill(theme: Theme, tone: BadgeTone) -> impl Fn(&IcedTheme) -> container::Style {
    move |_iced_theme: &IcedTheme| container::Style {
        background: Some(Background::Color(solid_colors(theme, tone).0)),
        border: Border {
            color: theme.neutral_border(),
            width: if tone == BadgeTone::Neutral { 1.0 } else { 0.0 },
            radius: states::RADIUS_SM.into(),
        },
        ..container::Style::default()
    }
}

/// `.avt`: round initials avatar, `--pri` at 18 % with `--pri-ink`
/// initials. Size it with `spacing::AVATAR_SIZE`.
pub fn avatar(theme: Theme) -> impl Fn(&IcedTheme) -> container::Style {
    move |_iced_theme: &IcedTheme| container::Style {
        background: Some(Background::Color(
            theme.primary_tint(SOFT_TONE_ALPHA),
        )),
        border: Border {
            radius: states::RADIUS_PILL.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `.dwav` / `.pvav`: a round avatar filled with `--pri`, its initials in
/// `--prf` (draw them with `Theme::accent_front`).
pub fn solid_avatar(theme: Theme) -> impl Fn(&IcedTheme) -> container::Style {
    move |_iced_theme: &IcedTheme| container::Style {
        background: Some(Background::Color(theme.primary())),
        border: Border {
            radius: states::RADIUS_PILL.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Up to two capital initials of `name`; `?` when it has none.
pub fn initials(name: &str) -> String {
    let letters: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    if letters.is_empty() {
        "?".to_string()
    } else {
        letters
    }
}

/// A round avatar `size` across holding `name`'s initials.
pub fn initials_avatar<'a, M: 'a>(theme: Theme, name: &str, size: f32) -> Element<'a, M> {
    container(
        text(initials(name))
            .size(typography::small())
            .font(fonts::SEMIBOLD)
            .color(theme.primary_ink()),
    )
    .center_x(Length::Fixed(size))
    .center_y(Length::Fixed(size))
    .style(avatar(theme))
    .into()
}

/// The round marker of a timeline entry: `glyph` on `tone`'s tint.
pub fn timeline_dot<'a, M: 'a>(
    theme: Theme,
    glyph: &'static str,
    tone: BadgeTone,
) -> Element<'a, M> {
    container(
        icons::icon(glyph)
            .size(typography::label())
            .color(tone_colors(theme, tone).1),
    )
    .center_x(Length::Fixed(spacing::grown(spacing::TIMELINE_DOT)))
    .center_y(Length::Fixed(spacing::grown(spacing::TIMELINE_DOT)))
    .style(move |_iced_theme: &IcedTheme| container::Style {
        background: Some(Background::Color(tone_colors(theme, tone).0)),
        border: Border {
            radius: states::RADIUS_PILL.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

/// The tone for a signed amount: positive up, negative down, neutral at
/// zero.
pub fn sign_tone(amount: rust_decimal::Decimal) -> BadgeTone {
    if amount.is_zero() {
        BadgeTone::Neutral
    } else if amount.is_sign_negative() {
        BadgeTone::Negative
    } else {
        BadgeTone::Positive
    }
}

/// A rounded square tinted with `tone`'s background, holding `glyph` in
/// the tone's text color -- the leading mark of a card or list row.
pub fn icon_box<'a, M: 'a>(theme: Theme, glyph: &'static str, tone: BadgeTone) -> Element<'a, M> {
    container(
        icons::icon(glyph)
            .size(typography::panel_title())
            .color(tone_colors(theme, tone).1),
    )
    .center_x(Length::Fixed(spacing::icon_box_size()))
    .center_y(Length::Fixed(spacing::icon_box_size()))
    .style(move |_iced_theme: &IcedTheme| container::Style {
        background: Some(Background::Color(tone_colors(theme, tone).0)),
        border: Border {
            radius: states::RADIUS_MD.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

/// `(background, foreground)` for a filled cell or swatch: the tone's
/// pair, except that a neutral tone is the plain surface.
pub fn fill_colors(theme: Theme, tone: BadgeTone) -> (Color, Color) {
    match tone {
        BadgeTone::Neutral => (theme.surface(), theme.neutral_font()),
        tone => tone_colors(theme, tone),
    }
}

/// One legend entry: a small swatch in `tone`'s fill and its label.
pub fn legend<'a, M: 'a>(
    theme: Theme,
    tone: BadgeTone,
    label: impl IntoFragment<'a>,
) -> Element<'a, M> {
    row![
        container(Space::new(
            Length::Fixed(spacing::LEGEND_SWATCH_SIZE),
            Length::Fixed(spacing::LEGEND_SWATCH_SIZE)
        ))
        .style(move |_iced_theme: &IcedTheme| container::Style {
            background: Some(Background::Color(fill_colors(theme, tone).0)),
            border: crate::frontend::components::borders::card(theme, states::RADIUS_SM),
            ..container::Style::default()
        }),
        text(label)
            .size(typography::caption())
            .color(theme.neutral_front()),
    ]
    .spacing(spacing::SPACE_6)
    .align_y(iced::Alignment::Center)
    .into()
}

/// A coloured dot before a muted label -- a record's state at a glance.
pub fn status_dot<'a, M: 'a>(
    theme: Theme,
    label: impl IntoFragment<'a>,
    tone: BadgeTone,
) -> Element<'a, M> {
    row![
        icons::icon(icons::STATUS_DOT)
            .size(typography::emphasis())
            .color(tone_colors(theme, tone).1),
        text(label)
            .size(typography::label())
            .color(theme.neutral_front()),
    ]
    .spacing(spacing::SPACE_4)
    .align_y(iced::Alignment::Center)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn legend_status_dot_and_fill_colors_build_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            assert_eq!(fill_colors(theme, BadgeTone::Neutral).0, theme.surface());
            assert_eq!(
                fill_colors(theme, BadgeTone::Warning),
                tone_colors(theme, BadgeTone::Warning)
            );
            let _: Element<'_, ()> = legend(theme, BadgeTone::Negative, "Full");
            let _: Element<'_, ()> = status_dot(theme, "Active", BadgeTone::Positive);
        }
    }

    #[test]
    fn sign_tone_follows_the_sign() {
        assert_eq!(sign_tone(dec!(5)), BadgeTone::Positive);
        assert_eq!(sign_tone(dec!(-5)), BadgeTone::Negative);
        assert_eq!(sign_tone(dec!(0)), BadgeTone::Neutral);
    }

    #[test]
    fn icon_box_builds_for_every_tone_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            for tone in [
                BadgeTone::Positive,
                BadgeTone::Negative,
                BadgeTone::Warning,
                BadgeTone::Neutral,
            ] {
                let _: Element<'_, ()> = icon_box(theme, icons::LANDMARK, tone);
            }
        }
    }

    #[test]
    fn a_status_pill_is_a_solid_fill_with_its_on_colour_label() {
        for theme in [Theme::Light, Theme::Dark] {
            assert_eq!(
                solid_colors(theme, BadgeTone::Positive),
                (theme.positive_bg(), theme.positive_on())
            );
            assert_eq!(
                solid_colors(theme, BadgeTone::Negative),
                (theme.negative_bg(), theme.negative_on())
            );
            assert_eq!(
                solid_colors(theme, BadgeTone::Warning),
                (theme.warning_bg(), theme.warning_on())
            );
            let style = pill(theme, BadgeTone::Positive)(&IcedTheme::Light);
            assert_eq!(style.border.radius.top_left, states::RADIUS_SM);
            let _: Element<'_, ()> = status_pill(theme, "Posted", BadgeTone::Positive);
        }
    }

    #[test]
    fn soft_tones_use_the_status_colour_at_18_percent() {
        let (background, ink) = tone_colors(Theme::Dark, BadgeTone::Positive);
        assert_eq!(ink, Theme::Dark.positive_front());
        assert_eq!(background.a, 0.18);
    }
}
