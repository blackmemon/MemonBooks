//! The artifact's date input (`<input type=date>`): a field showing
//! `mm/dd/yyyy` with a calendar icon that opens a month grid. The grid is a
//! panel the page places under its fields while the picker is open.

use chrono::{Datelike, NaiveDate};
use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Element, Length, Theme as IcedTheme};

use crate::frontend::components::calendar;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{borders, button as button_style, fonts, icons, labels, spacing, states, typography};

/// Which of a page's date fields is open and the month it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct State {
    pub open: Option<usize>,
    pub month: (i32, u32),
}

impl State {
    /// Opens field `which` (showing the month of `current`, else today's),
    /// or closes it when it is the open one.
    pub fn toggle(&mut self, which: usize, current: &str) {
        if self.open == Some(which) {
            self.open = None;
            return;
        }
        self.open = Some(which);
        self.month = calendar::month_of(calendar::parse(current).unwrap_or_else(|| chrono::Utc::now().date_naive()));
    }

    /// Moves the shown month by `delta`.
    pub fn shift(&mut self, delta: i32) {
        self.month = calendar::shift(self.month, delta);
    }

    pub fn close(&mut self) {
        self.open = None;
    }
}

/// The field: `mm/dd/yyyy` (or the browser's placeholder) and the calendar
/// icon, pressing it sends `on_toggle`.
/// A day button's style.
type DayStyle = Box<dyn Fn(&IcedTheme, button::Status) -> button::Style>;

pub fn field<'a, M: Clone + 'a>(theme: Theme, value: &str, open: bool, on_toggle: M) -> Element<'a, M> {
    let date = calendar::parse(value);
    let label = date.map_or("mm/dd/yyyy".to_string(), calendar::display);
    let color = if date.is_some() { theme.text_primary() } else { theme.neutral_front() };
    // `.inp`: 36 px high like every other input of the form.
    button(
        container(
            row![text(label).size(typography::form_input()).color(color).width(Length::Fill), icons::icon(icons::CALENDAR).size(typography::label()).color(theme.neutral_front())]
                .align_y(Alignment::Center),
        )
        .center_y(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(spacing::grown(spacing::CONTROL_HEIGHT)))
    .padding([0.0, spacing::SPACE_12])
    .style(field_style(theme, open))
    .on_press(on_toggle)
    .into()
}

fn field_style(theme: Theme, open: bool) -> impl Fn(&IcedTheme, button::Status) -> button::Style {
    move |_iced_theme, status| {
        let mut border = borders::card(theme, states::RADIUS_MD);
        if open || matches!(status, button::Status::Hovered | button::Status::Pressed) {
            border.color = theme.neutral_border_hover();
        }
        button::Style {
            background: Some(iced::Background::Color(theme.surface())),
            text_color: theme.text_primary(),
            border,
            shadow: iced::Shadow::default(),
        }
    }
}

/// The month grid for `state`: previous/next arrows round the month name,
/// weekday heads, the days (the chosen one filled) and Clear / Today.
pub fn panel<'a, M: Clone + 'a>(
    theme: Theme,
    state: State,
    chosen: Option<NaiveDate>,
    on_shift: impl Fn(i32) -> M,
    on_pick: impl Fn(Option<NaiveDate>) -> M,
) -> Element<'a, M> {
    let today = chrono::Utc::now().date_naive();
    let arrow = |glyph: &'static str, delta: i32| {
        button(icons::icon(glyph).size(typography::icon()).center())
            .width(Length::Fixed(spacing::CONTROL_HEIGHT_SM))
            .height(Length::Fixed(spacing::CONTROL_HEIGHT_SM))
            .padding(0)
            .style(button_style::plain(theme))
            .on_press(on_shift(delta))
    };
    let head = row![
        arrow(icons::CHEVRON_LEFT, -1),
        text(calendar::title(state.month)).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()).width(Length::Fill).center(),
        arrow(icons::CHEVRON_RIGHT, 1),
    ]
    .align_y(Alignment::Center);
    let cell = |content: Element<'a, M>| container(content).width(Length::Fixed(spacing::CONTROL_HEIGHT)).height(Length::Fixed(spacing::CONTROL_HEIGHT_SM)).center_x(Length::Fixed(spacing::CONTROL_HEIGHT)).center_y(Length::Fixed(spacing::CONTROL_HEIGHT_SM));
    let mut grid = column![row(calendar::WEEKDAYS.iter().map(|d| cell(labels::muted(theme, *d, typography::caption()).into()).into())).spacing(spacing::SPACE_2)].spacing(spacing::SPACE_2);
    for week in calendar::weeks(state.month) {
        grid = grid.push(
            row(week.iter().map(|day| match day {
                None => Space::new(Length::Fixed(spacing::CONTROL_HEIGHT), Length::Fixed(spacing::CONTROL_HEIGHT_SM)).into(),
                Some(date) => {
                    let on = chosen == Some(*date);
                    let style: DayStyle = if on {
                        Box::new(button_style::primary(theme))
                    } else if *date == today {
                        Box::new(button_style::outlined(theme, true))
                    } else {
                        Box::new(button_style::plain(theme))
                    };
                    button(text(date.format("%-d").to_string()).size(typography::caption()).center())
                        .width(Length::Fixed(spacing::CONTROL_HEIGHT))
                        .height(Length::Fixed(spacing::CONTROL_HEIGHT_SM))
                        .padding(0)
                        .style(style)
                        .on_press(on_pick(Some(*date)))
                        .into()
                }
            }))
            .spacing(spacing::SPACE_2),
        );
    }
    let foot = row![
        button(text("Clear").size(typography::caption())).padding([spacing::SPACE_4, spacing::SPACE_10]).style(button_style::plain(theme)).on_press(on_pick(None)),
        Space::with_width(Length::Fill),
        button(text("Today").size(typography::caption())).padding([spacing::SPACE_4, spacing::SPACE_10]).style(button_style::plain(theme)).on_press(on_pick(Some(today))),
    ];
    container(column![head, grid, foot].spacing(spacing::SPACE_8))
        .padding(spacing::SPACE_12)
        .width(Length::Shrink)
        .style(move |_: &IcedTheme| container::Style {
            background: Some(iced::Background::Color(theme.popover())),
            border: borders::card(theme, states::RADIUS_LG),
            ..Default::default()
        })
        .into()
}

/// The artifact's month input (`<input type=month>`): "November 2026" (or
/// the browser's "Month, Year" placeholder) and the calendar icon. `value`
/// is `YYYY-MM`.
pub fn month_field<'a, M: Clone + 'a>(theme: Theme, value: &str, open: bool, on_toggle: M) -> Element<'a, M> {
    let first = calendar::parse(&format!("{value}-01"));
    let label = first.map_or("Month, Year".to_string(), |d| calendar::title(calendar::month_of(d)));
    let color = if first.is_some() { theme.text_primary() } else { theme.neutral_front() };
    // `.inp`: 36 px high like every other input of the form.
    button(
        container(
            row![text(label).size(typography::form_input()).color(color).width(Length::Fill), icons::icon(icons::CALENDAR).size(typography::label()).color(theme.neutral_front())]
                .align_y(Alignment::Center),
        )
        .center_y(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(spacing::grown(spacing::CONTROL_HEIGHT)))
    .padding([0.0, spacing::SPACE_12])
    .style(field_style(theme, open))
    .on_press(on_toggle)
    .into()
}

/// The month list for `state` (its `month.0` is the year shown): arrows move
/// a year (`on_shift(+-12)`), twelve month buttons pick the first day of the
/// month, Clear sends `None`, This month the current one.
pub fn month_panel<'a, M: Clone + 'a>(
    theme: Theme,
    state: State,
    chosen: Option<NaiveDate>,
    on_shift: impl Fn(i32) -> M,
    on_pick: impl Fn(Option<NaiveDate>) -> M,
) -> Element<'a, M> {
    let today = chrono::Utc::now().date_naive();
    let arrow = |glyph: &'static str, delta: i32| {
        button(icons::icon(glyph).size(typography::icon()).center())
            .width(Length::Fixed(spacing::CONTROL_HEIGHT_SM))
            .height(Length::Fixed(spacing::CONTROL_HEIGHT_SM))
            .padding(0)
            .style(button_style::plain(theme))
            .on_press(on_shift(delta))
    };
    let head = row![
        arrow(icons::CHEVRON_LEFT, -12),
        text(state.month.0.to_string()).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()).width(Length::Fill).center(),
        arrow(icons::CHEVRON_RIGHT, 12),
    ]
    .align_y(Alignment::Center);
    let mut grid = column![].spacing(spacing::SPACE_2);
    for quarter in 0..4u32 {
        grid = grid.push(
            row((1..=3u32)
                .map(|i| {
                    let m = quarter * 3 + i;
                    let date = NaiveDate::from_ymd_opt(state.month.0, m, 1);
                    let style: DayStyle = if chosen.map(calendar::month_of) == Some((state.month.0, m)) {
                        Box::new(button_style::primary(theme))
                    } else if calendar::month_of(today) == (state.month.0, m) {
                        Box::new(button_style::outlined(theme, true))
                    } else {
                        Box::new(button_style::plain(theme))
                    };
                    button(text(&calendar::MONTHS[m as usize - 1][..3]).size(typography::caption()).center())
                        .width(Length::Fixed(spacing::CONTROL_HEIGHT * 1.5))
                        .height(Length::Fixed(spacing::CONTROL_HEIGHT_SM))
                        .padding(0)
                        .style(style)
                        .on_press(on_pick(date))
                        .into()
                })
                .collect::<Vec<Element<'a, M>>>())
            .spacing(spacing::SPACE_2),
        );
    }
    let foot = row![
        button(text("Clear").size(typography::caption())).padding([spacing::SPACE_4, spacing::SPACE_10]).style(button_style::plain(theme)).on_press(on_pick(None)),
        Space::with_width(Length::Fill),
        button(text("This month").size(typography::caption())).padding([spacing::SPACE_4, spacing::SPACE_10]).style(button_style::plain(theme)).on_press(on_pick(NaiveDate::from_ymd_opt(today.year(), today.month(), 1))),
    ];
    container(column![head, grid, foot].spacing(spacing::SPACE_8))
        .padding(spacing::SPACE_12)
        .width(Length::Shrink)
        .style(move |_: &IcedTheme| container::Style {
            background: Some(iced::Background::Color(theme.popover())),
            border: borders::card(theme, states::RADIUS_LG),
            ..Default::default()
        })
        .into()
}

/// The date a pick stands for as the text the pages keep (`YYYY-MM-DD`,
/// blank for Clear).
pub fn text_of(pick: Option<NaiveDate>) -> String {
    pick.map(|d| d.to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_shows_the_value_month_and_a_second_press_closes() {
        let mut s = State::default();
        s.toggle(1, "2026-03-09");
        assert_eq!((s.open, s.month), (Some(1), (2026, 3)));
        s.shift(-3);
        assert_eq!(s.month, (2025, 12));
        s.toggle(0, "");
        assert_eq!(s.open, Some(0), "another field takes over");
        s.toggle(0, "");
        assert_eq!(s.open, None);
        assert_eq!(text_of(None), "");
        assert_eq!(text_of(calendar::parse("2026-01-02")), "2026-01-02");
    }

    #[test]
    fn the_field_and_panel_build_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            let state = State { open: Some(0), month: (2026, 11) };
            let _: Element<'_, u8> = field(theme, "2026-11-05", true, 0);
            let _: Element<'_, u8> = field(theme, "", false, 0);
            let _: Element<'_, u8> = panel(theme, state, calendar::parse("2026-11-05"), |_| 1, |_| 2);
        }
    }
}
