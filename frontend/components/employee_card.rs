//! The "Meet the team" cards of the Employees page (artifact `.ecard`,
//! `.eav`, `.etiles`): a bordered card with a tick, a round tinted avatar
//! with the initials, the name, the role and the team.

use iced::widget::{button, column, container, row, stack, text};
use iced::{Alignment, Background, Element, Length};

use crate::frontend::components::badges::{self, BadgeTone};
use crate::frontend::components::checkbox as checkbox_style;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{borders, fonts, spacing, states, tile_card, typography};

/// `.egrid`: a card is about this wide (the grid fills the row with 12 px gaps).
pub const WIDTH: f32 = 208.0;
/// `.ecard`: the card's height.
const HEIGHT: f32 = 168.0;
/// `.eav`: the avatar's diameter.
const AVATAR: f32 = 56.0;

pub struct Card<M> {
    pub theme: Theme,
    pub tone: usize,
    pub initials: String,
    pub name: String,
    pub role: String,
    pub team: String,
    /// The badge under the team for an archived employee.
    pub archived: Option<String>,
    pub checked: bool,
    pub on_check: Box<dyn Fn(bool) -> M>,
    pub on_open: M,
}

/// `.eav`: a round avatar of `size` with the initials on the tone's tint.
pub fn avatar<'a, M: 'a>(theme: Theme, tone: usize, initials: String, size: f32, text_size: f32) -> Element<'a, M> {
    container(text(initials).size(text_size).font(fonts::BOLD).color(theme.text_primary()))
        .center_x(Length::Fixed(size))
        .center_y(Length::Fixed(size))
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(tile_card::tone(theme, tone))),
            border: borders::card(theme, size / 2.0),
            ..Default::default()
        })
        .into()
}

pub fn card<'a, M: Clone + 'a>(c: Card<M>) -> Element<'a, M> {
    let theme = c.theme;
    let avatar = avatar(theme, c.tone, c.initials, AVATAR, typography::subtitle());
    let mut body = column![
        avatar,
        text(c.name).size(typography::label()).font(fonts::BOLD).color(theme.text_primary()),
        text(c.role).size(typography::caption()).color(theme.neutral_front()),
        text(c.team).size(typography::caption()).color(theme.neutral_front()),
    ]
    .spacing(spacing::SPACE_4)
    .align_x(Alignment::Center)
    .width(Length::Fill);
    if let Some(label) = c.archived {
        body = body.push(badges::status_pill(theme, label, BadgeTone::Neutral));
    }
    let state = if c.checked { checkbox_style::CheckState::Checked } else { checkbox_style::CheckState::Unchecked };
    let tick = checkbox_style::inline_box(theme, state, (c.on_check)(!c.checked));
    let face = button(container(body).padding(iced::Padding { top: spacing::SPACE_20, right: spacing::SPACE_8, bottom: spacing::SPACE_12, left: spacing::SPACE_8 }))
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fixed(spacing::grown(HEIGHT)))
        .style(card_style(theme))
        .on_press(c.on_open);
    stack![face, container(tick).padding(spacing::SPACE_12)].width(Length::Fixed(WIDTH)).into()
}

fn card_style(theme: Theme) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(Background::Color(if matches!(status, button::Status::Hovered) { theme.surface_hover() } else { theme.surface() })),
        border: borders::card(theme, states::RADIUS_LG),
        text_color: theme.text_primary(),
        ..Default::default()
    }
}

/// `.et`: a pill with a bold number and a muted label ("8 Active").
pub fn tile_chip<'a, M: 'a>(theme: Theme, value: usize, label: &str) -> Element<'a, M> {
    container(
        row![
            text(value.to_string()).size(typography::label()).font(fonts::BOLD).color(theme.text_primary()),
            text(label.to_string()).size(typography::caption()).color(theme.neutral_front()),
        ]
        .spacing(spacing::SPACE_4)
        .align_y(Alignment::Center),
    )
    .padding([spacing::SPACE_6, spacing::SPACE_12])
    .style(move |_: &iced::Theme| container::Style {
        background: Some(Background::Color(theme.surface_hover())),
        border: borders::card(theme, states::RADIUS_PILL),
        ..Default::default()
    })
    .into()
}
