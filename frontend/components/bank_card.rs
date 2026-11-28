//! A bank account card (artifact `.bcd`): a tinted card with the net balance,
//! the debit and credit totals, who holds it, when it was opened, the masked
//! number and the on/off switch. Green when active and in credit, red when
//! overdrawn, grey when inactive.

use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Background, Element, Length};

use crate::frontend::components::checkbox as checkbox_style;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{borders, fonts, labels, spacing, states, typography};

/// `.bcd`: at most 340 px wide, at least 170 px tall.
pub const WIDTH: f32 = 340.0;
/// `.bcd2`: the knob of the switch.
const KNOB: f32 = 16.0;
/// `.tgl`: the switch is 40 px wide.
const SWITCH_WIDTH: f32 = 40.0;
/// How strongly the tone tints the card (`color-mix(... 22%, var(--card))`).
const TINT: f32 = 0.22;
/// `.bcG` border: the tone at 45 % over `--bd`.
const BORDER_MIX: f32 = 0.45;
/// `.bcup` / `.bcdn`: the tone at 75 % over the text colour.
const BAR_MIX: f32 = 0.75;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// `.bcG`
    Green,
    /// `.bcR`
    Red,
    /// `.bcK`
    Grey,
}

pub struct Card<M> {
    pub theme: Theme,
    pub tone: Tone,
    pub net: String,
    pub negative: bool,
    pub debit: String,
    pub credit: String,
    pub company: String,
    pub holder: String,
    pub since: String,
    pub number: String,
    pub active: bool,
    pub checked: bool,
    pub on_open: M,
    pub on_check: Box<dyn Fn(bool) -> M>,
    pub on_toggle: M,
}

/// `--suc` / `--des` for the tone, if it has one.
fn tone_color(theme: Theme, tone: Tone) -> Option<iced::Color> {
    match tone {
        Tone::Green => Some(theme.positive_bg()),
        Tone::Red => Some(theme.negative_bg()),
        Tone::Grey => None,
    }
}

/// `.bcr > span`: a caption over a value; the caption never wraps (the
/// artifact moves a whole column to the next line instead).
fn pair<'a, M: 'a>(theme: Theme, label: &'static str, value: String, width: Length) -> Element<'a, M> {
    column![
        text(label.to_uppercase()).size(typography::caption()).color(theme.neutral_front()).wrapping(iced::widget::text::Wrapping::None),
        text(value).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()),
    ]
    .spacing(spacing::SPACE_2)
    .width(width)
    .into()
}

pub fn view<'a, M: Clone + 'a>(c: Card<M>) -> Element<'a, M> {
    let theme = c.theme;
    let tone = c.tone;
    // `.bcup` / `.bcdn`: the status colour at 75 % over the text colour.
    let net_color = if c.negative {
        theme.mix(theme.negative_bg(), theme.text_primary(), BAR_MIX)
    } else {
        theme.mix(theme.positive_bg(), theme.text_primary(), BAR_MIX)
    };
    let debit_color = theme.mix(theme.negative_bg(), theme.text_primary(), BAR_MIX);
    let credit_color = theme.mix(theme.positive_bg(), theme.text_primary(), BAR_MIX);
    let top = row![
        column![
            row![
                checkbox_style::inline_box(
                    theme,
                    if c.checked { checkbox_style::CheckState::Checked } else { checkbox_style::CheckState::Unchecked },
                    (c.on_check)(!c.checked),
                ),
                labels::muted(theme, "Net Balance", typography::caption()),
            ]
            .spacing(spacing::SPACE_6)
            .align_y(Alignment::Center),
            text(c.net).size(typography::figure()).font(fonts::BOLD).color(net_color),
        ]
        .spacing(spacing::SPACE_4),
        Space::with_width(Length::Fill),
        column![
            labels::muted(theme, "Debit", typography::caption()),
            text(c.debit).size(typography::label()).font(fonts::BOLD).color(debit_color),
            labels::muted(theme, "Credit", typography::caption()),
            text(c.credit).size(typography::label()).font(fonts::BOLD).color(credit_color),
        ]
        .align_x(Alignment::End),
    ];
    // `.tgl`: 40 x 22, a 1 px border, a 16 px knob 2 px in; on, the knob is
    // white and the track is `--suc` at 70 % over the card.
    let switch = container(
        container(Space::with_width(Length::Fixed(KNOB)))
            .height(Length::Fixed(KNOB))
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                background: Some(Background::Color(if c.active { iced::Color::WHITE } else { theme.neutral_front() })),
                border: iced::Border { radius: states::RADIUS_PILL.into(), ..iced::Border::default() },
                ..Default::default()
            }),
    )
    .padding(spacing::SPACE_1)
    .width(Length::Fixed(SWITCH_WIDTH))
    .align_x(if c.active { iced::alignment::Horizontal::Right } else { iced::alignment::Horizontal::Left })
    .style(move |_: &iced::Theme| iced::widget::container::Style {
        background: Some(Background::Color(if c.active {
            theme.mix(theme.positive_bg(), theme.surface(), 0.7)
        } else {
            theme.neutral_bg()
        })),
        border: iced::Border {
            color: if c.active { theme.positive_bg() } else { theme.neutral_border() },
            width: 1.0,
            radius: states::RADIUS_PILL.into(),
        },
        ..Default::default()
    });
    let number = container(
        row![
            text(c.number).size(typography::label()).color(theme.text_primary()),
            Space::with_width(Length::Fill),
            button(switch).padding(0).style(crate::frontend::components::button::bare(theme)).on_press(c.on_toggle),
        ]
        .align_y(Alignment::Center),
    )
    .padding(iced::Padding {
        top: spacing::SPACE_6,
        right: spacing::SPACE_8,
        bottom: spacing::SPACE_6,
        left: spacing::SPACE_14,
    })
    .style(move |_: &iced::Theme| iced::widget::container::Style {
        background: Some(Background::Color(theme.text_primary().scale_alpha(0.10))),
        border: iced::Border { radius: states::RADIUS_PILL.into(), ..iced::Border::default() },
        ..Default::default()
    });
    let body = column![
        top,
        row![
            pair(theme, "Company", c.company, Length::FillPortion(2)),
            pair(theme, "Account holder", c.holder, Length::FillPortion(2)),
            pair(theme, "Opened", c.since, Length::Shrink),
        ].spacing(spacing::SPACE_12),
        number,
    ]
    .spacing(spacing::SPACE_10);
    button(body)
        .padding([spacing::SPACE_16, spacing::SPACE_20])
        .width(Length::Fixed(WIDTH))
        .height(Length::Shrink)
        .style(move |_: &iced::Theme, _| {
            // `.bcG`: 22 % of the tone over the card, its border 45 % over `--bd`.
            let (background, border_color) = match tone_color(theme, tone) {
                Some(color) => (theme.mix(color, theme.surface(), TINT), theme.mix(color, theme.neutral_border(), BORDER_MIX)),
                None => (theme.neutral_bg(), theme.neutral_border()),
            };
            let mut border = borders::card(theme, states::RADIUS_LG);
            border.color = border_color;
            iced::widget::button::Style {
                background: Some(Background::Color(background)),
                text_color: theme.text_primary(),
                border: iced::Border { radius: states::RADIUS_XL_CARD.into(), ..border },
                ..Default::default()
            }
        })
        .on_press(c.on_open)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug)]
    struct Msg;

    #[test]
    fn a_card_builds_in_every_tone_and_theme() {
        for theme in [Theme::Light, Theme::Dark] {
            for (tone, active, negative) in [(Tone::Green, true, false), (Tone::Red, true, true), (Tone::Grey, false, false)] {
                let _: Element<'_, Msg> = view(Card {
                    theme,
                    tone,
                    net: "158,620.00".into(),
                    negative,
                    debit: "200,620.00".into(),
                    credit: "42,000.00".into(),
                    company: "Meezan Bank".into(),
                    holder: "Bank – Main".into(),
                    since: "01/20".into(),
                    number: "0101 **** **** 8-01".into(),
                    active,
                    checked: false,
                    on_open: Msg,
                    on_check: Box::new(|_| Msg),
                    on_toggle: Msg,
                });
            }
        }
    }
}
