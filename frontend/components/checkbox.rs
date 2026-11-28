use iced::widget::checkbox::{Status, Style};
use iced::widget::{button, container, Space};
use iced::{Background, Border, Element, Length};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::states;

pub fn style(theme: Theme) -> impl Fn(&iced::Theme, Status) -> Style {
    move |_iced_theme: &iced::Theme, status: Status| {
        let is_checked = matches!(
            status,
            Status::Active { is_checked: true }
                | Status::Hovered { is_checked: true }
                | Status::Disabled { is_checked: true }
        );

        let is_disabled = matches!(status, Status::Disabled { .. });
        let is_hovered = matches!(status, Status::Hovered { .. });
        let background = match (is_checked, is_disabled, is_hovered) {
            (_, true, _) => theme.neutral_bg(),

            (true, false, true) => theme.primary_hover(),

            (true, false, false) => theme.primary(),
            (false, false, true) => theme.neutral_bg(),
            (false, false, false) => theme.surface(),
        };

        let border_color = match (is_checked, is_disabled, is_hovered) {
            (_, true, _) => theme.neutral_border(),
            (true, false, _) => theme.primary(),
            (false, false, true) => theme.neutral_border_hover(),
            (false, false, false) => theme.neutral_border(),
        };

        Style {
            background: Background::Color(background),
            icon_color: theme.transparent(),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: states::RADIUS_BOX.into(),
            },
            text_color: if is_disabled {
                Some(theme.neutral_front())
            } else {
                None
            },
        }
    }
}

/// State of a select-all checkbox over `selected` of `total` rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Unchecked,
    Partial,
    Checked,
}

impl CheckState {
    pub fn from_counts(selected: usize, total: usize) -> Self {
        if total == 0 || selected == 0 {
            CheckState::Unchecked
        } else if selected >= total {
            CheckState::Checked
        } else {
            CheckState::Partial
        }
    }
}

/// Width and height of the table checkbox (`.cbx`, 16 px).
pub const INDICATOR_WIDTH: f32 = 16.0;
pub const INDICATOR_HEIGHT: f32 = 16.0;
pub const COLUMN_WIDTH: f32 = 32.0;

/// Table checkbox: `--pri` when checked or partial, a `--bd` outline on
/// `--card` when empty.
fn indicator_style(
    theme: Theme,
    state: CheckState,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_iced_theme: &iced::Theme, status: button::Status| {
        let filled = state != CheckState::Unchecked;
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let fill = if filled { theme.primary() } else { theme.surface() };
        let background = if hovered && filled {
            theme.primary_hover()
        } else if hovered {
            theme.neutral_bg()
        } else {
            fill
        };
        let outline = if filled {
            theme.primary()
        } else if hovered {
            theme.neutral_border_hover()
        } else {
            theme.neutral_border()
        };
        button::Style {
            background: Some(Background::Color(background)),
            text_color: theme.accent_front(),
            border: Border {
                color: outline,
                width: 1.0,
                radius: states::RADIUS_BOX.into(),
            },
            shadow: iced::Shadow::default(),
        }
    }
}

/// The select box every table uses (header and rows): a flat indicator
/// inside the fixed-width checkbox column.
pub fn select_box<'a, M: Clone + 'a>(
    theme: Theme,
    state: CheckState,
    on_press: M,
) -> Element<'a, M> {
    container(inline_box(theme, state, on_press))
        .width(Length::Fixed(COLUMN_WIDTH))
        .into()
}

/// The indicator on its own, for a checkbox beside its label (`.cbx`).
pub fn inline_box<'a, M: Clone + 'a>(
    theme: Theme,
    state: CheckState,
    on_press: M,
) -> Element<'a, M> {
    let mark: Element<'a, M> = if state == CheckState::Checked {
        container(crate::frontend::components::icons::icon(crate::frontend::components::icons::CHECK).size(crate::frontend::components::typography::filter_count()).color(theme.accent_front()))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
    } else {
        Space::new(Length::Fill, Length::Fill).into()
    };
    button(mark)
        .width(Length::Fixed(INDICATOR_WIDTH))
        .height(Length::Fixed(INDICATOR_HEIGHT))
        .padding(0)
        .style(indicator_style(theme, state))
        .on_press(on_press)
        .into()
}
