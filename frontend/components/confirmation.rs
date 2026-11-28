//! The confirmation dialog (`.dlg`): a centred `--pop` card on the dimmed
//! scrim with a title, a message and two buttons. Used before anything hard to
//! undo: deleting, unposting, logging out.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, row, text, Space};
use iced::{Element, Length};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::topbar::{popover, scrim};
use crate::frontend::components::{button as button_style, fonts, labels, spacing, states, typography};

/// Width of the dialog (`.dlg`, 520 at most; 420 reads better for a question).
const DIALOG_WIDTH: f32 = 420.0;

/// A confirmation: `destructive` paints the confirm button as `.btn.des`.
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
    let card = container(
        column![
            text(title).size(typography::subtitle()).font(fonts::SEMIBOLD),
            labels::muted(theme, message, typography::label()),
            row![
                Space::with_width(Length::Fill),
                button(text("Cancel").size(typography::label()))
                    .padding([spacing::SPACE_8, spacing::SPACE_16])
                    .style(button_style::outlined(theme, false))
                    .on_press(on_cancel.clone()),
                confirm,
            ]
            .spacing(spacing::SPACE_8),
        ]
        .spacing(spacing::SPACE_12),
    )
    .padding(spacing::SPACE_20)
    .width(Length::Fixed(DIALOG_WIDTH))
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
