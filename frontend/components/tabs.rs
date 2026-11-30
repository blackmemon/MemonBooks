//! Underline tabs (`.utabs`): 14 px medium text, `--mfg` when inactive and
//! `--fg` with a 2 px `--fg` underline when active, 20 px apart.

use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme as IcedTheme};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::{fonts, spacing, typography};


/// A strip of text tabs (`.utabs`): each label with an optional count badge,
/// the active one over a 2 px underline. `items` are `(label, count)`.
pub fn text_strip<'a, Message: Clone + 'a>(
    theme: Theme,
    items: &[(String, Option<usize>)],
    active: usize,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Element<'a, Message> {
    let mut strip = row![].spacing(spacing::SPACE_20).align_y(Alignment::Center);
    for (index, (label, count)) in items.iter().enumerate() {
        let selected = index == active;
        let mut label_text = text(label.clone())
            .size(typography::label())
            .color(text_color(theme, selected));
        if selected {
            label_text = label_text.font(fonts::MEDIUM);
        }
        let mut content = row![label_text]
            .spacing(spacing::SPACE_8)
            .align_y(Alignment::Center);
        if let Some(count) = count {
            content = content.push(
                container(
                    text(count.to_string())
                        .size(typography::filter_count())
                        .color(text_color(theme, selected)),
                )
                .padding([spacing::SPACE_2, spacing::SPACE_6])
                .style(super::badges::count(theme, selected)),
            );
        }
        strip = strip.push(
            column![
                button(content)
                    .style(tab_button(theme))
                    .padding([spacing::SPACE_10, spacing::SPACE_4])
                    .on_press(on_select(index)),
                container(Space::with_height(Length::Fixed(
                    spacing::TAB_UNDERLINE_HEIGHT
                )))
                .width(Length::Fill)
                .style(underline(theme, selected)),
            ]
            .spacing(spacing::SPACE_2)
            .width(Length::Shrink),
        );
    }
    strip.into()
}

/// `.tabs`: a segmented control -- a `--mut` track (radius 10, 3 px padding)
/// holding 30 px buttons; the current one is a `--bg` chip in `--fg`.
/// `items` are `(label, count)`; a count is shown as `Label (n)`.
pub fn segmented<'a, Message: Clone + 'a>(
    theme: Theme,
    items: &[(String, Option<usize>)],
    active: usize,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Element<'a, Message> {
    let mut strip = row![].spacing(spacing::SPACE_2).align_y(Alignment::Center);
    for (index, (label, count)) in items.iter().enumerate() {
        let selected = index == active;
        let caption = match count {
            Some(n) => format!("{label} ({n})"),
            None => label.clone(),
        };
        // `.tabs button`: weight 500 on every segment, 12 px side padding.
        let content = text(caption)
            .wrapping(iced::widget::text::Wrapping::None)
            .size(typography::small())
            .font(fonts::MEDIUM)
            .color(text_color(theme, selected));
        strip = strip.push(
            button(container(content).height(Length::Fill).align_y(iced::alignment::Vertical::Center))
                .height(Length::Fixed(spacing::grown(SEGMENT_HEIGHT)))
                .padding([0.0, spacing::SPACE_12])
                .style(segment_button(theme, selected))
                .on_press(on_select(index)),
        );
    }
    container(strip)
        .padding(spacing::SPACE_3)
        .style(move |_: &IcedTheme| iced::widget::container::Style {
            background: Some(Background::Color(theme.neutral_bg())),
            border: Border {
                radius: SEGMENT_TRACK_RADIUS.into(),
                ..Border::default()
            },
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// Height of a segment (`.tabs button`).
pub const SEGMENT_HEIGHT: f32 = 30.0;
const SEGMENT_TRACK_RADIUS: f32 = 10.0;
const SEGMENT_RADIUS: f32 = 7.0;

/// A segment: the current one is a `--bg` chip with a hairline shadow.
pub fn segment_button(
    theme: Theme,
    selected: bool,
) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_: &IcedTheme, _: button::Status| button::Style {
        background: selected.then(|| Background::Color(theme.page_bg())),
        text_color: text_color(theme, selected),
        border: Border {
            radius: SEGMENT_RADIUS.into(),
            ..Border::default()
        },
        shadow: if selected {
            crate::frontend::components::shadows::card(theme)
        } else {
            iced::Shadow::default()
        },
    }
}

pub fn text_color(theme: Theme, active: bool) -> Color {
    if active {
        theme.text_primary()
    } else {
        theme.neutral_front()
    }
}

pub fn underline(
    theme: Theme,
    active: bool,
) -> impl Fn(&IcedTheme) -> iced::widget::container::Style {
    move |_iced_theme: &IcedTheme| iced::widget::container::Style {
        background: Some(Background::Color(if active {
            theme.text_primary()
        } else {
            theme.transparent()
        })),
        ..iced::widget::container::Style::default()
    }
}

/// The tab is a plain (borderless, backgroundless) button so its label
/// and underline can be styled directly -- this only strips the default
/// button chrome.
pub fn tab_button(theme: Theme) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_iced_theme: &IcedTheme, _status: button::Status| button::Style {
        background: None,
        text_color: theme.text_primary(),
        border: Border::default(),
        shadow: iced::Shadow::default(),
    }
}
