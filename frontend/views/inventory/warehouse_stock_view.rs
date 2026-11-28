//! Stock by warehouse (every item against every warehouse) and Stock
//! Transfer (move stock between two warehouses, with the history).

use iced::widget::{button, column, container, pick_list, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length};
use rust_decimal::Decimal;

use crate::backend::repositories::inventory_repository::InventoryRepository;
use crate::backend::services::inventory_service::{InventoryService, StockRow, TransferRow};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{
    button as button_style, dropdown, icons, inputs, labels, panels, spacing, table, typography,
};
use crate::frontend::views::Ctx;

#[derive(Debug, Clone, Default)]
pub struct State {
    pub warehouses: Vec<String>,
    pub rows: Vec<StockRow>,
    /// `"id · name"` choices for the transfer form.
    pub warehouse_choices: Vec<String>,
    pub product_choices: Vec<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub product: Option<String>,
    pub quantity: String,
    pub history: Vec<TransferRow>,
    pub message: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    From(String),
    To(String),
    Product(String),
    Quantity(String),
    Transfer,
}

fn id_of(choice: &str) -> Option<i64> {
    choice.split(" · ").next()?.parse().ok()
}

pub fn load(ctx: &Ctx) -> State {
    let service = InventoryService::new(ctx.db.clone());
    let repo = InventoryRepository::new(ctx.db.clone());
    let mut state = State::default();
    match service.stock_by_warehouse(ctx.company_id) {
        Ok((names, rows)) => {
            state.warehouses = names;
            state.rows = rows;
        }
        Err(err) => state.error = Some(err.to_string()),
    }
    state.warehouse_choices = repo
        .list_warehouses_for_company(ctx.company_id)
        .unwrap_or_default()
        .into_iter()
        .filter(|w| w.is_active)
        .filter_map(|w| w.id.map(|id| format!("{id} · {}", w.name)))
        .collect();
    state.product_choices = repo
        .list_products_for_company(ctx.company_id)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.is_active)
        .filter_map(|p| p.id.map(|id| format!("{id} · {}", p.name)))
        .collect();
    state.history = service.transfers(ctx.company_id).unwrap_or_default();
    state
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::From(v) => state.from = Some(v),
        Message::To(v) => state.to = Some(v),
        Message::Product(v) => state.product = Some(v),
        Message::Quantity(v) => state.quantity = v,
        Message::Transfer => {
            let (Some(from), Some(to), Some(product)) = (
                state.from.as_deref().and_then(id_of),
                state.to.as_deref().and_then(id_of),
                state.product.as_deref().and_then(id_of),
            ) else {
                state.error = Some("Choose the two warehouses and the item.".into());
                return;
            };
            let Ok(quantity) = state.quantity.trim().parse::<Decimal>() else {
                state.error = Some("Enter the quantity as a number.".into());
                return;
            };
            let today = chrono::Utc::now().date_naive();
            match InventoryService::new(ctx.db.clone()).transfer(ctx.company_id, from, to, product, quantity, today) {
                Ok(_) => {
                    *state = load(ctx);
                    state.message = Some(format!("Transferred {quantity}."));
                }
                Err(err) => {
                    state.error = Some(err.to_string());
                    state.message = None;
                }
            }
        }
    }
}

/// The "Stock by warehouse" tab.
pub fn stock_view(state: &State, theme: Theme) -> Element<'_, Message> {
    let mut columns: Vec<&str> = vec!["Code", "Item"];
    columns.extend(state.warehouses.iter().map(String::as_str));
    columns.push("Total");
    let widths: Vec<u16> = columns.iter().map(|_| 1).collect();
    let right: Vec<usize> = (2..columns.len()).collect();
    let rows: Vec<Vec<String>> = state
        .rows
        .iter()
        .map(|r| {
            let mut cells = vec![r.code.clone(), r.name.clone()];
            cells.extend(r.quantities.iter().map(|q| q.normalize().to_string()));
            cells.push(r.total().normalize().to_string());
            cells
        })
        .collect();
    let body: Element<'_, Message> = if rows.is_empty() {
        panels::empty_state(theme, icons::WAREHOUSE, "No items or warehouses yet", None, None)
    } else {
        table::grid(theme, &columns, &widths, &right, rows, None)
    };
    scrollable(
        container(panels::section_card(
            theme,
            "Stock by warehouse",
            "Worked out from stock movements",
            body,
        ))
        .padding(spacing::LG),
    )
    .height(Length::Fill)
    .into()
}

/// The stock transfer form and history, for a page that scrolls as a whole
/// (Warehouses' Stock tab).
pub fn transfer_view(state: &State, theme: Theme) -> Element<'_, Message> {
    let picker = |label: &'static str, choices: &[String], value: &Option<String>, on: fn(String) -> Message| {
        column![
            labels::field_label(theme, label),
            pick_list(choices.to_vec(), value.clone(), on)
                .placeholder(label)
                .style(dropdown::style(theme))
                .menu_style(dropdown::dropdown_menu(theme))
                .padding([spacing::SPACE_10, spacing::SPACE_12])
                .width(Length::Fill),
        ]
        .spacing(spacing::SPACE_6)
        .width(Length::FillPortion(1))
    };
    let form = column![
        row![
            picker("From warehouse", &state.warehouse_choices, &state.from, Message::From),
            picker("To warehouse", &state.warehouse_choices, &state.to, Message::To),
        ]
        .spacing(spacing::SPACE_16),
        row![
            picker("Item", &state.product_choices, &state.product, Message::Product),
            column![
                labels::field_label(theme, "Quantity"),
                text_input("0", &state.quantity)
                    .on_input(Message::Quantity)
                    .on_submit(Message::Transfer)
                    .style(inputs::text(theme))
                    .size(typography::form_input())
                    .padding([spacing::SPACE_10, spacing::SPACE_12])
                    .width(Length::Fill),
            ]
            .spacing(spacing::SPACE_6)
            .width(Length::FillPortion(1)),
        ]
        .spacing(spacing::SPACE_16),
        button(text("Transfer stock").size(typography::label()))
            .padding([spacing::SPACE_8, spacing::SPACE_16])
            .style(button_style::primary(theme))
            .on_press(Message::Transfer),
    ]
    .spacing(spacing::SPACE_16);
    let mut notes = column![].spacing(spacing::SPACE_6);
    if let Some(message) = &state.message {
        notes = notes.push(text(message.clone()).color(theme.positive_front()));
    }
    if let Some(error) = &state.error {
        notes = notes.push(text(error.clone()).color(theme.negative_front()));
    }
    let history: Element<'_, Message> = if state.history.is_empty() {
        labels::muted(theme, "No transfers yet.", typography::label()).into()
    } else {
        table::grid(
            theme,
            &["Date", "Item", "From", "To", "Quantity"],
            &[1, 2, 2, 2, 1],
            &[4],
            state
                .history
                .iter()
                .map(|t| vec![t.date.clone(), t.product.clone(), t.from.clone(), t.to.clone(), t.quantity.normalize().to_string()])
                .collect(),
            None,
        )
    };
    column![
        panels::section_card(theme, "Stock transfer", "Move stock between two warehouses", form.into()),
        notes,
        panels::section_card(theme, "Transfers", "", history),
    ]
    .spacing(spacing::SPACE_16)
    .align_x(Alignment::Start)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::inventory::products::Product;
    use crate::backend::inventory::stock_movements::{MovementType, StockMovement};
    use crate::backend::inventory::warehouses::Warehouse;
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::organization_repository::OrganizationRepository;
    use crate::database::database::Database;
    use std::path::PathBuf;

    fn ctx() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company = OrganizationRepository::new(db.clone())
            .create_company(&Company::new("A", "PKR"))
            .unwrap()
            .id
            .unwrap();
        let repo = InventoryRepository::new(db.clone());
        let a = repo.create_warehouse(&Warehouse::new(company, "Main", "WH-01")).unwrap().id.unwrap();
        repo.create_warehouse(&Warehouse::new(company, "Shop", "WH-02")).unwrap();
        let item = repo.create_product(&Product::new(company, "ITM-1", "Bedsheet")).unwrap().id.unwrap();
        repo.record_movement(&StockMovement::new(
            company,
            item,
            a,
            chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            MovementType::OpeningStock,
            rust_decimal_macros::dec!(30),
        ))
        .unwrap();
        Ctx {
            db,
            company_id: company,
            current_user_id: None,
            export_dir: PathBuf::from("."),
            uploads_dir: PathBuf::from("."),
        }
    }

    #[test]
    fn both_tabs_build_in_both_themes_and_a_transfer_goes_through_the_form() {
        let ctx = ctx();
        let mut state = load(&ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = stock_view(&state, theme);
            let _: Element<'_, Message> = transfer_view(&state, theme);
        }
        update(&mut state, Message::Transfer, &ctx);
        assert!(state.error.is_some(), "nothing chosen yet");
        let (a, b, item) = (
            state.warehouse_choices[0].clone(),
            state.warehouse_choices[1].clone(),
            state.product_choices[0].clone(),
        );
        update(&mut state, Message::From(a), &ctx);
        update(&mut state, Message::To(b), &ctx);
        update(&mut state, Message::Product(item), &ctx);
        update(&mut state, Message::Quantity("abc".into()), &ctx);
        update(&mut state, Message::Transfer, &ctx);
        assert!(state.error.as_deref().unwrap().contains("number"));
        update(&mut state, Message::Quantity("12".into()), &ctx);
        update(&mut state, Message::Transfer, &ctx);
        assert_eq!(state.error, None);
        assert_eq!(state.message.as_deref(), Some("Transferred 12."));
        assert_eq!(state.rows[0].quantities, vec![rust_decimal_macros::dec!(18), rust_decimal_macros::dec!(12)]);
        assert_eq!(state.history.len(), 1);
    }
}
