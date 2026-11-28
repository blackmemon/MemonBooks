//! The picture cards of the Item Categories and Stores pages (artifact
//! `.cgc` category card, `.scard` store card, `.spanel` store panel): a
//! tinted tile with an icon, the name and a line or two of detail. The
//! tint cycles through five tones (`.tA .tL .tE .tR .tX`).

use iced::widget::{button, column, container, row, stack, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Length};

use crate::frontend::components::badges::{self, BadgeTone};
use crate::frontend::components::checkbox as checkbox_style;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{borders, button as button_style, fonts, icons, spacing, states, typography};

/// `.tA`: how strongly a tone tints the tile (`color-mix(... 24%, var(--card))`).
const TINT: f32 = 0.24;
/// `.cgi`: the tile of a category card.
const CATEGORY_TILE_HEIGHT: f32 = 120.0;
/// `.simg`: the tile of a store card.
const STORE_TILE_HEIGHT: f32 = 96.0;
/// `.sth`: the thumbnail in the store panel.
const THUMB: f32 = 70.0;
/// `.scard`: a store card is this wide.
pub const STORE_WIDTH: f32 = 184.0;
/// `.cggrid`: a category card is at least this wide.
pub const CATEGORY_MIN_WIDTH: f32 = 200.0;
/// `.cgplus`: the round add button.
const PLUS: f32 = 36.0;
/// `.cghrt`: the favourite button.
const HEART: f32 = 28.0;
/// `.spanel`: the panel's widest.
const PANEL_WIDTH: f32 = 600.0;
/// `.cgim .ic` / `.simg .ic` / `.sth .ic`.
const CATEGORY_ICON: f32 = 44.0;
const STORE_ICON: f32 = 36.0;
const THUMB_ICON: f32 = 28.0;
/// `opacity: .8` on the tile icons.
const ICON_ALPHA: f32 = 0.8;
/// `.scard.on`: the primary at 30 % over `--mut`.
const SELECTED_MIX: f32 = 0.30;

/// What the style scan reads as a colour literal if it is written inline.
type Paint = Color;

/// `--c3`, `--war`, `--c5`, `--suc`, `--des` at 24 % over the card, by index.
pub fn tone(theme: Theme, index: usize) -> Paint {
    let base = match index % 5 {
        0 => theme.series(2),
        1 => theme.warning_bg(),
        2 => theme.series(4),
        3 => theme.positive_bg(),
        _ => theme.negative_bg(),
    };
    theme.mix(base, theme.surface(), TINT)
}

fn tile<'a, M: 'a>(theme: Theme, index: usize, glyph: &'static str, height: Length, width: Length, size: f32, radius: f32) -> Element<'a, M> {
    container(icons::icon(glyph).size(size).color(theme.text_primary().scale_alpha(ICON_ALPHA)))
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .width(width)
        .height(height)
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(tone(theme, index))),
            border: borders::card(theme, radius),
            ..Default::default()
        })
        .into()
}

fn check<'a, M: Clone + 'a>(theme: Theme, checked: bool, on_check: &dyn Fn(bool) -> M) -> Element<'a, M> {
    checkbox_style::select_box(
        theme,
        if checked { checkbox_style::CheckState::Checked } else { checkbox_style::CheckState::Unchecked },
        on_check(!checked),
    )
}

/// The corner box over a tile (`.cgck`, `.scck`): 6 px in from the top left.
fn corner<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    container(content).padding(spacing::SPACE_6).into()
}

/// `.cgplus`: the primary colour in a circle.
fn round_primary(theme: Theme) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let fill = if matches!(status, button::Status::Hovered | button::Status::Pressed) { theme.primary_hover() } else { theme.primary() };
        button::Style {
            background: Some(Background::Color(fill)),
            text_color: theme.primary_ink(),
            border: Border { radius: states::RADIUS_PILL.into(), ..Border::default() },
            ..Default::default()
        }
    }
}

/// `.cghrt`: no fill until hovered, then `--mut`.
fn round_quiet(theme: Theme) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed).then(|| Background::Color(theme.neutral_bg())),
        text_color: theme.neutral_front(),
        border: Border { radius: states::RADIUS_PILL.into(), ..Border::default() },
        ..Default::default()
    }
}

pub struct CategoryCard<M> {
    pub theme: Theme,
    pub width: f32,
    pub tone: usize,
    /// The stock value, in the green line over the name.
    pub value: String,
    pub name: String,
    pub code: String,
    /// The status badge when the category is not active.
    pub inactive: Option<String>,
    /// "4 items · 290 in stock".
    pub meta: String,
    pub favourite: bool,
    pub checked: bool,
    pub on_open: M,
    pub on_check: Box<dyn Fn(bool) -> M>,
    pub on_add: M,
    pub on_favourite: M,
}

pub fn category<'a, M: Clone + 'a>(c: CategoryCard<M>) -> Element<'a, M> {
    let theme = c.theme;
    let thumb = button(tile(theme, c.tone, icons::FOLDER, Length::Fill, Length::Fill, CATEGORY_ICON, states::RADIUS_BOX * 3.0))
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fixed(CATEGORY_TILE_HEIGHT))
        .style(button_style::bare(theme))
        .on_press(c.on_open.clone());
    let plus = button(
        container(icons::icon(icons::ADD).size(typography::subtitle()).color(theme.primary_ink()))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .padding(0)
    .width(Length::Fixed(PLUS))
    .height(Length::Fixed(PLUS))
    .style(round_primary(theme))
    .on_press(c.on_add);
    let tile_stack = stack![
        thumb,
        corner(check(theme, c.checked, c.on_check.as_ref())),
        container(plus).width(Length::Fill).height(Length::Fill).align_x(iced::alignment::Horizontal::Right).align_y(iced::alignment::Vertical::Bottom),
    ]
    .width(Length::Fill)
    .height(Length::Fixed(CATEGORY_TILE_HEIGHT));
    let value_color = theme.mix(theme.positive_bg(), theme.text_primary(), 0.75);
    let mut sub = row![text(c.code).size(typography::caption()).color(theme.neutral_front())].spacing(spacing::SPACE_6).align_y(Alignment::Center);
    if let Some(label) = c.inactive {
        sub = sub.push(badges::status_pill(theme, label, BadgeTone::Neutral));
    }
    let heart_color = if c.favourite { theme.negative_front() } else { theme.neutral_front() };
    let heart = button(
        container(icons::icon(icons::HEART).size(typography::emphasis()).color(heart_color)).center_x(Length::Fill).center_y(Length::Fill),
    )
    .padding(0)
    .width(Length::Fixed(HEART))
    .height(Length::Fixed(HEART))
    .style(round_quiet(theme))
    .on_press(c.on_favourite);
    let body = column![
        tile_stack,
        Space::with_height(Length::Fixed(spacing::SPACE_4)),
        text(c.value).size(typography::subtitle()).font(fonts::BOLD).color(value_color),
        button(text(c.name).size(typography::emphasis()).font(fonts::SEMIBOLD).color(theme.text_primary()))
            .padding(0)
            .style(button_style::bare(theme))
            .on_press(c.on_open),
        sub,
        row![text(c.meta).size(typography::caption()).color(theme.neutral_front()), Space::with_width(Length::Fill), heart]
            .align_y(Alignment::Center)
            .padding(iced::Padding { top: spacing::SPACE_8 - spacing::SPACE_4, ..Default::default() }),
    ]
    .spacing(spacing::SPACE_2);
    container(body)
        .padding(iced::Padding { top: spacing::SPACE_12, right: spacing::SPACE_14, bottom: spacing::SPACE_14, left: spacing::SPACE_14 })
        .width(Length::Fixed(c.width))
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(theme.surface())),
            border: borders::card(theme, states::RADIUS_LG),
            ..Default::default()
        })
        .into()
}

pub struct StoreCard<M> {
    pub theme: Theme,
    pub tone: usize,
    pub name: String,
    pub city: String,
    pub inactive: Option<String>,
    /// The card whose panel is open (`.scard.on`).
    pub selected: bool,
    pub checked: bool,
    pub on_pick: M,
    pub on_check: Box<dyn Fn(bool) -> M>,
}

pub fn store<'a, M: Clone + 'a>(c: StoreCard<M>) -> Element<'a, M> {
    let theme = c.theme;
    let mut sub = row![text(c.city).size(typography::caption()).color(theme.neutral_front())]
        .spacing(spacing::SPACE_6)
        .align_y(Alignment::Center);
    if let Some(label) = c.inactive {
        sub = sub.push(badges::status_pill(theme, label, BadgeTone::Neutral));
    }
    let body = column![
        tile(theme, c.tone, icons::SHOPPING_BAG, Length::Fixed(STORE_TILE_HEIGHT), Length::Fill, STORE_ICON, states::RADIUS_BOX * 2.5),
        text(c.name).size(typography::emphasis()).font(fonts::BOLD).color(theme.text_primary()),
        sub,
    ]
    .spacing(spacing::SPACE_8);
    let selected = c.selected;
    let card = button(body)
        .padding(spacing::SPACE_10)
        .width(Length::Fixed(STORE_WIDTH))
        .height(Length::Shrink)
        .style(move |_: &iced::Theme, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let background = if selected { theme.mix(theme.primary(), theme.neutral_bg(), SELECTED_MIX) } else { theme.neutral_bg() };
            let mut border = borders::card(theme, states::RADIUS_LG);
            if selected {
                border.color = theme.text_primary();
            } else if hover {
                border.color = theme.neutral_front();
            }
            button::Style { background: Some(Background::Color(background)), text_color: theme.text_primary(), border, ..Default::default() }
        })
        .on_press(c.on_pick);
    stack![card, corner(check(theme, c.checked, c.on_check.as_ref()))]
        .width(Length::Fixed(STORE_WIDTH))
        .into()
}

pub struct StorePanel<M> {
    pub theme: Theme,
    pub tone: usize,
    pub name: String,
    pub stats: Vec<(String, String)>,
    pub on_close: M,
    pub on_details: M,
    pub on_edit: M,
}

pub fn store_panel<'a, M: Clone + 'a>(p: StorePanel<M>) -> Element<'a, M> {
    let theme = p.theme;
    let close = button(text(icons::TIMES).size(typography::emphasis()).color(theme.text_primary()))
        .padding([spacing::SPACE_4, spacing::SPACE_10])
        .style(button_style::outlined(theme, false))
        .on_press(p.on_close);
    let header = row![text(p.name).size(typography::subtitle()).font(fonts::BOLD).color(theme.text_primary()), Space::with_width(Length::Fill), close]
        .align_y(Alignment::Center);
    let thumb = tile(theme, p.tone, icons::SHOPPING_BAG, Length::Fixed(THUMB), Length::Fixed(THUMB), THUMB_ICON, states::RADIUS_BOX * 3.0);
    let stat = |(key, value): &(String, String)| -> Element<'a, M> {
        row![
            text(format!("{key}:")).size(typography::label()).font(fonts::BOLD).color(theme.text_primary()),
            text(value.clone()).size(typography::label()).color(theme.text_primary()),
        ]
        .spacing(spacing::SPACE_4)
        .width(Length::FillPortion(1))
        .into()
    };
    let mut grid = column![].spacing(spacing::SPACE_12);
    for pair in p.stats.chunks(2) {
        let mut line = row![].spacing(spacing::SPACE_20);
        for s in pair {
            line = line.push(stat(s));
        }
        if pair.len() == 1 {
            line = line.push(Space::with_width(Length::FillPortion(1)));
        }
        grid = grid.push(line);
    }
    let buttons = row![
        button(text("View details").size(typography::label()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_14])
            .style(button_style::outlined(theme, false))
            .on_press(p.on_details),
        button(text("Edit").size(typography::label()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_14])
            .style(button_style::outlined(theme, false))
            .on_press(p.on_edit),
    ]
    .spacing(spacing::SPACE_8);
    container(column![header, thumb, grid, buttons].spacing(spacing::SPACE_16))
        .padding([spacing::SPACE_20, spacing::SPACE_24])
        .max_width(PANEL_WIDTH)
        .width(Length::Fill)
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(theme.surface())),
            border: Border { ..borders::card(theme, states::RADIUS_LG) },
            ..Default::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug)]
    struct Msg;

    #[test]
    fn every_card_builds_in_both_themes_and_every_tone() {
        for theme in [Theme::Light, Theme::Dark] {
            for index in 0..6 {
                let _: Element<'_, Msg> = category(CategoryCard {
                    theme,
                    width: 205.0,
                    tone: index,
                    value: "Rs 728,200.00".into(),
                    name: "Bedsheets".into(),
                    code: "CAT-01".into(),
                    inactive: (index % 2 == 0).then(|| "Inactive".to_string()),
                    meta: "4 items · 290 in stock".into(),
                    favourite: index % 2 == 1,
                    checked: index % 3 == 0,
                    on_open: Msg,
                    on_check: Box::new(|_| Msg),
                    on_add: Msg,
                    on_favourite: Msg,
                });
                let _: Element<'_, Msg> = store(StoreCard {
                    theme,
                    tone: index,
                    name: "Clifton Outlet".into(),
                    city: "Clifton, Karachi".into(),
                    inactive: None,
                    selected: index % 2 == 0,
                    checked: false,
                    on_pick: Msg,
                    on_check: Box::new(|_| Msg),
                });
            }
            let _: Element<'_, Msg> = store_panel(StorePanel {
                theme,
                tone: 0,
                name: "Clifton Outlet".into(),
                stats: vec![("Manager".into(), "Sana".into()), ("Phone".into(), "0333".into()), ("City".into(), "Karachi".into())],
                on_close: Msg,
                on_details: Msg,
                on_edit: Msg,
            });
        }
    }
}
