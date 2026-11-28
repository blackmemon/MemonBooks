//! The Point of Sale counter of the artifact (`.pxg` and friends, the
//! "POS larger size" overrides): a product card with a tinted picture and a
//! stock badge, the "Detail Transaction" panel with its cart lines, promo and
//! payment boxes, summary and Continue button.

use iced::widget::button::Status;
use iced::widget::{button, column, container, row, stack, text, Space};
use iced::{Alignment, Background, Border, Element, Length, Padding, Theme as IcedTheme};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::tile_card;
use crate::frontend::components::{borders, fonts, icons, labels, spacing, states, typography};

/// `.pxcards`: a card is at least this wide, with `.pxcards` gap 20.
pub const CARD_MIN_WIDTH: f32 = 250.0;
pub const CARD_GAP: f32 = spacing::SPACE_20;
/// `.pxr`: the transaction panel's width.
pub const PANEL_WIDTH: f32 = 460.0;
/// Gap between the products and the panel (`.pxg`).
pub const COLUMN_GAP: f32 = spacing::SPACE_24;
/// `.pximg`, `.pxth`, `.pxqb`, `.pxsb`, `.pxadd`, `.pxpill` heights.
const IMAGE_HEIGHT: f32 = 170.0;
const THUMB: f32 = 76.0;
const QTY_BUTTON: f32 = 40.0;
const ROUND_BUTTON: f32 = 48.0;
const ADD_HEIGHT: f32 = 48.0;
const RESET_HEIGHT: f32 = 44.0;
const CHANGE_HEIGHT: f32 = 32.0;
const CONTINUE_HEIGHT: f32 = 48.0;
const LINES_MIN_HEIGHT: f32 = 200.0;
/// `.ddsel`: the category filter's width.
pub const SELECT_WIDTH: f32 = 220.0;
const IMAGE_ICON: f32 = 56.0;
const THUMB_ICON: f32 = 28.0;
const RADIUS_BOX: f32 = 14.0;

/// What one product card shows.
pub struct Product<'a, M> {
    pub tone: usize,
    pub name: &'a str,
    pub description: String,
    pub price: String,
    /// "14 in stock" or "Out of stock".
    pub stock: String,
    pub out: bool,
    pub on_add: M,
}

fn bordered(theme: Theme, radius: f32, fill: Option<iced::Color>) -> container::Style {
    container::Style {
        background: fill.map(Background::Color),
        border: borders::card(theme, radius),
        ..container::Style::default()
    }
}

/// `.pxbadge`: the pill over the picture.
fn badge<'a, M: 'a>(theme: Theme, label: String) -> Element<'a, M> {
    container(text(label).size(typography::caption()).color(theme.text_primary()))
        .padding([spacing::SPACE_4, spacing::SPACE_12])
        .style(move |_: &IcedTheme| bordered(theme, states::RADIUS_PILL, Some(theme.surface())))
        .into()
}

fn tinted_square<'a, M: 'a>(theme: Theme, tone: usize, height: f32, width: Length, size: f32) -> container::Container<'a, M> {
    container(icons::icon(icons::PACKAGE).size(size).color(theme.text_primary().scale_alpha(0.8)))
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .width(width)
        .height(Length::Fixed(height))
        .style(move |_: &IcedTheme| container::Style {
            background: Some(Background::Color(tile_card::tone(theme, tone))),
            border: Border { radius: states::RADIUS_LG.into(), ..Border::default() },
            ..container::Style::default()
        })
}

/// `.pxadd`: outlined in the text colour; filled with it on hover.
fn add_style(theme: Theme) -> impl Fn(&IcedTheme, Status) -> button::Style {
    move |_: &IcedTheme, status: Status| {
        let hovered = matches!(status, Status::Hovered | Status::Pressed);
        let disabled = matches!(status, Status::Disabled);
        let (fill, label) = if hovered {
            (Some(Background::Color(theme.text_primary())), theme.page_bg())
        } else {
            (None, theme.text_primary())
        };
        let alpha = if disabled { states::DISABLED_ALPHA } else { 1.0 };
        button::Style {
            background: fill,
            text_color: label.scale_alpha(alpha),
            border: Border {
                color: theme.text_primary().scale_alpha(alpha),
                width: 1.0,
                radius: states::RADIUS_PILL.into(),
            },
            ..button::Style::default()
        }
    }
}

/// `.pxcard`: the product card.
pub fn product_card<'a, M: Clone + 'a>(theme: Theme, p: Product<'a, M>) -> Element<'a, M> {
    let picture = stack![
        tinted_square(theme, p.tone, IMAGE_HEIGHT, Length::Fill, IMAGE_ICON),
        container(badge(theme, p.stock)).padding(spacing::SPACE_8),
    ];
    let label = text("+ Add to Cart").size(typography::emphasis()).font(fonts::SEMIBOLD).center();
    let mut add = button(label)
        .width(Length::Fill)
        .height(Length::Fixed(ADD_HEIGHT))
        .style(add_style(theme));
    if !p.out {
        add = add.on_press(p.on_add);
    }
    let inset = Padding { top: spacing::SPACE_2, right: spacing::SPACE_6, bottom: 0.0, left: spacing::SPACE_6 };
    let body = column![
        picture,
        container(text(p.name.to_string()).size(typography::subtitle()).font(fonts::BOLD).color(theme.text_primary())).padding(inset),
        container(labels::muted(theme, p.description, typography::label())).padding([0.0, spacing::SPACE_6]),
        container(text(p.price).size(typography::figure()).font(fonts::BOLD).color(theme.text_primary())).padding([0.0, spacing::SPACE_6]),
        container(add).padding(Padding { top: spacing::SPACE_4, right: spacing::SPACE_6, bottom: 0.0, left: spacing::SPACE_6 }),
    ]
    .spacing(spacing::SPACE_8);
    container(body)
        .padding(Padding { top: spacing::SPACE_10, right: spacing::SPACE_10, bottom: spacing::SPACE_16, left: spacing::SPACE_10 })
        .width(Length::Fill)
        .style(move |_: &IcedTheme| bordered(theme, states::RADIUS_XL_CARD, Some(theme.surface())))
        .into()
}

/// A grid of `columns` cards per row, as `.pxcards`.
pub fn product_grid<'a, M: 'a>(cards: Vec<Element<'a, M>>, columns: usize) -> Element<'a, M> {
    let columns = columns.max(1);
    let mut grid = column![].spacing(CARD_GAP);
    let mut cards = cards.into_iter();
    loop {
        let mut line = row![].spacing(CARD_GAP);
        let mut filled = 0;
        for card in cards.by_ref().take(columns) {
            line = line.push(container(card).width(Length::FillPortion(1)));
            filled += 1;
        }
        if filled == 0 {
            break;
        }
        for _ in filled..columns {
            line = line.push(Space::with_width(Length::FillPortion(1)));
        }
        grid = grid.push(line);
        if filled < columns {
            break;
        }
    }
    grid.into()
}

/// How many cards fit across `width`.
pub fn columns_for(width: f32) -> usize {
    (((width + CARD_GAP) / (CARD_MIN_WIDTH + CARD_GAP)).floor() as usize).clamp(1, 6)
}

/// `.pxsb`: the round search button.
pub fn search_button<'a, M: Clone + 'a>(theme: Theme, on_press: M) -> Element<'a, M> {
    button(icons::icon(icons::SEARCH).size(typography::icon()).center())
        .width(Length::Fixed(ROUND_BUTTON))
        .height(Length::Fixed(ROUND_BUTTON))
        .style(outlined_round(theme, false))
        .on_press(on_press)
        .into()
}

/// The round session-settings button next to the search button (the design has
/// no such control; the terminal and accounts live in a dialog behind it).
pub fn settings_button<'a, M: Clone + 'a>(theme: Theme, on_press: M) -> Element<'a, M> {
    button(icons::icon(icons::NAV_SETTINGS).size(typography::icon()).center())
        .width(Length::Fixed(ROUND_BUTTON))
        .height(Length::Fixed(ROUND_BUTTON))
        .style(outlined_round(theme, false))
        .on_press(on_press)
        .into()
}

/// A pill with a border (`.pxreset`, `.pxqb`, `.pxopt`): `fill` when chosen.
fn outlined_round(theme: Theme, chosen: bool) -> impl Fn(&IcedTheme, Status) -> button::Style {
    move |_: &IcedTheme, status: Status| {
        let hovered = matches!(status, Status::Hovered | Status::Pressed);
        let (fill, label) = if chosen {
            (theme.text_primary(), theme.page_bg())
        } else if hovered {
            (theme.neutral_bg(), theme.text_primary())
        } else {
            (theme.surface(), theme.text_primary())
        };
        button::Style {
            background: Some(Background::Color(fill)),
            text_color: label,
            border: borders::card(theme, states::RADIUS_PILL),
            ..button::Style::default()
        }
    }
}

/// `.pxchg`: the small primary pill ("Change Promo"), or the plain one
/// ("Change Method ›") when `plain`.
fn change_style(theme: Theme, plain: bool) -> impl Fn(&IcedTheme, Status) -> button::Style {
    move |_: &IcedTheme, status: Status| {
        let hovered = matches!(status, Status::Hovered | Status::Pressed);
        let (fill, label) = if plain {
            (None, theme.text_primary())
        } else if hovered {
            (Some(Background::Color(theme.primary_hover())), theme.accent_front())
        } else {
            (Some(Background::Color(theme.primary())), theme.accent_front())
        };
        button::Style {
            background: fill,
            text_color: label,
            border: Border { radius: states::RADIUS_PILL.into(), ..Border::default() },
            ..button::Style::default()
        }
    }
}

/// `.pxcont`: the full-width primary pill; dimmed when `enabled` is false.
fn continue_style(theme: Theme) -> impl Fn(&IcedTheme, Status) -> button::Style {
    move |_: &IcedTheme, status: Status| {
        let alpha = if matches!(status, Status::Disabled) { states::DISABLED_ALPHA } else { 1.0 };
        let fill = if matches!(status, Status::Hovered) { theme.primary_hover() } else { theme.primary() };
        button::Style {
            background: Some(Background::Color(fill.scale_alpha(alpha))),
            text_color: theme.accent_front().scale_alpha(alpha),
            border: Border { radius: states::RADIUS_PILL.into(), ..Border::default() },
            ..button::Style::default()
        }
    }
}

/// One cart line.
pub struct Line<'a, M> {
    pub tone: usize,
    pub name: &'a str,
    pub unit: &'a str,
    pub category: &'a str,
    pub quantity: u32,
    pub amount: String,
    pub minus: M,
    pub plus: M,
    pub remove: M,
}

fn chip<'a, M: 'a>(theme: Theme, label: &str) -> Element<'a, M> {
    container(labels::muted(theme, label.to_string(), typography::caption()))
        .padding([spacing::SPACE_3, spacing::SPACE_10])
        .style(move |_: &IcedTheme| container::Style {
            background: Some(Background::Color(theme.neutral_bg())),
            border: borders::card(theme, states::RADIUS_PILL),
            ..container::Style::default()
        })
        .into()
}

fn qty_button<'a, M: Clone + 'a>(theme: Theme, label: &'static str, on_press: M) -> Element<'a, M> {
    button(text(label).size(typography::figure()).center())
        .padding(Padding::ZERO)
        .width(Length::Fixed(QTY_BUTTON))
        .height(Length::Fixed(QTY_BUTTON))
        .style(outlined_round(theme, false))
        .on_press(on_press)
        .into()
}

/// `.pxline`: thumbnail, name, chips, quantity control, remove.
pub fn cart_line<'a, M: Clone + 'a>(theme: Theme, line: Line<'a, M>) -> Element<'a, M> {
    let chips = row![chip(theme, line.unit), chip(theme, line.category)].spacing(spacing::SPACE_6);
    let quantity = row![
        qty_button(theme, icons::MINUS_SIGN, line.minus),
        container(text(line.quantity.to_string()).size(typography::label()).font(fonts::BOLD).color(theme.text_primary()))
            .center_x(Length::Fixed(spacing::SPACE_24)),
        qty_button(theme, "+", line.plus),
        Space::with_width(Length::Fill),
        text("Total ").size(typography::caption()).color(theme.neutral_front()),
        text(line.amount).size(typography::caption()).font(fonts::BOLD).color(theme.text_primary()),
    ]
    .spacing(spacing::SPACE_8)
    .align_y(Alignment::Center);
    let remove = button(text(icons::BALLOT_X).size(typography::label()).color(theme.neutral_front()))
        .padding(Padding::ZERO)
        .style(crate::frontend::components::button::bare(theme))
        .on_press(line.remove);
    row![
        tinted_square(theme, line.tone, THUMB, Length::Fixed(THUMB), THUMB_ICON),
        column![
            text(line.name.to_string()).size(typography::emphasis()).font(fonts::BOLD).color(theme.text_primary()),
            chips,
            quantity,
        ]
        .spacing(spacing::SPACE_4)
        .width(Length::Fill),
        remove,
    ]
    .spacing(spacing::SPACE_14)
    .align_y(Alignment::Start)
    .into()
}

/// The lines box (`.pxlines`) with its empty message.
pub fn lines_box<'a, M: 'a>(theme: Theme, lines: Vec<Element<'a, M>>) -> Element<'a, M> {
    let body: Element<'a, M> = if lines.is_empty() {
        container(labels::muted(theme, "Tap Add to Cart on a product to start the order.", typography::label()).center())
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
    } else {
        let mut list = column![].spacing(spacing::SPACE_14);
        for line in lines {
            list = list.push(line);
        }
        list.into()
    };
    container(body)
        .padding(spacing::SPACE_16)
        .width(Length::Fill)
        .height(Length::Shrink)
        .style(move |_: &IcedTheme| bordered(theme, RADIUS_BOX, None))
        .into()
}

/// The height the lines box keeps when it is empty (`min-height: 200px`).
pub fn lines_min_height() -> f32 {
    LINES_MIN_HEIGHT
}

/// `.pxbox` around `body`.
pub fn boxed<'a, M: 'a>(theme: Theme, body: Element<'a, M>) -> Element<'a, M> {
    container(body)
        .padding(spacing::SPACE_12)
        .width(Length::Fill)
        .style(move |_: &IcedTheme| bordered(theme, RADIUS_BOX, None))
        .into()
}

/// `.pxpromo` / `.pxpay`: the muted row with a bold label and a button.
pub fn chooser_row<'a, M: Clone + 'a>(
    theme: Theme,
    label: &str,
    button_label: impl Into<String>,
    plain: bool,
    on_press: M,
) -> Element<'a, M> {
    let change = button(text(button_label.into()).size(typography::caption()).font(fonts::BOLD).center())
        .padding([0.0, spacing::SPACE_14])
        .height(Length::Fixed(CHANGE_HEIGHT))
        .style(change_style(theme, plain))
        .on_press(on_press);
    container(
        row![
            text(label.to_string()).size(typography::label()).font(fonts::BOLD).color(theme.text_primary()).width(Length::Fill),
            change,
        ]
        .spacing(spacing::SPACE_10)
        .align_y(Alignment::Center),
    )
    .padding([spacing::SPACE_8, spacing::SPACE_10])
    .width(Length::Fill)
    .style(move |_: &IcedTheme| container::Style {
        background: Some(Background::Color(theme.neutral_bg())),
        border: Border { radius: states::RADIUS_LG.into(), ..Border::default() },
        ..container::Style::default()
    })
    .into()
}

/// `.pxopts`: the choices, the current one filled.
pub fn options<'a, M: Clone + 'a>(theme: Theme, choices: Vec<(String, bool, M)>) -> Element<'a, M> {
    let mut strip = row![].spacing(spacing::SPACE_8);
    for (label, chosen, message) in choices {
        strip = strip.push(
            button(text(label).size(typography::label()))
                .padding([spacing::SPACE_6, spacing::SPACE_14])
                .style(outlined_round(theme, chosen))
                .on_press(message),
        );
    }
    strip.wrap().into()
}

/// `.pxsum`: the four summary rows; the last is the total.
pub fn summary<'a, M: 'a>(theme: Theme, rows: [(String, String); 4]) -> Element<'a, M> {
    let mut sum = column![].spacing(spacing::SPACE_6);
    for (index, (label, value)) in rows.into_iter().enumerate() {
        let total = index == 3;
        let (left, right) = if total {
            (
                text(label).size(typography::label()).font(fonts::BOLD).color(theme.text_primary()),
                text(value).size(typography::label()).font(fonts::BOLD).color(theme.text_primary()),
            )
        } else {
            (
                text(label).size(typography::label()).color(theme.neutral_front()),
                text(value).size(typography::label()).font(fonts::BOLD).color(theme.text_primary()),
            )
        };
        let line = row![left.width(Length::Fill), right].align_y(Alignment::Center);
        if total {
            sum = sum.push(
                container(Space::with_height(Length::Fixed(1.0)))
                    .width(Length::Fill)
                    .style(move |_: &IcedTheme| container::Style {
                        background: Some(Background::Color(theme.border())),
                        ..container::Style::default()
                    }),
            );
            sum = sum.push(container(line).padding(Padding { top: spacing::SPACE_2, ..Padding::ZERO }));
        } else {
            sum = sum.push(line);
        }
    }
    sum.into()
}

/// `.pxcont`: "Continue".
pub fn continue_button<'a, M: Clone + 'a>(theme: Theme, on_press: Option<M>) -> Element<'a, M> {
    let mut b = button(text("Continue").size(typography::emphasis()).font(fonts::BOLD).width(Length::Fill).align_x(Alignment::Center))
        .width(Length::Fill)
        .height(Length::Fixed(CONTINUE_HEIGHT))
        .style(continue_style(theme));
    if let Some(message) = on_press {
        b = b.on_press(message);
    }
    b.into()
}

/// `.pxrh`: "Detail Transaction" and "Reset Order".
pub fn panel_header<'a, M: Clone + 'a>(theme: Theme, on_reset: M) -> Element<'a, M> {
    row![
        text("Detail Transaction").size(typography::counter_title()).font(fonts::BOLD).color(theme.text_primary()).width(Length::Fill),
        button(text("Reset Order").size(typography::label()).font(fonts::SEMIBOLD).center())
            .padding([0.0, spacing::SPACE_14])
            .height(Length::Fixed(RESET_HEIGHT))
            .style(outlined_round(theme, false))
            .on_press(on_reset),
    ]
    .spacing(spacing::SPACE_10)
    .align_y(Alignment::Center)
    .into()
}

/// `.pxr`: the panel's card around its parts.
pub fn panel<'a, M: 'a>(theme: Theme, parts: Vec<Element<'a, M>>) -> Element<'a, M> {
    let mut body = column![].spacing(spacing::SPACE_16);
    for part in parts {
        body = body.push(part);
    }
    container(body)
        .padding(spacing::SPACE_24)
        .width(Length::Fill)
        .style(move |_: &IcedTheme| bordered(theme, states::RADIUS_XL_CARD, Some(theme.surface())))
        .into()
}
