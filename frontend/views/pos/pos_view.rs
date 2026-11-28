//! Point of Sale: the counter layout of the design -- product search and a
//! grid of product tiles on the left, the cart with quantity controls, promo,
//! total and payment on the right. A session must be open to charge a sale;
//! a charge posts through the sales service (revenue and the payment account).

use chrono::Utc;
use rust_decimal::Decimal;

use iced::widget::{
    column, container, pick_list, responsive, row, scrollable, text,
};
use iced::{Alignment, Element, Length};

use crate::backend::inventory::products::Product;
use crate::backend::pos::payments::{PaymentMethod, PosPayment};
use crate::backend::pos::sales::{PosSale, PosSaleLine};
use crate::backend::pos::sessions::PosSession;
use crate::backend::pos::terminals::Terminal;
use crate::backend::services::sales_service::SalesService;
use crate::frontend::components::icons;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{
    dropdown, labels, list_page, pos_counter, search, spacing, typography,
};
use crate::frontend::views::Ctx;

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    id: i64,
    label: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A product on the counter: what a tile shows and what a cart line needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub id: i64,
    pub sku: String,
    pub name: String,
    pub price: Decimal,
    /// The product's category name (empty when it has none).
    pub category: String,
    pub unit: String,
    /// Quantity on hand over every warehouse.
    pub stock: Decimal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CartLine {
    pub tile: Tile,
    pub quantity: u32,
}

/// The promo codes of the design: a label and the discount percentage.
pub const PROMOS: [(&str, u32); 4] = [
    ("No promo", 0),
    ("New Customer (10%)", 10),
    ("Bulk Buy (5%)", 5),
    ("Festival Sale (15%)", 15),
];

pub const METHODS: [PaymentMethod; 3] = [PaymentMethod::Cash, PaymentMethod::Card, PaymentMethod::Other];

fn method_label(method: PaymentMethod) -> &'static str {
    match method {
        PaymentMethod::Cash => "Cash",
        PaymentMethod::Card => "Card",
        PaymentMethod::Other => "Bank Transfer",
    }
}

#[derive(Debug, Clone, Default)]
pub struct State {
    terminals: Vec<Choice>,
    pub tiles: Vec<Tile>,
    accounts: Vec<Choice>,
    terminal: Option<Choice>,
    revenue_account: Option<Choice>,
    cash_account: Option<Choice>,
    tax_account: Option<Choice>,
    /// Tax in percent, from Settings (default tax rate); editable here.
    pub tax_rate: Decimal,
    open_session_id: Option<i64>,
    pub search: String,
    /// Product category chosen in the filter strip (`None`: all).
    pub category: Option<String>,
    categories: Vec<String>,
    pub cart: Vec<CartLine>,
    pub promo: usize,
    pub promo_open: bool,
    pub search_open: bool,
    pub pay_open: bool,
    pub method: Option<PaymentMethod>,
    pub message: Option<String>,
    pub error: Option<String>,
    /// The session settings dialog (terminal, accounts, tax) is open.
    pub settings_open: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    TerminalSelected(Choice),
    ToggleSettings,
    RevenueAccountSelected(Choice),
    CashAccountSelected(Choice),
    TaxAccountSelected(Choice),
    TaxRateChanged(String),
    OpenSession,
    SearchChanged(String),
    CategoryPicked(Option<String>),
    AddToCart(i64),
    Increase(usize),
    Decrease(usize),
    RemoveLine(usize),
    PromoSelected(usize),
    TogglePromo,
    ToggleSearch,
    TogglePay,
    MethodSelected(PaymentMethod),
    ClearCart,
    Charge,
}

impl State {
    pub fn subtotal(&self) -> Decimal {
        self.cart
            .iter()
            .map(|l| l.tile.price * Decimal::from(l.quantity))
            .sum()
    }

    pub fn discount(&self) -> Decimal {
        (self.subtotal() * Decimal::from(PROMOS[self.promo.min(PROMOS.len() - 1)].1)
            / Decimal::from(100))
        .round_dp(2)
    }

    /// What the lines cost after the promo, before tax.
    pub fn net(&self) -> Decimal {
        self.subtotal() - self.discount()
    }

    pub fn tax(&self) -> Decimal {
        (self.net() * self.tax_rate / Decimal::from(100)).round_dp(2)
    }

    /// The amount charged: net plus tax.
    pub fn total(&self) -> Decimal {
        self.net() + self.tax()
    }

    fn visible_tiles(&self) -> Vec<&Tile> {
        let query = self.search.trim().to_lowercase();
        self.tiles
            .iter()
            .filter(|t| self.category.as_ref().is_none_or(|c| *c == t.category))
            .filter(|t| {
                query.is_empty()
                    || t.name.to_lowercase().contains(&query)
                    || t.sku.to_lowercase().contains(&query)
            })
            .collect()
    }
}

pub fn load(ctx: &Ctx) -> State {
    let service = SalesService::new(ctx.db.clone());
    let terminals: Vec<Choice> = service
        .list_terminals(ctx.company_id)
        .map(|terminals: Vec<Terminal>| {
            terminals
                .iter()
                .map(|t| Choice {
                    id: t.id.unwrap_or_default(),
                    label: t.name.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    let categories: Vec<(i64, String)> = crate::backend::repositories::inventory_repository::InventoryRepository::new(ctx.db.clone())
        .list_categories_for_company(ctx.company_id)
        .unwrap_or_default()
        .into_iter()
        .map(|c| (c.id.unwrap_or_default(), c.name))
        .collect();
    let on_hand: std::collections::HashMap<i64, Decimal> = ctx
        .db
        .with_connection(|c| {
            let mut q = c.prepare("SELECT product_id, quantity_delta FROM stock_movements WHERE company_id = ?1")?;
            let rows = q.query_map([ctx.company_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
            let mut map = std::collections::HashMap::new();
            for (id, qty) in rows.filter_map(Result::ok) {
                *map.entry(id).or_insert(Decimal::ZERO) += qty.parse::<Decimal>().unwrap_or_default();
            }
            Ok(map)
        })
        .unwrap_or_default();
    let tiles: Vec<Tile> = service
        .list_products(ctx.company_id)
        .map(|products: Vec<Product>| {
            products
                .iter()
                .filter(|p| p.is_active)
                .map(|p| Tile {
                    id: p.id.unwrap_or_default(),
                    sku: p.sku.clone(),
                    name: p.name.clone(),
                    price: p.sale_price,
                    unit: p.unit_of_measure.clone(),
                    stock: on_hand.get(&p.id.unwrap_or_default()).copied().unwrap_or_default(),
                    category: p
                        .category_id
                        .and_then(|id| categories.iter().find(|(c, _)| *c == id))
                        .map(|(_, n)| n.clone())
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    let accounts: Vec<Choice> = service
        .list_gl_accounts(ctx.company_id)
        .map(|accounts| {
            accounts
                .iter()
                .map(
                    |a: &crate::backend::accounting::chart_of_accounts::Account| Choice {
                        id: a.id.unwrap_or_default(),
                        label: format!("{} - {}", a.account_code, a.account_name),
                    },
                )
                .collect()
        })
        .unwrap_or_default();
    let mut used: Vec<String> = tiles.iter().map(|t: &Tile| t.category.clone()).filter(|c| !c.is_empty()).collect();
    used.sort();
    used.dedup();
    let pick = |want: &[&str], avoid: &[&str]| -> Option<Choice> {
        accounts
            .iter()
            .find(|a| {
                let label = a.label.to_lowercase();
                want.iter().any(|w| label.contains(w)) && !avoid.iter().any(|w| label.contains(w))
            })
            .cloned()
    };
    let revenue_account = pick(&["sales revenue", "revenue"], &["tax"]).or_else(|| pick(&["sales"], &["tax"]));
    let cash_account = pick(&["cash"], &[]);
    let tax_account = pick(&["tax payable", "output tax"], &[]);
    State {
        terminal: terminals.first().cloned(),
        revenue_account,
        cash_account,
        tax_account,
        terminals,
        tiles,
        categories: used,
        accounts,
        method: Some(PaymentMethod::Cash),
        tax_rate: crate::backend::master_lists::settings_store::SettingsStore::new(ctx.db.clone())
            .get(ctx.company_id, "default_tax_rate")
            .parse()
            .unwrap_or_default(),
        ..Default::default()
    }
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::CategoryPicked(category) => state.category = category,
        Message::ToggleSettings => state.settings_open = !state.settings_open,
        Message::TerminalSelected(choice) => {
            state.terminal = Some(choice);
            state.open_session_id = None;
        }
        Message::RevenueAccountSelected(choice) => state.revenue_account = Some(choice),
        Message::CashAccountSelected(choice) => state.cash_account = Some(choice),
        Message::TaxAccountSelected(choice) => state.tax_account = Some(choice),
        Message::TaxRateChanged(text) => {
            if let Ok(rate) = text.trim().parse::<Decimal>() {
                state.tax_rate = rate.clamp(Decimal::ZERO, Decimal::from(100));
            } else if text.trim().is_empty() {
                state.tax_rate = Decimal::ZERO;
            }
        }
        Message::OpenSession => {
            let Some(terminal) = &state.terminal else {
                state.error = Some("choose a terminal first".into());
                return;
            };
            let service = SalesService::new(ctx.db.clone());
            let session = PosSession::open(
                terminal.id,
                ctx.current_user_id.unwrap_or_default(),
                Decimal::ZERO,
            );
            match service.open_session(&session) {
                Ok(opened) => {
                    state.open_session_id = opened.id;
                    state.message = Some("Session opened.".into());
                    state.error = None;
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::SearchChanged(value) => state.search = value,
        Message::AddToCart(id) => {
            state.message = None;
            if let Some(line) = state.cart.iter_mut().find(|l| l.tile.id == id) {
                line.quantity += 1;
            } else if let Some(tile) = state.tiles.iter().find(|t| t.id == id) {
                state.cart.push(CartLine {
                    tile: tile.clone(),
                    quantity: 1,
                });
            }
        }
        Message::Increase(index) => {
            if let Some(line) = state.cart.get_mut(index) {
                line.quantity += 1;
            }
        }
        Message::Decrease(index) => {
            if let Some(line) = state.cart.get_mut(index) {
                if line.quantity > 1 {
                    line.quantity -= 1;
                } else {
                    state.cart.remove(index);
                }
            }
        }
        Message::RemoveLine(index) => {
            if index < state.cart.len() {
                state.cart.remove(index);
            }
        }
        Message::PromoSelected(index) => {
            state.promo = index.min(PROMOS.len() - 1);
            state.promo_open = false;
        }
        Message::ToggleSearch => {
            state.search_open = !state.search_open;
            if !state.search_open {
                state.search.clear();
            }
        }
        Message::TogglePromo => state.promo_open = !state.promo_open,
        Message::TogglePay => state.pay_open = !state.pay_open,
        Message::MethodSelected(method) => {
            state.method = Some(method);
            state.pay_open = false;
        }
        Message::ClearCart => state.cart.clear(),
        Message::Charge => charge(state, ctx),
    }
}

fn charge(state: &mut State, ctx: &Ctx) {
    state.message = None;
    state.error = None;
    if state.open_session_id.is_none() && state.terminal.is_some() {
        update(state, Message::OpenSession, ctx);
        state.message = None;
        if state.open_session_id.is_none() {
            return;
        }
    }
    let (Some(terminal), Some(revenue_account), Some(cash_account), Some(session_id)) = (
        &state.terminal,
        &state.revenue_account,
        &state.cash_account,
        state.open_session_id,
    ) else {
        state.error = Some(
            "choose a terminal and the revenue and payment accounts in Session settings".into(),
        );
        return;
    };
    if state.cart.is_empty() {
        state.error = Some("the cart is empty".into());
        return;
    }
    let method = state.method.unwrap_or(PaymentMethod::Cash);
    let factor = Decimal::ONE
        - Decimal::from(PROMOS[state.promo.min(PROMOS.len() - 1)].1) / Decimal::from(100);
    let today = Utc::now().date_naive();
    let mut sale = PosSale::new(ctx.company_id, terminal.id, session_id, today);
    for line in &state.cart {
        sale.lines.push(PosSaleLine::new(
            line.tile.id,
            revenue_account.id,
            line.tile.name.clone(),
            Decimal::from(line.quantity),
            (line.tile.price * factor).round_dp(2),
        ));
    }
    sale.tax_rate = state.tax_rate;
    sale.tax_account_id = state.tax_account.as_ref().map(|a| a.id);
    if sale.tax_amount() > Decimal::ZERO && sale.tax_account_id.is_none() {
        state.error = Some("choose the Output Tax account to post the tax".into());
        return;
    }
    let paid = sale.total_due();
    sale.payments.push(PosPayment::new(method, paid));
    let service = SalesService::new(ctx.db.clone());
    match service.post_pos_sale(&sale, &[(method, cash_account.id)]) {
        Ok((posted, _)) => {
            state.message = Some(format!(
                "Sale #{} rung up for {:.2} ({}).",
                posted.id.unwrap_or_default(),
                paid,
                method_label(method)
            ));
            state.cart.clear();
            state.promo = 0;
        }
        Err(err) => state.error = Some(err.to_string()),
    }
}

// ---------------------------------------------------------------- view --

/// Width of one product card column's minimum, and the width under which the
/// transaction panel stacks under the products.
const POS_STACK_BELOW: f32 = 1100.0;

fn stock_text(tile: &Tile) -> String {
    if tile.stock > Decimal::ZERO {
        format!("{} in stock", tile.stock.normalize())
    } else {
        "Out of stock".to_string()
    }
}

fn product_cards<'a>(state: &'a State, theme: Theme, width: f32) -> Element<'a, Message> {
    let tiles = state.visible_tiles();
    if tiles.is_empty() {
        return labels::muted(theme, "No products match your search.", typography::label()).into();
    }
    let cards = tiles
        .iter()
        .map(|t| {
            pos_counter::product_card(
                theme,
                pos_counter::Product {
                    tone: t.id.unsigned_abs() as usize,
                    name: &t.name,
                    description: format!("{} {} {}", t.sku, icons::MIDDLE_DOT, if t.category.is_empty() { "Uncategorised" } else { &t.category }),
                    price: format!("Rs {}", labels::money(t.price)),
                    stock: stock_text(t),
                    out: t.stock <= Decimal::ZERO,
                    on_add: Message::AddToCart(t.id),
                },
            )
        })
        .collect();
    pos_counter::product_grid(cards, pos_counter::columns_for(width))
}

/// The category select on the left, the round search button on the right;
/// the search box opens beside it (`.pxtb`).
fn toolbar<'a>(state: &'a State, theme: Theme) -> Element<'a, Message> {
    let all = format!("All ({})", state.tiles.len());
    let options: Vec<String> = std::iter::once(all.clone()).chain(state.categories.iter().cloned()).collect();
    let selected = state.category.clone().unwrap_or_else(|| all.clone());
    let mut bar = row![pick_list(options, Some(selected), move |c| Message::CategoryPicked((c != all).then_some(c)))
        .style(dropdown::style(theme))
        .menu_style(dropdown::dropdown_menu(theme))
        .padding([spacing::SPACE_12, spacing::SPACE_12])
        .width(Length::Fixed(pos_counter::SELECT_WIDTH))]
    .spacing(spacing::SPACE_12)
    .align_y(Alignment::Center);
    if state.search_open {
        bar = bar.push(search::input(theme, "Search products by name or code", &state.search, Message::SearchChanged));
    } else {
        bar = bar.push(iced::widget::Space::with_width(Length::Fill));
    }
    bar.push(pos_counter::search_button(theme, Message::ToggleSearch))
        .push(pos_counter::settings_button(theme, Message::ToggleSettings))
        .into()
}

/// The "Detail Transaction" panel: lines, promo, payment, summary, Continue.
fn transaction<'a>(state: &'a State, theme: Theme) -> Element<'a, Message> {
    let lines: Vec<Element<'a, Message>> = state
        .cart
        .iter()
        .enumerate()
        .map(|(i, l)| {
            pos_counter::cart_line(
                theme,
                pos_counter::Line {
                    tone: l.tile.id.unsigned_abs() as usize,
                    name: &l.tile.name,
                    unit: &l.tile.unit,
                    category: if l.tile.category.is_empty() { "Uncategorised" } else { &l.tile.category },
                    quantity: l.quantity,
                    amount: format!("Rs {}", labels::money(l.tile.price * Decimal::from(l.quantity))),
                    minus: Message::Decrease(i),
                    plus: Message::Increase(i),
                    remove: Message::RemoveLine(i),
                },
            )
        })
        .collect();
    let empty = lines.is_empty();
    let lines_box: Element<'a, Message> = if empty {
        container(pos_counter::lines_box(theme, lines)).height(Length::Fixed(pos_counter::lines_min_height())).into()
    } else {
        pos_counter::lines_box(theme, lines)
    };
    let mut promo = column![pos_counter::chooser_row(theme, PROMOS[state.promo].0, "Change Promo", false, Message::TogglePromo)]
        .spacing(spacing::SPACE_10);
    if state.promo_open {
        promo = promo.push(pos_counter::options(
            theme,
            PROMOS.iter().enumerate().map(|(i, (label, _))| (label.to_string(), i == state.promo, Message::PromoSelected(i))).collect(),
        ));
    }
    promo = promo.push(pos_counter::summary(
        theme,
        [
            ("Sub-Total".to_string(), format!("Rs {}", labels::money(state.subtotal()))),
            (format!("Tax ({}%)", state.tax_rate.normalize()), format!("Rs {}", labels::money(state.tax()))),
            ("Discount".to_string(), format!("{} Rs {}", icons::EN_DASH, labels::money(state.discount()))),
            ("Total Payment".to_string(), format!("Rs {}", labels::money(state.total()))),
        ],
    ));
    let method = state.method.unwrap_or(PaymentMethod::Cash);
    let change_method = format!("Change Method {}", icons::RAQUO);
    let mut pay = column![pos_counter::chooser_row(theme, method_label(method), change_method, true, Message::TogglePay)]
        .spacing(spacing::SPACE_10);
    if state.pay_open {
        pay = pay.push(pos_counter::options(
            theme,
            METHODS.iter().map(|m| (method_label(*m).to_string(), *m == method, Message::MethodSelected(*m))).collect(),
        ));
    }
    pos_counter::panel(
        theme,
        vec![
            pos_counter::panel_header(theme, Message::ClearCart),
            lines_box,
            pos_counter::boxed(theme, promo.into()),
            pos_counter::boxed(theme, pay.into()),
            pos_counter::continue_button(theme, (!state.cart.is_empty()).then_some(Message::Charge)),
        ],
    )
}

/// The session settings dialog: terminal, accounts and tax, off the counter
/// page (the design has no such panel).
pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if !state.settings_open {
        return None;
    }
    use crate::frontend::components::dialogs;
    use crate::frontend::components::record_drawer::{Field, FieldKind};
    let labels_of = |list: &[Choice]| -> Vec<String> { list.iter().map(|c| c.label.clone()).collect() };
    let chosen = |c: &Option<Choice>| c.as_ref().map(|c| c.label.clone()).unwrap_or_default();
    let find = |list: &[Choice], label: &str| list.iter().find(|c| c.label == label).cloned();
    let terminals = state.terminals.clone();
    let accounts = state.accounts.clone();
    let (a1, a2, a3) = (accounts.clone(), accounts.clone(), accounts.clone());
    let fields = vec![
        Field::new(
            "Terminal",
            &chosen(&state.terminal),
            FieldKind::Select(labels_of(&terminals)),
            Box::new(move |v| find(&terminals, &v).map_or(Message::ToggleSettings, Message::TerminalSelected)),
        )
        .wide(),
        Field::new(
            "Revenue account",
            &chosen(&state.revenue_account),
            FieldKind::Select(labels_of(&accounts)),
            Box::new(move |v| find(&a1, &v).map_or(Message::ToggleSettings, Message::RevenueAccountSelected)),
        ),
        Field::new(
            "Payment account",
            &chosen(&state.cash_account),
            FieldKind::Select(labels_of(&state.accounts)),
            Box::new(move |v| find(&a2, &v).map_or(Message::ToggleSettings, Message::CashAccountSelected)),
        ),
        Field::new(
            "Output tax account",
            &chosen(&state.tax_account),
            FieldKind::Select(labels_of(&state.accounts)),
            Box::new(move |v| find(&a3, &v).map_or(Message::ToggleSettings, Message::TaxAccountSelected)),
        ),
        Field::new(
            "Tax %",
            &state.tax_rate.normalize().to_string(),
            FieldKind::Text,
            Box::new(Message::TaxRateChanged),
        ),
    ];
    Some(dialogs::form(dialogs::Form {
        theme,
        title: "Session settings".into(),
        subtitle: "Where counter sales are posted. A session opens on the terminal at the first charge.".into(),
        fields,
        errors: Vec::new(),
        cancel: Message::ToggleSettings,
        save_label: "Done".into(),
        on_save: Message::ToggleSettings,
    }))
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    let mut notes = column![].spacing(spacing::SPACE_6);
    if let Some(message) = &state.message {
        notes = notes.push(text(message.clone()).color(theme.positive_front()));
    }
    if let Some(error) = &state.error {
        notes = notes.push(text(error.clone()).color(theme.negative_front()));
    }
    let body = responsive(move |size| {
        let side = column![transaction(state, theme)].spacing(spacing::SPACE_16);
        let layout: Element<'_, Message> = if size.width < POS_STACK_BELOW {
            scrollable(
                column![toolbar(state, theme), product_cards(state, theme, size.width), side]
                    .spacing(spacing::SPACE_16),
            )
            .height(Length::Fill)
            .into()
        } else {
            let grid_width = size.width - pos_counter::PANEL_WIDTH - pos_counter::COLUMN_GAP;
            row![
                column![
                    toolbar(state, theme),
                    scrollable(container(product_cards(state, theme, grid_width - spacing::SPACE_16)).padding(iced::Padding { right: spacing::SPACE_16, ..iced::Padding::ZERO })).height(Length::Fill),
                ]
                .spacing(spacing::SPACE_16)
                .width(Length::Fill)
                .height(Length::Fill),
                scrollable(side).width(Length::Fixed(pos_counter::PANEL_WIDTH)).height(Length::Fill),
            ]
            .spacing(pos_counter::COLUMN_GAP)
            .height(Length::Fill)
            .into()
        };
        layout
    });
    column![
        container(list_page::title_block(theme, "Point of Sale", "Quick counter sales."))
            .padding(iced::Padding { left: spacing::LG, right: spacing::LG, ..iced::Padding::ZERO }),
        container(notes).padding(iced::Padding { left: spacing::LG, right: spacing::LG, ..iced::Padding::ZERO }),
        container(body)
            .padding(iced::Padding { top: 0.0, right: spacing::LG, bottom: spacing::LG, left: spacing::LG })
            .height(Length::Fill),
    ]
    .into()
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::accounting::accounting_rules::AccountType;
    use crate::backend::accounting::chart_of_accounts::Account;
    use crate::backend::core::roles::Role;
    use crate::backend::core::users::User;
    use crate::backend::inventory::warehouses::Warehouse;
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::accounting_repository::{self, AccountingRepository};
    use crate::backend::repositories::inventory_repository::{self, InventoryRepository};
    use crate::backend::repositories::organization_repository::{self, OrganizationRepository};
    use crate::backend::repositories::sales_repository::{self, SalesRepository};
    use crate::backend::repositories::user_repository::{self, UserRepository};
    use crate::database::database::Database;
    use std::path::PathBuf;

    fn ctx_with_terminal_product_and_accounts() -> (Ctx, Choice, Choice, Choice, Choice) {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(organization_repository::MIGRATIONS)
            .unwrap();
        db.run_migrations(user_repository::MIGRATIONS).unwrap();
        db.run_migrations(accounting_repository::MIGRATIONS)
            .unwrap();
        db.run_migrations(crate::backend::audit::audit_logs::MIGRATIONS)
            .unwrap();
        db.run_migrations(inventory_repository::MIGRATIONS).unwrap();
        db.run_migrations(sales_repository::MIGRATIONS).unwrap();

        let org_repo = OrganizationRepository::new(db.clone());
        let company_id = org_repo
            .create_company(&Company::new("Acme Trading Co", "USD"))
            .unwrap()
            .id
            .unwrap();

        let user_repo = UserRepository::new(db.clone());
        let role = user_repo.create_role(&Role::new("Cashier")).unwrap();
        let cashier = user_repo
            .create_user(&User::new(
                "cashier",
                "Cashier One",
                "hash",
                role.id.unwrap(),
            ))
            .unwrap();

        let inventory_repo = InventoryRepository::new(db.clone());
        let warehouse = inventory_repo
            .create_warehouse(&Warehouse::new(company_id, "Main Warehouse", "MAIN"))
            .unwrap();
        let product = inventory_repo
            .create_product(&crate::backend::inventory::products::Product::new(
                company_id, "WIDGET-1", "Widget",
            ))
            .unwrap();

        db.with_connection(|c| {
            c.execute(
                "INSERT INTO stock_movements(company_id,product_id,warehouse_id,movement_date,movement_type,quantity_delta,reference) VALUES (?,1,1,'2026-01-01','opening_stock','5','opening')",
                [company_id],
            )?;
            Ok(())
        })
        .unwrap();
        let accounting_repo = AccountingRepository::new(db.clone());
        accounting_repo
            .create_fiscal_period(
                &crate::backend::accounting::fiscal_periods::FiscalPeriod::new(
                    company_id,
                    "Open Period",
                    chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                    chrono::NaiveDate::from_ymd_opt(2030, 12, 31).unwrap(),
                ),
            )
            .unwrap();
        let revenue = accounting_repo
            .create_account(&Account::new(
                company_id,
                "4000",
                "Sales Revenue",
                AccountType::Revenue,
            ))
            .unwrap();
        let cash = accounting_repo
            .create_account(&Account::new(
                company_id,
                "1000",
                "Cash",
                AccountType::Asset,
            ))
            .unwrap();

        let sales_repo = SalesRepository::new(db.clone());
        let terminal = sales_repo
            .create_terminal(&Terminal::new(
                company_id,
                warehouse.id.unwrap(),
                "Front Counter",
            ))
            .unwrap();

        let ctx = Ctx {
            db,
            company_id,
            current_user_id: cashier.id,
            export_dir: PathBuf::from("."),
            uploads_dir: PathBuf::from("."),
        };
        let terminal_choice = Choice {
            id: terminal.id.unwrap(),
            label: terminal.name.clone(),
        };
        let product_choice = Choice {
            id: product.id.unwrap(),
            label: product.name.clone(),
        };
        let revenue_choice = Choice {
            id: revenue.id.unwrap(),
            label: "4000 - Sales Revenue".into(),
        };
        let cash_choice = Choice {
            id: cash.id.unwrap(),
            label: "1000 - Cash".into(),
        };
        (
            ctx,
            terminal_choice,
            product_choice,
            revenue_choice,
            cash_choice,
        )
    }

    #[test]
    fn selecting_a_different_terminal_clears_any_open_session() {
        let (ctx, terminal, ..) = ctx_with_terminal_product_and_accounts();
        let mut state = State {
            open_session_id: Some(42),
            ..Default::default()
        };

        update(
            &mut state,
            Message::TerminalSelected(terminal.clone()),
            &ctx,
        );

        assert_eq!(state.terminal, Some(terminal));
        assert!(state.open_session_id.is_none());
    }

    #[test]
    fn opening_a_session_without_a_terminal_sets_an_error() {
        let (ctx, ..) = ctx_with_terminal_product_and_accounts();
        let mut state = State::default();

        update(&mut state, Message::OpenSession, &ctx);

        assert_eq!(state.error.as_deref(), Some("choose a terminal first"));
    }

    #[test]
    fn opening_a_session_with_a_terminal_chosen_succeeds() {
        let (ctx, terminal, ..) = ctx_with_terminal_product_and_accounts();
        let mut state = State {
            terminal: Some(terminal),
            ..Default::default()
        };

        update(&mut state, Message::OpenSession, &ctx);

        assert!(state.error.is_none());
        assert!(state.open_session_id.is_some());
        assert_eq!(state.message.as_deref(), Some("Session opened."));
    }

    fn state_with_a_session(ctx: &Ctx, terminal: Choice, revenue: Choice, cash: Choice) -> State {
        let mut state = load(ctx);
        state.terminal = Some(terminal);
        state.revenue_account = Some(revenue);
        state.cash_account = Some(cash);
        update(&mut state, Message::OpenSession, ctx);
        state
    }

    #[test]
    fn products_become_tiles_that_fill_the_cart() {
        let (ctx, terminal, product, revenue, cash) = ctx_with_terminal_product_and_accounts();
        let mut state = state_with_a_session(&ctx, terminal, revenue, cash);
        assert_eq!(state.tiles.len(), 1);
        assert_eq!(state.tiles[0].id, product.id);
        update(&mut state, Message::AddToCart(product.id), &ctx);
        update(&mut state, Message::AddToCart(product.id), &ctx);
        assert_eq!(state.cart.len(), 1);
        assert_eq!(state.cart[0].quantity, 2);
        update(&mut state, Message::Decrease(0), &ctx);
        assert_eq!(state.cart[0].quantity, 1);
        update(&mut state, Message::Decrease(0), &ctx);
        assert!(state.cart.is_empty(), "going below one removes the line");
    }

    #[test]
    fn category_filter_narrows_products() {
        let (ctx, ..) = ctx_with_terminal_product_and_accounts();
        let mut state = load(&ctx);
        // Category filter.
        state.tiles[0].category = "Hardware".into();
        update(&mut state, Message::CategoryPicked(Some("Garden".into())), &ctx);
        assert!(state.visible_tiles().is_empty());
        update(&mut state, Message::CategoryPicked(Some("Hardware".into())), &ctx);
        assert_eq!(state.visible_tiles().len(), 1);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
    }

    #[test]
    fn the_promo_takes_its_percentage_off_the_subtotal() {
        let (ctx, _, product, ..) = ctx_with_terminal_product_and_accounts();
        let mut state = load(&ctx);
        state.tiles[0].price = Decimal::from(200);
        update(&mut state, Message::TaxRateChanged("0".into()), &ctx);
        update(&mut state, Message::AddToCart(product.id), &ctx);
        update(&mut state, Message::Increase(0), &ctx);
        assert_eq!(state.subtotal(), Decimal::from(400));
        update(&mut state, Message::PromoSelected(3), &ctx);
        assert_eq!(state.discount(), Decimal::from(60));
        assert_eq!(state.total(), Decimal::from(340));
    }

    #[test]
    fn charging_without_a_session_or_with_an_empty_cart_is_refused() {
        let (ctx, terminal, product, revenue, cash) = ctx_with_terminal_product_and_accounts();
        let mut state = load(&ctx);
        state.revenue_account = None;
        update(&mut state, Message::Charge, &ctx);
        assert!(state.error.as_deref().unwrap().contains("Session settings"));
        let mut state = state_with_a_session(&ctx, terminal, revenue, cash);
        update(&mut state, Message::Charge, &ctx);
        assert_eq!(state.error.as_deref(), Some("the cart is empty"));
        update(&mut state, Message::AddToCart(product.id), &ctx);
        assert!(!state.cart.is_empty());
    }

    #[test]
    fn charging_a_cart_posts_the_sale_and_empties_it() {
        let (ctx, terminal, product, revenue, cash) = ctx_with_terminal_product_and_accounts();
        let mut state = state_with_a_session(&ctx, terminal, revenue, cash);
        state.tiles[0].price = Decimal::from(50);
        update(&mut state, Message::TaxRateChanged("0".into()), &ctx);
        update(&mut state, Message::AddToCart(product.id), &ctx);
        update(&mut state, Message::Increase(0), &ctx);
        update(&mut state, Message::MethodSelected(PaymentMethod::Cash), &ctx);
        update(&mut state, Message::Charge, &ctx);
        assert_eq!(state.error, None);
        assert!(state.message.as_deref().unwrap().contains("rung up for 100"));
        assert!(state.cart.is_empty());
    }

    #[test]
    fn the_point_of_sale_page_builds_in_both_themes_with_and_without_a_cart() {
        let (ctx, _, product, ..) = ctx_with_terminal_product_and_accounts();
        for theme in [Theme::Light, Theme::Dark] {
            let mut state = load(&ctx);
            let _: Element<'_, Message> = view(&state, theme);
            update(&mut state, Message::AddToCart(product.id), &ctx);
            let _: Element<'_, Message> = view(&state, theme);
        }
    }

    #[test]
    fn tax_is_posted_as_its_own_line_when_an_account_is_chosen() {
        let (ctx, terminal, product, revenue, cash) = ctx_with_terminal_product_and_accounts();
        let mut state = state_with_a_session(&ctx, terminal, revenue.clone(), cash);
        state.tiles[0].price = Decimal::from(100);
        update(&mut state, Message::AddToCart(product.id), &ctx);
        update(&mut state, Message::TaxRateChanged("10".into()), &ctx);
        assert_eq!(state.tax(), Decimal::from(10));
        assert_eq!(state.total(), Decimal::from(110));
        update(&mut state, Message::Charge, &ctx);
        assert!(state.error.as_deref().unwrap().contains("Output Tax"), "{:?}", state.error);
        // The revenue account doubles as the tax account in this test chart.
        update(&mut state, Message::TaxAccountSelected(revenue), &ctx);
        update(&mut state, Message::Charge, &ctx);
        assert_eq!(state.error, None);
        let entries = crate::backend::repositories::accounting_repository::AccountingRepository::new(ctx.db.clone())
            .list_transactions_for_company(ctx.company_id)
            .unwrap();
        let sale = &entries[0];
        assert!(sale.lines.iter().any(|l| l.description.as_deref() == Some("Output tax") && l.credit == Decimal::from(10)));
        assert_eq!(sale.total_debits(), Decimal::from(110));
    }

    #[test]
    fn a_sale_is_refused_when_stock_is_short_and_stock_falls_when_it_goes_through() {
        let (ctx, terminal, product, revenue, cash) = ctx_with_terminal_product_and_accounts();
        let mut state = state_with_a_session(&ctx, terminal, revenue, cash);
        state.tiles[0].price = Decimal::from(10);
        update(&mut state, Message::TaxRateChanged("0".into()), &ctx);
        for _ in 0..6 {
            update(&mut state, Message::AddToCart(product.id), &ctx);
        }
        update(&mut state, Message::Charge, &ctx);
        assert!(state.error.as_deref().unwrap().contains("Not enough stock"), "{:?}", state.error);
        assert_eq!(state.cart[0].quantity, 6, "the cart is kept so the cashier can fix it");
        update(&mut state, Message::Decrease(0), &ctx);
        update(&mut state, Message::Charge, &ctx);
        assert_eq!(state.error, None);
        let hand: Decimal = ctx
            .db
            .with_connection(|c| {
                let mut q = c.prepare("SELECT quantity_delta FROM stock_movements WHERE product_id=1")?;
                let total: Decimal = q
                    .query_map([], |r| r.get::<_, String>(0))?
                    .filter_map(Result::ok)
                    .filter_map(|t| t.parse::<Decimal>().ok())
                    .sum();
                Ok(total)
            })
            .unwrap();
        assert_eq!(hand, Decimal::ZERO, "5 in stock, 5 sold");
        update(&mut state, Message::AddToCart(product.id), &ctx);
        update(&mut state, Message::Charge, &ctx);
        assert!(state.error.is_some(), "nothing left to sell");
    }
    #[test]
    fn terminals_and_products_are_listed_whatever_their_names_are() {
        let (ctx, terminal, product, ..) = ctx_with_terminal_product_and_accounts();
        // A terminal on a warehouse with an unrelated name, and an item with a
        // name that has nothing to do with shops: nothing is filtered by name.
        let other = crate::backend::repositories::inventory_repository::InventoryRepository::new(ctx.db.clone())
            .create_warehouse(&Warehouse::new(ctx.company_id, "Zzz Depot", "ZZ"))
            .unwrap();
        crate::backend::repositories::sales_repository::SalesRepository::new(ctx.db.clone())
            .create_terminal(&Terminal::new(ctx.company_id, other.id.unwrap(), "Back room till"))
            .unwrap();
        let state = load(&ctx);
        assert_eq!(state.terminals.len(), 2);
        assert!(state.terminals.contains(&terminal));
        assert!(state.tiles.iter().any(|t| t.id == product.id));
        assert!(!state.tiles.is_empty());
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
    }

    #[test]
    fn session_settings_dialog_builds_and_load_picks_defaults() {
        let (ctx, ..) = ctx_with_terminal_product_and_accounts();
        let mut state = load(&ctx);
        assert!(state.terminal.is_some(), "the first terminal is chosen by default");
        assert!(overlay(&state, Theme::Light).is_none());
        update(&mut state, Message::ToggleSettings, &ctx);
        for theme in [Theme::Light, Theme::Dark] {
            assert!(overlay(&state, theme).is_some());
        }
        update(&mut state, Message::ToggleSettings, &ctx);
        assert!(!state.settings_open);
    }
}
