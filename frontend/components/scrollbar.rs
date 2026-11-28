//! Scrollbar placement: an 8 px bar in its own 8 px gutter beside the
//! content (iced reserves `width + spacing` whenever `spacing` is set),
//! so the bar never paints over what it scrolls. Anything aligned with
//! the scrolled content (a table header) must reserve
//! `spacing::SCROLLBAR_WIDTH` on its right.

use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::slider::Rail;
use iced::widget::vertical_slider::{self, Handle, HandleShape, Status};
use iced::{border, Background, Border, Theme as IcedTheme};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::table;

use crate::frontend::components::{spacing, states};

pub fn bar() -> Scrollbar {
    Scrollbar::new()
        .width(spacing::SCROLLBAR_WIDTH)
        .scroller_width(spacing::SCROLLBAR_WIDTH)
        .spacing(0.0)
}

/// A scroll area's bar in artifact colours: a transparent rail with a
/// `--mfg` thumb (darker while hovered or dragged), fully rounded.
pub fn style(
    theme: Theme,
) -> impl Fn(&IcedTheme, iced::widget::scrollable::Status) -> iced::widget::scrollable::Style {
    use iced::widget::scrollable::{default, Status};
    move |iced_theme: &IcedTheme, status: Status| {
        let mut style = default(iced_theme, status);
        let active = matches!(
            status,
            Status::Hovered {
                is_horizontal_scrollbar_hovered: true,
                ..
            } | Status::Hovered {
                is_vertical_scrollbar_hovered: true,
                ..
            } | Status::Dragged { .. }
        );
        let thumb = if active {
            table::scrollbar_thumb_hover(theme)
        } else {
            table::scrollbar_thumb(theme)
        };
        for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
            rail.background = Some(Background::Color(table::scrollbar_track(theme)));
            rail.border.radius = border::Radius::from(states::RADIUS_PILL);
            rail.scroller.color = thumb;
            rail.scroller.border.radius = border::Radius::from(states::RADIUS_PILL);
        }
        style.gap = Some(Background::Color(table::scrollbar_track(theme)));
        style
    }
}

pub fn vertical() -> Direction {
    Direction::Vertical(bar())
}

/// Right padding for content inside a vertical [`bar`] scroll area, so
/// the content keeps a clear gap from the bar's own gutter.
pub fn gutter() -> iced::Padding {
    iced::Padding {
        right: spacing::SCROLLBAR_WIDTH,
        ..iced::Padding::ZERO
    }
}

/// The bar beside a [`row_snap`](crate::frontend::components::row_snap)
/// grid: a slim rail with a thumb that grows darker when hovered or
/// dragged.
pub fn row_track(theme: Theme) -> impl Fn(&IcedTheme, Status) -> vertical_slider::Style {
    move |_iced_theme: &IcedTheme, status: Status| {
        let thumb = match status {
            Status::Active => table::scrollbar_thumb(theme),
            Status::Hovered | Status::Dragged => table::scrollbar_thumb_hover(theme),
        };
        let track = Background::Color(table::scrollbar_track(theme));
        vertical_slider::Style {
            rail: Rail {
                backgrounds: (track, track),
                width: spacing::SCROLLBAR_WIDTH,
                border: Border {
                    radius: border::radius(spacing::SCROLLBAR_WIDTH),
                    ..Border::default()
                },
            },
            handle: Handle {
                shape: HandleShape::Rectangle {
                    width: 40,
                    border_radius: border::radius(spacing::SCROLLBAR_WIDTH),
                },
                background: Background::Color(thumb),
                border_width: 0.0,
                border_color: theme.transparent(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scroll_style_has_a_transparent_rail_and_a_rounded_thumb() {
        use iced::widget::scrollable::Status;
        for theme in [Theme::Light, Theme::Dark] {
            let style = style(theme)(&IcedTheme::Light, Status::Active);
            let rail = style.horizontal_rail;
            assert_eq!(rail.background, Some(Background::Color(theme.transparent())));
            assert_eq!(rail.scroller.border.radius, border::Radius::from(states::RADIUS_PILL));
        }
    }
}
