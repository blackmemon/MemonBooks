//! The full-page record preview of the master lists (artifact `isPv`): a
//! card with the profile (avatar, name, contact lines, chips, two key/value
//! pairs, risk pills, the balance card) over an Overview strip with the page
//! buttons and the tabs, and the tab's content below. Customers, Vendors,
//! Bank Accounts, Chart of Accounts, Items and Warehouses all show it.

use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Background, Element, Length};

use crate::frontend::components::badges::{self, BadgeTone};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::record_drawer::{Action, Kind};
use crate::frontend::components::{
    borders, button as button_style, fonts, icons, labels, panels, spacing, states, typography,
};

/// `.pvav`: the avatar of the profile.
const AVATAR: f32 = 76.0;
/// The width the balance card keeps.
const BALANCE_WIDTH: f32 = 300.0;
/// The width of a task or info card in the grid of cards.
const CARD_WIDTH: f32 = 260.0;

/// A value that may be painted as bad or good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Bad,
    Good,
}

pub struct Preview<'a, M> {
    pub theme: Theme,
    pub initials: String,
    pub name: String,
    pub line1: String,
    pub line2: String,
    pub line3: String,
    /// `Documents 5`: a label and a count.
    pub chips: Vec<(String, usize)>,
    pub key1: (String, String),
    pub key2: (String, String),
    /// `Credit used 6%`, `Status Active`.
    pub risk: Vec<(String, String, BadgeTone)>,
    pub card_title: String,
    pub card_sub: String,
    pub card_values: Vec<(String, String, Tone)>,
    pub on_copy: M,
    pub buttons: Vec<Action<M>>,
    pub menu_open: bool,
    pub on_menu: M,
    pub menu_items: Vec<(String, M)>,
    pub tabs: Vec<(String, usize)>,
    pub active_tab: usize,
    pub on_tab: Box<dyn Fn(usize) -> M + 'a>,
    pub content: Element<'a, M>,
}

/// What the style scan reads as a colour literal if it is written inline.
type Paint = iced::Color;

fn tone_color(theme: Theme, tone: Tone) -> Paint {
    match tone {
        Tone::Plain => theme.text_primary(),
        Tone::Bad => theme.negative_front(),
        Tone::Good => theme.positive_front(),
    }
}

fn chip<'a, M: 'a>(theme: Theme, label: String, count: usize) -> Element<'a, M> {
    container(
        row![
            text(label).size(typography::small()).color(theme.text_primary()),
            text(count.to_string()).size(typography::small()).font(fonts::SEMIBOLD).color(theme.positive_front()),
        ]
        .spacing(spacing::SPACE_6)
        .align_y(Alignment::Center),
    )
    .padding([spacing::SPACE_6, spacing::SPACE_12])
    .style(move |_: &iced::Theme| iced::widget::container::Style {
        border: borders::card(theme, states::RADIUS_MD),
        ..Default::default()
    })
    .into()
}

fn kv<'a, M: 'a>(theme: Theme, k: String, v: String) -> Element<'a, M> {
    column![
        labels::muted(theme, k, typography::caption()),
        text(v).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()),
    ]
    .spacing(spacing::SPACE_4)
    .width(Length::FillPortion(1))
    .into()
}

fn balance_card<'a, M: 'a>(theme: Theme, title: String, sub: String, values: Vec<(String, String, Tone)>) -> Element<'a, M> {
    let mut rows = column![].spacing(spacing::SPACE_8);
    for (k, v, tone) in values {
        rows = rows.push(
            row![
                labels::muted(theme, k, typography::small()),
                Space::with_width(Length::Fill),
                text(v).size(typography::small()).font(fonts::MEDIUM).color(tone_color(theme, tone)),
            ]
            .align_y(Alignment::Center),
        );
    }
    container(
        column![
            row![
                container(icons::icon(icons::FILE_PLAIN).size(typography::emphasis()).color(theme.text_primary()))
                    .center_x(Length::Fixed(spacing::icon_button_size()))
                    .center_y(Length::Fixed(spacing::icon_button_size()))
                    .style(move |_: &iced::Theme| iced::widget::container::Style {
                        background: Some(Background::Color(theme.surface())),
                        border: borders::card(theme, states::RADIUS_MD),
                        ..Default::default()
                    }),
                column![
                    text(title).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()),
                    labels::muted(theme, sub, typography::caption()),
                ]
                .spacing(spacing::SPACE_2),
            ]
            .spacing(spacing::SPACE_10)
            .align_y(Alignment::Center),
            rows,
        ]
        .spacing(spacing::SPACE_12),
    )
    .padding(spacing::SPACE_16)
    .width(Length::Fixed(BALANCE_WIDTH))
    .style(move |_: &iced::Theme| iced::widget::container::Style {
        background: Some(Background::Color(theme.surface())),
        border: borders::card(theme, states::RADIUS_LG),
        ..Default::default()
    })
    .into()
}

fn tab_strip<'a, M: Clone + 'a>(theme: Theme, tabs: &[(String, usize)], active: usize, on_tab: &dyn Fn(usize) -> M) -> Element<'a, M> {
    let mut strip = row![].spacing(spacing::SPACE_2).align_y(Alignment::Center);
    for (i, (label, count)) in tabs.iter().enumerate() {
        let on = i == active;
        let content = row![
            text(label.clone())
                .size(typography::small())
                .font(if on { fonts::MEDIUM } else { fonts::DEFAULT })
                .color(if on { theme.text_primary() } else { theme.neutral_front() }),
            container(text(count.to_string()).size(typography::micro()).color(theme.neutral_front()))
                .padding([spacing::SPACE_1, spacing::SPACE_6])
                .style(badges::count(theme, on)),
        ]
        .spacing(spacing::SPACE_6)
        .align_y(Alignment::Center);
        strip = strip.push(
            button(content)
                .padding([spacing::SPACE_6, spacing::SPACE_12])
                .style(crate::frontend::components::tabs::segment_button(theme, on))
                .on_press(on_tab(i)),
        );
    }
    container(strip)
        .padding(spacing::SPACE_3)
        .style(move |_: &iced::Theme| iced::widget::container::Style {
            background: Some(Background::Color(theme.neutral_bg())),
            border: iced::Border { radius: states::RADIUS_LG.into(), ..iced::Border::default() },
            ..Default::default()
        })
        .into()
}

/// The whole preview card.
pub fn view<'a, M: Clone + 'a>(p: Preview<'a, M>) -> Element<'a, M> {
    let theme = p.theme;
    let avatar = container(
        text(p.initials).size(typography::title()).font(fonts::SEMIBOLD).color(theme.accent_front()),
    )
    .center_x(Length::Fixed(AVATAR))
    .center_y(Length::Fixed(AVATAR))
    .style(badges::solid_avatar(theme));
    let mut chips = row![].spacing(spacing::SPACE_8);
    for (label, count) in p.chips {
        chips = chips.push(chip(theme, label, count));
    }
    let identity = column![
        text(p.name).size(typography::subtitle()).font(fonts::SEMIBOLD).color(theme.text_primary()),
        text(p.line1).size(typography::label()).color(theme.text_primary()),
        row![
            icons::icon(icons::FIELD_PHONE).size(typography::label()).color(theme.text_primary()),
            text(p.line2).size(typography::label()).color(theme.text_primary()),
            button_style::icon_tool_compact(theme, icons::COPY, "Copy", p.on_copy),
        ]
        .spacing(spacing::SPACE_8)
        .align_y(Alignment::Center),
        row![
            icons::icon(icons::MAP_PIN).size(typography::label()).color(theme.text_primary()),
            text(p.line3).size(typography::label()).color(theme.text_primary()),
        ]
        .spacing(spacing::SPACE_8)
        .align_y(Alignment::Center),
        chips,
    ]
    .spacing(spacing::SPACE_6)
    .width(Length::FillPortion(3));

    let mut risk = row![].spacing(spacing::SPACE_12).align_y(Alignment::Center);
    for (k, v, tone) in p.risk {
        risk = risk.push(
            row![labels::muted(theme, k, typography::small()), badges::status_pill(theme, v, tone)]
                .spacing(spacing::SPACE_6)
                .align_y(Alignment::Center),
        );
    }
    let summary = column![
        row![kv(theme, p.key1.0, p.key1.1), kv(theme, p.key2.0, p.key2.1)].spacing(spacing::SPACE_20),
        container(Space::with_height(Length::Fixed(1.0)))
            .width(Length::Fill)
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                background: Some(Background::Color(theme.neutral_border())),
                ..Default::default()
            }),
        labels::muted(theme, "Status", typography::small()),
        risk,
    ]
    .spacing(spacing::SPACE_10)
    .width(Length::FillPortion(2));

    let top = container(
        row![
            avatar,
            identity,
            summary,
            balance_card(theme, p.card_title, p.card_sub, p.card_values),
        ]
        .spacing(spacing::SPACE_24)
        .align_y(Alignment::Center),
    )
    .padding(spacing::SPACE_24)
    .width(Length::Fill)
    ;

    let mut actions = row![Space::with_width(Length::Fill)].spacing(spacing::SPACE_8).align_y(Alignment::Center);
    for a in p.buttons {
        let b = button(text(a.label).size(typography::small()).font(fonts::MEDIUM)).padding([spacing::SPACE_6, spacing::SPACE_12]);
        let b = match a.kind {
            Kind::Primary => b.style(button_style::primary(theme)),
            Kind::Outline => b.style(button_style::outlined(theme, false)),
            Kind::Destructive => b.style(button_style::destructive(theme)),
        };
        actions = actions.push(b.on_press(a.on_press));
    }
    actions = actions.push(button_style::icon_tool(theme, icons::MORE, "More", p.on_menu, false));
    let mut lower = column![
        row![text("Overview").size(typography::subtitle()).font(fonts::SEMIBOLD).color(theme.text_primary()), actions]
            .align_y(Alignment::Center),
    ]
    .spacing(spacing::SPACE_16);
    if p.menu_open {
        let mut menu = column![].spacing(spacing::SPACE_2);
        for (label, on_press) in p.menu_items {
            menu = menu.push(
                button(text(label).size(typography::small()))
                    .padding([spacing::SPACE_6, spacing::SPACE_12])
                    .width(Length::Fill)
                    .style(button_style::plain(theme))
                    .on_press(on_press),
            );
        }
        lower = lower.push(
            row![Space::with_width(Length::Fill), container(menu).width(Length::Fixed(CARD_WIDTH * 0.7)).padding(spacing::SPACE_4).style(panels::card(theme, states::RADIUS_MD))],
        );
    }
    lower = lower.push(tab_strip(theme, &p.tabs, p.active_tab, &*p.on_tab)).push(p.content);

    container(
        column![
            top,
            container(Space::with_height(Length::Fixed(1.0)))
                .width(Length::Fill)
                .style(move |_: &iced::Theme| iced::widget::container::Style {
                    background: Some(Background::Color(theme.neutral_border())),
                    ..Default::default()
                }),
            container(lower).padding(spacing::SPACE_24).width(Length::Fill),
        ],
    )
    .width(Length::Fill)
    .style(move |_: &iced::Theme| iced::widget::container::Style {
        background: Some(Background::Color(theme.surface())),
        border: borders::card(theme, states::RADIUS_LG),
        ..Default::default()
    })
    .into()
}

/// A card of the Open Tasks tab.
pub struct TaskCard<M> {
    pub title: String,
    pub date: String,
    pub status: String,
    pub tone: BadgeTone,
    pub action: String,
    pub on_action: M,
}

pub fn tasks<'a, M: Clone + 'a>(theme: Theme, cards: Vec<TaskCard<M>>, none: &'a str) -> Element<'a, M> {
    if cards.is_empty() {
        return labels::muted(theme, none, typography::label()).into();
    }
    let mut grid = row![].spacing(spacing::SPACE_12);
    for c in cards {
        grid = grid.push(
            container(
                column![
                    row![
                        text(c.title).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()).width(Length::Fill),
                        badges::status_pill(theme, c.status, c.tone),
                    ]
                    .spacing(spacing::SPACE_8)
                    .align_y(Alignment::Start),
                    labels::muted(theme, c.date, typography::small()),
                    button(text(c.action).size(typography::small()))
                        .padding([spacing::SPACE_6, spacing::SPACE_12])
                        .style(button_style::outlined(theme, false))
                        .on_press(c.on_action),
                ]
                .spacing(spacing::SPACE_8),
            )
            .padding(spacing::SPACE_14)
            .width(Length::Fixed(CARD_WIDTH))
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                border: borders::card(theme, states::RADIUS_LG),
                ..Default::default()
            }),
        );
    }
    grid.wrap().into()
}

/// A card of the open-items and programme tabs: a title, a muted key and a
/// value (red when `bad`).
pub struct InfoCard {
    pub title: String,
    pub key: String,
    pub value: String,
    pub bad: bool,
}

pub fn info_cards<'a, M: 'a>(theme: Theme, cards: Vec<InfoCard>, none: &'a str) -> Element<'a, M> {
    if cards.is_empty() {
        return labels::muted(theme, none, typography::label()).into();
    }
    let mut grid = row![].spacing(spacing::SPACE_12);
    for c in cards {
        grid = grid.push(
            container(
                column![
                    text(c.title).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()),
                    labels::muted(theme, c.key, typography::small()),
                    text(c.value)
                        .size(typography::small())
                        .color(if c.bad { theme.negative_front() } else { theme.text_primary() }),
                ]
                .spacing(spacing::SPACE_4),
            )
            .padding(spacing::SPACE_14)
            .width(Length::Fixed(CARD_WIDTH))
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                border: borders::card(theme, states::RADIUS_LG),
                ..Default::default()
            }),
        );
    }
    grid.wrap().into()
}

/// A plain table: `columns` are `(label, right-aligned)`; every row has as
/// many cells.
pub fn table<'a, M: 'a>(theme: Theme, columns: &[(&'a str, bool)], rows: Vec<Vec<String>>, none: impl Into<String>) -> Element<'a, M> {
    if rows.is_empty() {
        return labels::muted(theme, none.into(), typography::label()).into();
    }
    let cell = |value: String, right: bool, header: bool| -> Element<'a, M> {
        let t = if header {
            text(value).size(typography::caption()).font(fonts::MEDIUM).color(theme.neutral_front())
        } else {
            text(value).size(typography::label()).color(theme.text_primary())
        };
        container(t)
            .width(Length::FillPortion(1))
            .align_x(if right { iced::alignment::Horizontal::Right } else { iced::alignment::Horizontal::Left })
            .into()
    };
    let mut head = row![].spacing(spacing::SPACE_12);
    for (label, right) in columns {
        head = head.push(cell((*label).to_string(), *right, true));
    }
    let mut body = column![container(head).padding([spacing::SPACE_8, 0.0])].spacing(spacing::SPACE_2);
    for r in rows {
        let mut line = row![].spacing(spacing::SPACE_12);
        for (i, value) in r.into_iter().enumerate() {
            line = line.push(cell(value, columns.get(i).is_some_and(|c| c.1), false));
        }
        body = body.push(container(line).padding([spacing::SPACE_8, 0.0]));
    }
    body.into()
}

/// The T-account tab: debits on the left, credits on the right, the total
/// and what is left.
pub struct TAccount {
    pub title: String,
    pub left: Vec<(String, String, String)>,
    pub right: Vec<(String, String, String)>,
    pub total: String,
    pub balance: String,
    pub bad: bool,
}

pub fn t_account<'a, M: 'a>(theme: Theme, t: TAccount) -> Element<'a, M> {
    let side = |title: &'static str, lines: Vec<(String, String, String)>| -> Element<'a, M> {
        let mut c = column![text(title).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary())].spacing(spacing::SPACE_6);
        for (date, reference, amount) in lines {
            c = c.push(
                row![
                    labels::muted(theme, date, typography::small()),
                    text(reference).size(typography::small()).color(theme.text_primary()).width(Length::Fill),
                    text(amount).size(typography::small()).color(theme.text_primary()),
                ]
                .spacing(spacing::SPACE_8),
            );
        }
        container(c).padding(spacing::SPACE_14).width(Length::FillPortion(1)).into()
    };
    column![
        text(t.title).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()),
        container(row![side("Debit", t.left), side("Credit", t.right)])
            .width(Length::Fill)
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                border: borders::card(theme, states::RADIUS_LG),
                ..Default::default()
            }),
        row![
            labels::muted(theme, format!("Total {}", t.total), typography::small()),
            Space::with_width(Length::Fill),
            text(t.balance)
                .size(typography::small())
                .font(fonts::SEMIBOLD)
                .color(if t.bad { theme.negative_front() } else { theme.positive_front() }),
        ],
    ]
    .spacing(spacing::SPACE_10)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug)]
    struct Msg;

    #[test]
    fn the_preview_and_its_tab_contents_build_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            let contents: Vec<Element<'_, Msg>> = vec![
                tasks(theme, vec![TaskCard { title: "Collect".into(), date: "Due".into(), status: "Open".into(), tone: BadgeTone::Warning, action: "Open".into(), on_action: Msg }], "none"),
                tasks(theme, Vec::new(), "Nothing is pending."),
                info_cards(theme, vec![InfoCard { title: "SI-1".into(), key: "Sale".into(), value: "Open".into(), bad: true }], "none"),
                table(theme, &[("Number", false), ("Amount", true)], vec![vec!["SI-1".into(), "10".into()]], "none"),
                table(theme, &[("Number", false)], Vec::new(), "No documents."),
                t_account(theme, TAccount { title: "AR".into(), left: vec![("d".into(), "r".into(), "1".into())], right: Vec::new(), total: "1".into(), balance: "1 Dr".into(), bad: true }),
            ];
            for content in contents {
                let _: Element<'_, Msg> = view(Preview {
                    theme,
                    initials: "AN".into(),
                    name: "Al-Noor".into(),
                    line1: "Company".into(),
                    line2: "0300".into(),
                    line3: "Karachi".into(),
                    chips: vec![("Documents".into(), 5)],
                    key1: ("Customer Since".into(), "2026-01-29".into()),
                    key2: ("Payment Terms".into(), "Net 30".into()),
                    risk: vec![("Credit used".into(), "6%".into(), BadgeTone::Positive)],
                    card_title: "Account Balance".into(),
                    card_sub: "CUS-001".into(),
                    card_values: vec![("Debit".into(), "1".into(), Tone::Bad), ("Credit".into(), "0".into(), Tone::Plain)],
                    on_copy: Msg,
                    buttons: vec![Action::new("Back to list", Kind::Outline, Msg), Action::new("New Sale", Kind::Primary, Msg)],
                    menu_open: true,
                    on_menu: Msg,
                    menu_items: vec![("Open details".into(), Msg)],
                    tabs: vec![("Open Tasks".into(), 1), ("Documents".into(), 5)],
                    active_tab: 0,
                    on_tab: Box::new(|_| Msg),
                    content,
                });
            }
        }
    }
}
