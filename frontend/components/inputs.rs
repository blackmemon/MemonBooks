use iced::widget::text_editor::{Status as EditStatus, Style as EditStyle};
use iced::widget::text_input::{Status, Style};
use iced::{Background, Border, Color};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::states;

pub fn text(theme: Theme) -> impl Fn(&iced::Theme, Status) -> Style {
    move |_iced_theme: &iced::Theme, status: Status| {
        let background = match status {
            Status::Hovered => theme.surface(),
            Status::Focused => theme.surface(),
            Status::Disabled => theme.neutral_bg(),
            _ => theme.surface(),
        };

        // `.inp`: `--bd` border; focus draws `--pri-ink` (the artifact adds a
        // 3 px ring, drawn here as a thicker border).
        let border_color = match status {
            Status::Focused => theme.neutral_border_hover(),
            _ => theme.neutral_border(),
        };
        let border_width = match status {
            Status::Focused => states::FOCUS_BORDER_WIDTH,
            _ => states::STYLES_BORDER_WIDTH_ALPHA,
        };

        let text_color = match status {
            Status::Disabled => theme.neutral_front(),
            _ => theme.text_primary(),
        };

        Style {
            background: Background::Color(background),

            border: Border {
                color: border_color,
                width: border_width,
                radius: states::RADIUS_MD.into(),
            },

            icon: theme.neutral_front(),
            placeholder: theme.neutral_front(),
            value: text_color,

            selection: Color {
                a: states::TEXTBOX_SELECTION_TINT_ALPHA,
                ..theme.primary_ink()
            },
        }
    }
}

pub fn text_edit(theme: Theme) -> impl Fn(&iced::Theme, EditStatus) -> EditStyle {
    move |_iced_theme: &iced::Theme, status: EditStatus| {
        let background = match status {
            EditStatus::Hovered => theme.surface(),
            EditStatus::Focused => theme.surface(),
            EditStatus::Disabled => theme.neutral_bg(),
            _ => theme.surface(),
        };

        let border_color = match status {
            EditStatus::Focused => theme.neutral_border_hover(),
            _ => theme.neutral_border(),
        };
        let border_width = match status {
            EditStatus::Focused => states::FOCUS_BORDER_WIDTH,
            _ => states::STYLES_BORDER_WIDTH_ALPHA,
        };

        let text_color = match status {
            EditStatus::Disabled => theme.neutral_front(),
            _ => theme.text_primary(),
        };

        EditStyle {
            background: Background::Color(background),

            border: Border {
                color: border_color,
                width: border_width,
                radius: states::RADIUS_MD.into(),
            },

            icon: theme.neutral_front(),
            placeholder: theme.neutral_front(),
            value: text_color,

            selection: Color {
                a: states::TEXTBOX_SELECTION_TINT_ALPHA,
                ..theme.primary_ink()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::text_input::Status;

    #[test]
    fn a_focused_input_draws_a_thicker_ink_border() {
        for theme in [Theme::Light, Theme::Dark] {
            let idle = text(theme)(&iced::Theme::Light, Status::Active);
            let focused = text(theme)(&iced::Theme::Light, Status::Focused);
            assert_eq!(idle.border.color, theme.neutral_border());
            assert_eq!(idle.border.width, 1.0);
            assert_eq!(focused.border.color, theme.primary_ink());
            assert!(focused.border.width > idle.border.width);
            assert_eq!(idle.border.radius.top_left, states::RADIUS_MD);
            assert_eq!(idle.background, Background::Color(theme.surface()));
        }
    }
}
