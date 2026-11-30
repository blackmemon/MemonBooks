//! The confirmation dialog (`.dlg`): a centred `--pop` card on the dimmed
//! scrim with a title, a message and two buttons. Used before anything hard to
//! undo: deleting, unposting, logging out.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, row, text, Space};
use iced::{Element, Length};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::topbar::{popover, scrim};
use crate::frontend::components::{button as button_style, fonts, spacing, states, typography};

/// `.dlg`: at most 520 px wide and the full width less the gutters on a phone.
pub const DIALOG_WIDTH: f32 = 520.0;

/// A confirmation: `destructive` paints the confirm button as `.btn.des`.
/// Laid out as the artifact's `.dlg`: `.dlh` title (20 px around, none below),
/// `.dlb` text (16 / 20 and a 12 px margin), `.dlf` buttons (12 above, 20 under and at the sides).
pub fn dialog<'a, M: Clone + 'a>(
    theme: Theme,
    title: &'a str,
    message: String,
    confirm_label: &'a str,
    destructive: bool,
    on_confirm: M,
    on_cancel: M,
) -> Element<'a, M> {
    let confirm = button(text(confirm_label).size(typography::label()).font(fonts::MEDIUM))
        .padding([spacing::SPACE_8, spacing::SPACE_16]);
    let confirm = if destructive {
        confirm.style(button_style::destructive(theme))
    } else {
        confirm.style(button_style::primary(theme))
    }
    .on_press(on_confirm);
    let side = spacing::SPACE_20;
    // The artifact's text is 1.5 lines high (18 px title = 27, 14 px text = 21).
    let line = text::LineHeight::Relative(1.5);
    let card = container(column![
        container(text(title).size(typography::subtitle()).font(fonts::SEMIBOLD).line_height(line))
            .padding(iced::Padding { top: side, right: side, bottom: 0.0, left: side }),
        // `.dlb` 16 / 20 with the text's 12 px margin underneath.
        container(text(message).size(typography::label()).line_height(line).color(theme.text_primary()))
            .padding(iced::Padding {
                top: spacing::SPACE_16,
                right: side,
                bottom: spacing::SPACE_12 + spacing::SPACE_16,
                left: side,
            }),
        // `.dlf`: 12 above, 20 below and at the sides.
        container(
            row![
                Space::with_width(Length::Fill),
                button(text("Cancel").size(typography::label()).font(fonts::MEDIUM))
                    .padding([spacing::SPACE_8, spacing::SPACE_16])
                    .style(button_style::outlined(theme, false))
                    .on_press(on_cancel.clone()),
                confirm,
            ]
            .spacing(spacing::SPACE_8),
        )
        .padding(iced::Padding { top: spacing::SPACE_12, right: side, bottom: side, left: side }),
    ])
    .width(Length::Fill)
    .max_width(DIALOG_WIDTH)
    .style(popover(theme, states::RADIUS_LG, true));
    scrim(
        theme,
        card.into(),
        on_cancel,
        Horizontal::Center,
        Vertical::Center,
        iced::Padding::from(spacing::MD),
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug)]
    struct Msg;

    #[test]
    fn the_dialog_builds_plain_and_destructive_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            for destructive in [false, true] {
                let _: Element<'_, Msg> =
                    dialog(theme, "Unpost?", "The entry will be reversed.".into(), "Unpost", destructive, Msg, Msg);
            }
        }
    }
}
