//! The toast (`.toast`): a short message that appears at the bottom right
//! and goes away by itself after [`SHOW_FOR`].

use std::time::Duration;

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{container, row, text};
use iced::{Alignment, Element, Length};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::topbar::popover;
use crate::frontend::components::{icons, spacing, states, typography};

/// How long a toast stays (the artifact's 2.4 s).
pub const SHOW_FOR: Duration = Duration::from_millis(2400);

/// What a toast says: a good outcome or a problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Success,
    Error,
}

/// The toast, laid over the page at its bottom right corner.
pub fn view<'a, M: 'a>(theme: Theme, message: &'a str, kind: Kind) -> Element<'a, M> {
    let (glyph, color) = match kind {
        Kind::Success => (icons::CHECK, theme.primary_ink()),
        Kind::Error => (icons::INFO, theme.negative_front()),
    };
    let card = container(
        row![
            icons::icon(glyph).size(typography::label()).color(color),
            text(message).size(typography::label()),
        ]
        .spacing(spacing::SPACE_10)
        .align_y(Alignment::Center),
    )
    .padding([spacing::SPACE_12, spacing::MD])
    .style(popover(theme, states::RADIUS_ROW_ICON_RADIUS, false));
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Right)
        .align_y(Vertical::Bottom)
        .padding(spacing::SPACE_20)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toast_builds_for_each_kind_in_both_themes_and_lasts_2_4_seconds() {
        for theme in [Theme::Light, Theme::Dark] {
            for kind in [Kind::Success, Kind::Error] {
                let _: Element<'_, ()> = view(theme, "Saved.", kind);
            }
        }
        assert_eq!(SHOW_FOR, Duration::from_millis(2400));
    }
}
