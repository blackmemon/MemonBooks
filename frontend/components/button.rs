use iced::widget::button::{Status, Style};
use iced::widget::text::{IntoFragment, Wrapping};
use iced::widget::{button as button_widget, container, row, text, tooltip, Button};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme as IcedTheme};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::{fonts, icons, panels, spacing, states, typography};

/// A button with a bold, single-line label; callers add the style and
/// the press.
pub fn bold<'a, M: 'a>(label: impl IntoFragment<'a>, padding: impl Into<Padding>) -> Button<'a, M> {
    button_widget(
        text(label)
            .size(typography::label())
            .font(fonts::MEDIUM)
            .wrapping(Wrapping::None),
    )
    .padding(padding)
}

/// A bold-labelled button with an icon before the label.
pub fn icon_label<'a, M: 'a>(
    glyph: &'static str,
    label: impl IntoFragment<'a>,
    padding: impl Into<Padding>,
) -> Button<'a, M> {
    button_widget(
        row![
            icons::icon(glyph).size(typography::label()),
            text(label)
                .size(typography::label())
                .font(fonts::MEDIUM)
                .wrapping(Wrapping::None),
        ]
        .spacing(spacing::SPACE_6)
        .align_y(Alignment::Center),
    )
    .padding(padding)
}

/// A full-width button on the neutral tint with a centered bold label.
pub fn wide<'a, M: Clone + 'a>(
    theme: Theme,
    label: impl IntoFragment<'a>,
    on_press: M,
) -> Element<'a, M> {
    button_widget(
        text(label)
            .size(typography::label())
            .font(fonts::MEDIUM)
            .wrapping(Wrapping::None)
            .width(Length::Fill)
            .align_x(Alignment::Center),
    )
    .padding([spacing::SPACE_8, spacing::SPACE_14])
    .width(Length::Fill)
    .style(neutral(theme))
    .on_press(on_press)
    .into()
}

/// Small square icon-only button with a hover tooltip: outlined when
/// `bordered`, bare (tinted on hover) otherwise.
pub fn icon_tool<'a, M: Clone + 'a>(
    theme: Theme,
    glyph: &'static str,
    tip: &'a str,
    on_press: M,
    bordered: bool,
) -> Element<'a, M> {
    tool(
        theme,
        glyph,
        tip,
        on_press,
        bordered,
        (typography::emphasis(), spacing::icon_button_size()),
    )
}

/// [`icon_tool`] in a compact size, for dense rows such as a card's.
pub fn icon_tool_compact<'a, M: Clone + 'a>(
    theme: Theme,
    glyph: &'static str,
    tip: &'a str,
    on_press: M,
) -> Element<'a, M> {
    tool(
        theme,
        glyph,
        tip,
        on_press,
        false,
        (typography::small(), spacing::icon_compact_size()),
    )
}

/// An icon button of `(glyph size, side)` with a hover tooltip.
fn tool<'a, M: Clone + 'a>(
    theme: Theme,
    glyph: &'static str,
    tip: &'a str,
    on_press: M,
    bordered: bool,
    (glyph_size, side): (f32, f32),
) -> Element<'a, M> {
    tooltip(
        button_widget(icons::icon(glyph).size(glyph_size).center())
            .padding(Padding::ZERO)
            .width(Length::Fixed(side))
            .height(Length::Fixed(side))
            .style(outlined_or_plain(theme, bordered, false))
            .on_press(on_press),
        container(text(tip).size(typography::caption()))
            .padding([spacing::SPACE_4, spacing::SPACE_8])
            .style(panels::flat_card(theme, states::RADIUS_MD)),
        tooltip::Position::Bottom,
    )
    .into()
}

/// [`outlined`] (selected when `active`) when `bordered`, [`plain`]
/// otherwise -- for buttons that switch between the two looks.
pub fn outlined_or_plain(
    theme: Theme,
    bordered: bool,
    active: bool,
) -> impl Fn(&IcedTheme, Status) -> Style {
    let outlined = outlined(theme, active);
    let plain = plain(theme);
    move |iced_theme: &IcedTheme, status: Status| {
        if bordered {
            outlined(iced_theme, status)
        } else {
            plain(iced_theme, status)
        }
    }
}

/// A button with no background, border or padding of its own -- for a
/// clickable label such as a sortable column header.
pub fn bare(_theme: Theme) -> impl Fn(&IcedTheme, Status) -> Style {
    |_iced_theme: &IcedTheme, _status: Status| Style::default()
}

/// Dims `color` when the button is disabled (`.btn[disabled]{opacity:.5}`).
fn dim(theme: Theme, status: Status, color: Color) -> Color {
    if matches!(status, Status::Disabled) {
        color.scale_alpha(theme.disabled_alpha())
    } else {
        color
    }
}

fn hovered(status: Status) -> bool {
    matches!(status, Status::Hovered | Status::Pressed)
}

/// One button look: `fill` (None = transparent), label colour, optional
/// 1 px border colour; dimmed when disabled; radius `--r-8`.
fn look(
    theme: Theme,
    status: Status,
    fill: Option<Color>,
    label: Color,
    border: Option<Color>,
) -> Style {
    Style {
        background: fill.map(|color| Background::Color(dim(theme, status, color))),
        text_color: dim(theme, status, label),
        border: Border {
            color: border.map_or(Color::TRANSPARENT, |color| dim(theme, status, color)),
            width: if border.is_some() {
                states::STYLES_BORDER_WIDTH_ALPHA
            } else {
                0.0
            },
            radius: states::RADIUS_MD.into(),
        },
        shadow: iced::Shadow::default(),
    }
}

/// `.opt` / `.sw`: an accent swatch button -- filled with the accent, its
/// label in `--prf`, a 2 px `--pri-ink`-style ring when selected.
pub fn swatch(
    theme: Theme,
    accent: crate::frontend::components::appearance::Accent,
    selected: bool,
) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let fill = theme
            .accent_color_of(accent)
            .unwrap_or(Color::from_rgb8(0x4E, 0x4E, 0x52));
        Style {
            background: Some(Background::Color(dim(theme, status, fill))),
            text_color: dim(theme, status, theme.accent_front_of(accent)),
            border: Border {
                color: if selected {
                    theme.text_primary()
                } else {
                    Color::TRANSPARENT
                },
                width: if selected { states::FOCUS_BORDER_WIDTH } else { 0.0 },
                radius: states::RADIUS_MD.into(),
            },
            shadow: iced::Shadow::default(),
        }
    }
}

/// `.btn.sec`: muted fill, default text; hover steps to `--bd`.
pub fn neutral(theme: Theme) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let fill = if hovered(status) {
            theme.neutral_bg_hover()
        } else {
            theme.neutral_bg()
        };
        look(theme, status, Some(fill), theme.neutral_font(), None)
    }
}

/// `.btn`: filled `--pri`, `--prf` label, hover `brightness(1.08)`.
pub fn primary(theme: Theme) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let fill = if hovered(status) {
            theme.primary_hover()
        } else {
            theme.primary()
        };
        look(theme, status, Some(fill), theme.accent_front(), None)
    }
}

/// The secondary action next to a primary one: `.btn.sec`.
pub fn secondary(theme: Theme) -> impl Fn(&IcedTheme, Status) -> Style {
    neutral(theme)
}

/// A two-state toggle button: `.btn` when `active`, `.btn.sec` otherwise.
pub fn mode(theme: Theme, active: bool) -> impl Fn(&IcedTheme, Status) -> Style {
    move |iced_theme: &IcedTheme, status: Status| {
        if active {
            primary(theme)(iced_theme, status)
        } else {
            neutral(theme)(iced_theme, status)
        }
    }
}

/// A confirming action: filled `--suc`, `--on-suc` label.
pub fn positive(theme: Theme) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let fill = if hovered(status) {
            theme.positive_bg_hover()
        } else {
            theme.positive_bg()
        };
        look(theme, status, Some(fill), theme.positive_on(), None)
    }
}

/// A warning/reject action: filled `--des`, `--on-des` label.
pub fn negative(theme: Theme) -> impl Fn(&IcedTheme, Status) -> Style {
    destructive(theme)
}

/// `.btn.des`: filled `--des`, `--on-des` label.
pub fn destructive(theme: Theme) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let fill = if hovered(status) {
            theme.negative_bg_hover()
        } else {
            theme.negative_bg()
        };
        look(theme, status, Some(fill), theme.negative_on(), None)
    }
}

/// `.btn.gh` / `.btn.sq`: no fill, muted text; hover fills `--mut` and
/// the text becomes `--fg`.
pub fn plain(theme: Theme) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        if hovered(status) {
            look(theme, status, Some(theme.neutral_bg()), theme.text_primary(), None)
        } else {
            look(theme, status, None, theme.neutral_front(), None)
        }
    }
}

/// `.tnav button`: ghost; the current group (and hover) fills `--mut` with
/// `--fg` text.
pub fn top_nav(theme: Theme, active: bool) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        if active || hovered(status) {
            look(theme, status, Some(theme.neutral_bg()), theme.text_primary(), None)
        } else {
            look(theme, status, None, theme.neutral_front(), None)
        }
    }
}

/// `.btn.out` in the ink colour: transparent, `--pri-ink` text, `--bd`
/// border; hover fills `--mut`.
pub fn outline_primary(theme: Theme) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let fill = hovered(status).then(|| theme.neutral_bg());
        look(theme, status, fill, theme.primary_ink(), Some(theme.neutral_border()))
    }
}

/// `.ni` / `.ni.on`: a sidebar row. Hover and active fill `--sba`; the
/// active row's label and icon are `--pri-ink`.
pub fn nav_item(theme: Theme, active: bool) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let fill = (active || hovered(status)).then(|| theme.sidebar_hover());
        let label = if active {
            theme.primary_ink()
        } else {
            theme.sidebar_text()
        };
        look(theme, status, fill, label, None)
    }
}

/// `.usr`: the sidebar's user row; hover fills `--sba`.
pub fn profile_card(theme: Theme) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let fill = hovered(status).then(|| theme.sidebar_hover());
        look(theme, status, fill, theme.sidebar_text(), None)
    }
}

/// `.btn.out`: transparent, `--bd` border, `--fg` text; hover fills
/// `--mut`. `active` draws the selected state (a `--mut` fill with the
/// ink colour), e.g. the current page box in pagination.
pub fn outlined(theme: Theme, active: bool) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let fill = (active || hovered(status)).then(|| theme.neutral_bg());
        let label = if active {
            theme.primary_ink()
        } else {
            theme.neutral_font()
        };
        look(theme, status, fill, label, Some(theme.neutral_border()))
    }
}

/// The outlined "Back" button that leaves an inline page view.
pub fn back<'a, M: Clone + 'a>(theme: Theme, on_press: M) -> Element<'a, M> {
    icon_label(
        icons::ARROW_LEFT,
        "Back",
        [spacing::SPACE_6, spacing::SPACE_14],
    )
    .style(outlined(theme, false))
    .on_press(on_press)
    .into()
}

/// A clickable card: `--card` with a `--bd` border and `--shd`; hovering
/// fills it `--mut` and draws the border in `--pri-ink`. `tone` is
/// accepted so callers can pass the record's tone; the card stays neutral
/// (the artifact tints only the icon).
pub fn tile(
    theme: Theme,
    _tone: crate::frontend::components::badges::BadgeTone,
) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let hot = hovered(status);
        let mut border = crate::frontend::components::borders::card(theme, states::RADIUS_LG);
        if hot {
            border.color = theme.primary_ink();
        }
        let mut shadow = crate::frontend::components::shadows::card(theme);
        if hot {
            shadow.blur_radius *= 2.0;
        }
        Style {
            background: Some(Background::Color(if hot {
                theme.neutral_bg()
            } else {
                theme.surface()
            })),
            text_color: theme.neutral_font(),
            border,
            shadow,
        }
    }
}

/// A small square cell of a layout grid showing `label`, filled with
/// `tone`'s colors (a neutral tone is the plain surface). `dimmed` fades
/// it back -- e.g. a cell outside the current filter; `selected` rings it
/// in the primary color.
pub fn grid_cell<'a, M: Clone + 'a>(
    theme: Theme,
    label: impl IntoFragment<'a>,
    tone: crate::frontend::components::badges::BadgeTone,
    dimmed: bool,
    selected: bool,
    on_press: M,
) -> Element<'a, M> {
    let (_, foreground) = crate::frontend::components::badges::fill_colors(theme, tone);
    button_widget(
        text(label)
            .size(typography::caption())
            .font(fonts::MEDIUM)
            .color(if dimmed {
                foreground.scale_alpha(theme.disabled_alpha())
            } else {
                foreground
            })
            .wrapping(Wrapping::None)
            .center(),
    )
    .width(Length::Fixed(spacing::grid_cell_size()))
    .height(Length::Fixed(spacing::grid_cell_size()))
    .padding(0)
    .style(cell(theme, tone, dimmed, selected))
    .on_press(on_press)
    .into()
}

/// The style of a [`grid_cell`].
pub fn cell(
    theme: Theme,
    tone: crate::frontend::components::badges::BadgeTone,
    dimmed: bool,
    selected: bool,
) -> impl Fn(&IcedTheme, Status) -> Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let (background, foreground) =
            crate::frontend::components::badges::fill_colors(theme, tone);
        let hovered = matches!(status, Status::Hovered | Status::Pressed);
        let fade = |color: Color| {
            if dimmed {
                color.scale_alpha(theme.disabled_alpha())
            } else {
                color
            }
        };
        let mut border = crate::frontend::components::borders::card(theme, states::RADIUS_SM);
        if selected || hovered {
            border.color = theme.primary_ink();
            border.width = states::FOCUS_BORDER_WIDTH;
        }
        Style {
            background: Some(Background::Color(fade(background))),
            text_color: fade(foreground),
            border,
            shadow: iced::Shadow::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::components::badges::BadgeTone;

    #[test]
    fn a_grid_cell_fades_when_dimmed_and_rings_when_selected() {
        for theme in [Theme::Light, Theme::Dark] {
            let plain =
                cell(theme, BadgeTone::Warning, false, false)(&IcedTheme::Light, Status::Active);
            let dimmed =
                cell(theme, BadgeTone::Warning, true, false)(&IcedTheme::Light, Status::Active);
            let selected =
                cell(theme, BadgeTone::Neutral, false, true)(&IcedTheme::Light, Status::Active);
            assert!(dimmed.text_color.a < plain.text_color.a);
            assert_eq!(selected.border.color, theme.primary_ink());
            let _: Element<'_, ()> = grid_cell(theme, "12", BadgeTone::Negative, false, true, ());
        }
    }

    #[test]
    fn the_compact_tool_builds_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, ()> = icon_tool_compact(theme, icons::EYE, "Show", ());
        }
    }

    #[test]
    fn the_wide_button_builds_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, ()> = wide(theme, "See details", ());
        }
    }

    #[test]
    fn a_tile_turns_its_border_primary_on_hover_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            let style = tile(theme, BadgeTone::Positive);
            let idle = style(&IcedTheme::Light, Status::Active);
            let hover = style(&IcedTheme::Light, Status::Hovered);
            assert_ne!(idle.border.color, theme.primary_ink());
            assert_eq!(hover.border.color, theme.primary_ink());
            assert!(hover.shadow.blur_radius > idle.shadow.blur_radius);
        }
    }

    #[test]
    fn the_button_variants_follow_the_artifact_fills_and_labels() {
        for theme in [Theme::Light, Theme::Dark] {
            let it = &IcedTheme::Light;
            let primary_idle = primary(theme)(it, Status::Active);
            assert_eq!(primary_idle.background, Some(Background::Color(theme.primary())));
            assert_eq!(primary_idle.text_color, theme.accent_front());
            assert_eq!(primary_idle.border.radius.top_left, states::RADIUS_MD);
            let primary_hover = primary(theme)(it, Status::Hovered);
            assert_eq!(primary_hover.background, Some(Background::Color(theme.primary_hover())));
            let secondary = neutral(theme)(it, Status::Active);
            assert_eq!(secondary.background, Some(Background::Color(theme.neutral_bg())));
            assert_eq!(secondary.text_color, theme.neutral_font());
            let outline = outlined(theme, false)(it, Status::Active);
            assert_eq!(outline.background, None);
            assert_eq!(outline.border.color, theme.neutral_border());
            let ghost = plain(theme)(it, Status::Active);
            assert_eq!(ghost.background, None);
            let danger = destructive(theme)(it, Status::Active);
            assert_eq!(danger.text_color, theme.negative_on());
            let disabled = primary(theme)(it, Status::Disabled);
            assert_eq!(disabled.text_color.a, 0.5);
            let active_nav = nav_item(theme, true)(it, Status::Active);
            assert_eq!(active_nav.text_color, theme.primary_ink());
            assert_eq!(active_nav.background, Some(Background::Color(theme.sidebar_active())));
        }
    }
}
