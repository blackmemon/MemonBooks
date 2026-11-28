//! Company settings: view and edit the current company's basic info.

use iced::widget::{button, column, container, pick_list, row, text, text_input};
use iced::Element;

use crate::backend::core::validation::Validate;
use crate::backend::organization::companies::Company;
use crate::backend::services::organization_service::OrganizationService;
use crate::frontend::components::appearance::{self, Appearance, ACCENTS, DENSITIES, LAYOUTS};
use crate::frontend::components::button as button_style;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::dropdown;
use crate::frontend::components::font_scale::{self, FontScale};
use crate::frontend::components::inputs;
use crate::frontend::components::typography;
use crate::frontend::components::{card_blocks, labels};
use crate::frontend::components::spacing;
use crate::frontend::views::Ctx;

#[derive(Debug, Clone, Default)]
pub struct State {
    company: Option<Company>,
    name_input: String,
    legal_name_input: String,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    NameChanged(String),
    LegalNameChanged(String),
    ThemeChanged(Theme),
    FontScaleChanged(FontScale),
    AppearanceChanged(Appearance),
    Save,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    None,
    ThemeChanged(Theme),
    FontScaleChanged(FontScale),
    AppearanceChanged(Appearance),
}

impl State {
    /// The last success message, for the toast.
    pub fn message(&self) -> Option<String> {
        self.message.clone()
    }
}

pub fn load(ctx: &Ctx) -> State {
    let service = OrganizationService::new(ctx.db.clone());
    match service.get_company(ctx.company_id) {
        Ok(company) => State {
            name_input: company.name.clone(),
            legal_name_input: company.legal_name.clone().unwrap_or_default(),
            company: Some(company),
            message: None,
            error: None,
        },
        Err(err) => State {
            error: Some(err.to_string()),
            ..Default::default()
        },
    }
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) -> Event {
    match message {
        Message::NameChanged(value) => state.name_input = value,
        Message::LegalNameChanged(value) => state.legal_name_input = value,
        Message::ThemeChanged(theme) => return Event::ThemeChanged(theme),
        Message::FontScaleChanged(scale) => return Event::FontScaleChanged(scale),
        Message::AppearanceChanged(value) => return Event::AppearanceChanged(value),
        Message::Save => {
            let Some(company) = state.company.clone() else {
                return Event::None;
            };
            let updated = Company {
                name: state.name_input.clone(),
                legal_name: if state.legal_name_input.trim().is_empty() {
                    None
                } else {
                    Some(state.legal_name_input.clone())
                },
                ..company
            };
            if let Err(err) = updated.validate() {
                state.error = Some(err.to_string());
                state.message = None;
                return Event::None;
            }
            let service = OrganizationService::new(ctx.db.clone());
            match service.update_company(&updated) {
                Ok(()) => {
                    state.company = Some(updated);
                    state.message = Some("Settings saved".to_string());
                    state.error = None;
                }
                Err(err) => {
                    state.error = Some(err.to_string());
                    state.message = None;
                }
            }
        }
    }
    Event::None
}

pub fn view(state: &State, theme: Theme, font_scale: FontScale) -> Element<'_, Message> {
    let Some(company) = &state.company else {
        let message = state
            .error
            .clone()
            .unwrap_or_else(|| "Loading...".to_string());
        return container(text(message).color(theme.negative_front()))
            .padding(spacing::SPACE_20)
            .into();
    };

    let light_theme_button: Element<'_, Message> = button(text("Light"))
        .style(button_style::mode(theme, theme == Theme::Light))
        .on_press(Message::ThemeChanged(Theme::Light))
        .padding(spacing::SM)
        .into();
    let dark_theme_button: Element<'_, Message> = button(text("Dark"))
        .style(button_style::mode(theme, theme == Theme::Dark))
        .on_press(Message::ThemeChanged(Theme::Dark))
        .padding(spacing::SM)
        .into();

    let font_size_picker: Element<'_, Message> =
        pick_list(font_scale::ALL, Some(font_scale), Message::FontScaleChanged)
            .style(dropdown::style(theme))
            .menu_style(dropdown::dropdown_menu(theme))
            .padding(spacing::SM)
            .width(iced::Length::Fixed(180.0))
            .into();

    let company_form = column![
        labels::field_label(theme, "Name"),
        text_input("Company name", &state.name_input)
            .style(inputs::text(theme))
            .on_input(Message::NameChanged)
            .padding([spacing::SPACE_10, spacing::SPACE_12]),
        labels::field_label(theme, "Legal name"),
        text_input("Legal name (optional)", &state.legal_name_input)
            .style(inputs::text(theme))
            .on_input(Message::LegalNameChanged)
            .padding([spacing::SPACE_10, spacing::SPACE_12]),
    ]
    .spacing(spacing::SPACE_8);
    let current = Appearance {
        accent: appearance::accent(),
        density: appearance::density(),
        layout: appearance::layout(),
    };
    let accents = ACCENTS.iter().fold(row![].spacing(spacing::SM), |strip, accent| {
        strip.push(
            button(text(accent.label()).size(typography::label()))
                .padding([spacing::SPACE_8, spacing::SPACE_16])
                .style(button_style::swatch(theme, *accent, *accent == current.accent))
                .on_press(Message::AppearanceChanged(Appearance {
                    accent: *accent,
                    ..current
                })),
        )
    });
    let densities = DENSITIES.iter().fold(row![].spacing(spacing::SM), |strip, density| {
        strip.push(
            button(text(density.label()).size(typography::label()))
                .padding(spacing::SM)
                .style(button_style::mode(theme, *density == current.density))
                .on_press(Message::AppearanceChanged(Appearance {
                    density: *density,
                    ..current
                })),
        )
    });
    let layouts = LAYOUTS.iter().fold(row![].spacing(spacing::SM), |strip, layout| {
        strip.push(
            button(text(layout.label()).size(typography::label()))
                .padding(spacing::SM)
                .style(button_style::mode(theme, *layout == current.layout))
                .on_press(Message::AppearanceChanged(Appearance {
                    layout: *layout,
                    ..current
                })),
        )
    });
    let appearance_card = column![
        labels::field_label(theme, "Theme"),
        row![light_theme_button, dark_theme_button].spacing(spacing::SM),
        labels::field_label(theme, "Accent colour"),
        accents,
        labels::field_label(theme, "Density"),
        densities,
        labels::field_label(theme, "Sidebar layout"),
        layouts,
        labels::field_label(theme, "Font Size"),
        font_size_picker,
    ]
    .spacing(spacing::SPACE_8);

    let mut content = column![
        card_blocks::card(
            theme,
            "Company",
            &format!("Base currency: {}", company.base_currency_code),
            company_form.into()
        ),
        card_blocks::card(theme, "Appearance", "How the app looks on this device.", appearance_card.into()),
        row![
            iced::widget::Space::with_width(iced::Length::Fill),
            button(text("Save Settings").size(typography::label()).font(crate::frontend::components::fonts::MEDIUM))
                .style(button_style::primary(theme))
                .on_press(Message::Save)
                .padding([spacing::SPACE_8, spacing::SPACE_16]),
        ],
    ]
    .spacing(spacing::SPACE_16);

    if let Some(error) = &state.error {
        content = content.push(text(error.clone()).color(theme.negative_front()));
    }

    iced::widget::scrollable(
        container(content)
            .padding(iced::Padding {
                top: 0.0,
                right: spacing::page_gutter(),
                bottom: spacing::page_gutter(),
                left: spacing::page_gutter(),
            })
            .width(iced::Length::Fill),
    )
    .height(iced::Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::repositories::organization_repository::{self, OrganizationRepository};
    use crate::database::database::Database;
    use std::path::PathBuf;

    fn ctx_with_company() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(organization_repository::MIGRATIONS)
            .unwrap();

        let org_repo = OrganizationRepository::new(db.clone());
        let company_id = org_repo
            .create_company(&Company::new("Acme Trading Co", "USD"))
            .unwrap()
            .id
            .unwrap();

        Ctx {
            db,
            company_id,
            current_user_id: None,
            export_dir: PathBuf::from("."),
            uploads_dir: PathBuf::from("."),
        }
    }

    #[test]
    fn load_populates_the_form_from_the_stored_company() {
        let ctx = ctx_with_company();

        let state = load(&ctx);

        assert_eq!(state.name_input, "Acme Trading Co");
        assert!(state.company.is_some());
        assert!(state.error.is_none());
    }

    #[test]
    fn field_changed_messages_update_the_corresponding_field() {
        let ctx = ctx_with_company();
        let mut state = load(&ctx);

        update(
            &mut state,
            Message::NameChanged("Acme Holdings".into()),
            &ctx,
        );
        update(
            &mut state,
            Message::LegalNameChanged("Acme Holdings LLC".into()),
            &ctx,
        );

        assert_eq!(state.name_input, "Acme Holdings");
        assert_eq!(state.legal_name_input, "Acme Holdings LLC");
    }

    #[test]
    fn saving_with_a_blank_name_is_rejected_and_leaves_the_stored_company_untouched() {
        let ctx = ctx_with_company();
        let mut state = load(&ctx);
        state.name_input = "".into();

        update(&mut state, Message::Save, &ctx);

        assert!(state.error.is_some());
        assert!(state.message.is_none());
        let stored = OrganizationService::new(ctx.db.clone())
            .get_company(ctx.company_id)
            .unwrap();
        assert_eq!(stored.name, "Acme Trading Co");
    }

    #[test]
    fn saving_a_valid_change_persists_it_and_sets_the_message() {
        let ctx = ctx_with_company();
        let mut state = load(&ctx);
        state.name_input = "Acme Holdings".into();
        state.legal_name_input = "Acme Holdings LLC".into();

        update(&mut state, Message::Save, &ctx);

        assert!(state.error.is_none());
        assert_eq!(state.message.as_deref(), Some("Settings saved"));
        assert_eq!(state.company.as_ref().unwrap().name, "Acme Holdings");

        let stored = OrganizationService::new(ctx.db.clone())
            .get_company(ctx.company_id)
            .unwrap();
        assert_eq!(stored.name, "Acme Holdings");
        assert_eq!(stored.legal_name.as_deref(), Some("Acme Holdings LLC"));
    }

    // `update()`-only tests never call `view()`, so they can't catch the
    // iced widget-construction panics that only fire when the widget
    // tree is actually built (e.g. `Scrollable`'s Fill-on-scroll-axis
    // `debug_assert`) -- see the `data_table` precedent for this
    // pattern. Sweeping every `FontScale` here doubles as the
    // construction check for the new Font Size picker this view added.
    #[test]
    fn view_builds_without_panicking_at_every_font_scale() {
        let ctx = ctx_with_company();
        let state = load(&ctx);

        for scale in font_scale::ALL {
            let _: Element<'_, Message> = view(&state, Theme::Light, scale);
        }
    }

    #[test]
    fn the_settings_page_builds_in_both_themes_at_every_font_size() {
        for theme in [Theme::Light, Theme::Dark] {
            let state = load(&ctx_with_company());
            for scale in font_scale::ALL {
                let _: Element<'_, Message> = view(&state, theme, scale);
            }
        }
    }

    #[test]
    fn choosing_an_accent_density_or_layout_sends_an_appearance_event() {
        let ctx = ctx_with_company();
        let mut state = load(&ctx);
        let wanted = Appearance {
            accent: appearance::Accent::Blue,
            density: appearance::Density::Compact,
            layout: appearance::Layout::Mini,
        };
        let event = update(&mut state, Message::AppearanceChanged(wanted), &ctx);
        assert_eq!(event, Event::AppearanceChanged(wanted));
    }
}
