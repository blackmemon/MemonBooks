//! The five ledger reports: Cash Flow Statement, Customer Ledger, Vendor
//! Ledger, Bank Book and Account Statement. One page with the pickers each
//! needs (an account or a party, and a date range), over the shared table.

use iced::widget::{column, row, text};
use iced::{Alignment, Element};

use crate::backend::accounting::accounting_rules::AccountType;
use crate::backend::reports::document_reports::ReportTable;
use crate::backend::reports::ledger_reports::{self, FlowAccount};
use crate::backend::repositories::accounting_repository::AccountingRepository;
use crate::backend::services::document_service::DocumentService;
use crate::backend::transactions::documents::Kind;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::card_blocks;
use crate::frontend::components::{calendar, datepicker, dropdown, spacing};
use crate::frontend::views::reports::report_page::{self, Export};
use crate::frontend::views::workflows::workflow_view::load_links;
use crate::frontend::views::Ctx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    GeneralLedger,
    CashFlow,
    CustomerLedger,
    VendorLedger,
    BankBook,
    AccountStatement,
}

pub const REPORTS: [(&str, Which); 6] = [
    ("General Ledger", Which::GeneralLedger),
    ("Cash Flow Statement", Which::CashFlow),
    ("Customer Ledger", Which::CustomerLedger),
    ("Vendor Ledger", Which::VendorLedger),
    ("Bank Book", Which::BankBook),
    ("Account Statement", Which::AccountStatement),
];

pub fn which(name: &str) -> Option<Which> {
    REPORTS.iter().find(|(n, _)| *n == name).map(|(_, w)| *w)
}

impl Default for State {
    fn default() -> Self {
        Self {
            which: Which::CashFlow,
            accounts: Vec::new(),
            openings: std::collections::HashMap::new(),
            customers: Vec::new(),
            party_openings: std::collections::HashMap::new(),
            vendors: Vec::new(),
            choice: None,
            from: String::new(),
            to: String::new(),
            picker: datepicker::State::default(),
            table: None,
            error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct State {
    pub which: Which,
    pub accounts: Vec<(i64, String, AccountType)>,
    /// Each account's opening balance, on its normal side.
    pub openings: std::collections::HashMap<i64, rust_decimal::Decimal>,
    pub customers: Vec<String>,
    /// Each customer's (`C:name`) and vendor's (`V:name`) opening balance.
    pub party_openings: std::collections::HashMap<String, rust_decimal::Decimal>,
    pub vendors: Vec<String>,
    pub choice: Option<String>,
    pub from: String,
    pub to: String,
    pub picker: datepicker::State,
    pub table: Option<ReportTable>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Choice(String),
    From(String),
    To(String),
    /// Opens (or closes) the From (0) or To (1) calendar.
    Picker(usize),
    PickerShift(i32),
    /// A day chosen (or cleared) in the calendar of field 0 or 1.
    Pick(usize, Option<chrono::NaiveDate>),
    /// Export CSV / Download PDF (the shell writes the file).
    Export(Export),
}

fn is_cash(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("cash") || n.contains("bank")
}

pub fn load(ctx: &Ctx, which: Which) -> State {
    let all = AccountingRepository::new(ctx.db.clone()).list_accounts_for_company(ctx.company_id).unwrap_or_default();
    let openings = all.iter().filter_map(|a| a.id.map(|id| (id, a.opening_balance))).collect();
    let accounts = all
        .into_iter()
        .filter_map(|a| a.id.map(|id| (id, format!("{} {}", a.account_code, a.account_name), a.account_type)))
        .collect();
    let links = load_links(ctx);
    let names = |list: &[String]| {
        list.iter()
            .map(|s| s.split_once(" · ").map_or(s.clone(), |(_, n)| n.to_string()))
            .collect::<Vec<_>>()
    };
    let mut state = State {
        which,
        accounts,
        openings,
        customers: names(&links.customers),
        party_openings: {
            let parties = crate::backend::repositories::party_repository::PartyRepository::new(ctx.db.clone());
            let mut openings = std::collections::HashMap::new();
            for c in parties.list_customers_for_company(ctx.company_id).unwrap_or_default() {
                openings.insert(format!("C:{}", c.name), c.opening_balance);
            }
            for v in parties.list_vendors_for_company(ctx.company_id).unwrap_or_default() {
                openings.insert(format!("V:{}", v.name), v.opening_balance);
            }
            openings
        },
        vendors: names(&links.vendors),
        choice: None,
        from: String::new(),
        to: String::new(),
        picker: datepicker::State::default(),
        table: None,
        error: None,
    };
    state.choice = default_choice(&state);
    rebuild(&mut state, ctx);
    state
}

/// The artifact preselects the first account, party or (for the Bank Book)
/// the second bank account.
fn default_choice(state: &State) -> Option<String> {
    let options = choices(state);
    let at = if state.which == Which::BankBook && options.len() > 1 { 1 } else { 0 };
    options.get(at).cloned()
}

/// What stands under the report's title: the chosen account or party.
pub fn subtitle(state: &State) -> String {
    match (&state.choice, state.which) {
        (Some(c), Which::CustomerLedger | Which::VendorLedger) => c.clone(),
        (Some(c), _) => c.replacen(' ', " · ", 1),
        (None, _) => String::new(),
    }
}

/// Choices offered by the page: parties for a ledger, accounts for a statement
/// (cash and bank accounts only for the Bank Book).
pub fn choices(state: &State) -> Vec<String> {
    match state.which {
        Which::CustomerLedger => state.customers.clone(),
        Which::VendorLedger => state.vendors.clone(),
        Which::BankBook => state.accounts.iter().filter(|(_, n, _)| is_cash(n)).map(|(_, n, _)| n.clone()).collect(),
        Which::AccountStatement | Which::GeneralLedger => state.accounts.iter().map(|(_, n, _)| n.clone()).collect(),
        Which::CashFlow => Vec::new(),
    }
}

fn rebuild(state: &mut State, ctx: &Ctx) {
    state.error = None;
    let (from, to) = match (ledger_reports::date_box(&state.from), ledger_reports::date_box(&state.to)) {
        (Ok(f), Ok(t)) => (f, t),
        (Err(e), _) | (_, Err(e)) => {
            state.error = Some(e);
            return;
        }
    };
    let accounting = AccountingRepository::new(ctx.db.clone());
    let docs = DocumentService::new(ctx.db.clone());
    state.table = match state.which {
        Which::CashFlow => {
            let entries = accounting.list_transactions_for_company(ctx.company_id).unwrap_or_default();
            let flow: Vec<FlowAccount> = state
                .accounts
                .iter()
                .map(|(id, name, kind)| FlowAccount {
                    id: *id,
                    name: name.split_once(' ').map_or(name.clone(), |(_, n)| n.to_string()),
                    kind: *kind,
                    is_cash: is_cash(name),
                    opening: state.openings.get(id).copied().unwrap_or_default(),
                })
                .collect();
            Some(ledger_reports::cash_flow(&entries, &flow, from, to))
        }
        Which::CustomerLedger | Which::VendorLedger => state.choice.as_ref().map(|party| {
            let customer = state.which == Which::CustomerLedger;
            let mut all = Vec::new();
            let kinds: &[Kind] = if customer {
                &[Kind::SaleInvoice, Kind::SaleReturn, Kind::CashReceipt, Kind::BankReceipt]
            } else {
                &[Kind::PurchaseInvoice, Kind::PurchaseReturn, Kind::CashPayment, Kind::BankPayment]
            };
            for kind in kinds {
                all.extend(docs.list(ctx.company_id, *kind).unwrap_or_default());
            }
            ledger_reports::party_ledger(customer, party, state.party_openings.get(&format!("{}:{party}", if customer { "C" } else { "V" })).copied().unwrap_or_default(), &all)
        }),
        Which::BankBook | Which::AccountStatement | Which::GeneralLedger => state.choice.as_ref().and_then(|label| {
            let (id, _, kind) = state.accounts.iter().find(|(_, n, _)| n == label)?;
            let normal = kind.normal_balance();
            let entries = accounting.list_transactions_for_company(ctx.company_id).unwrap_or_default();
            let title = match state.which {
                Which::BankBook => "Bank Book",
                Which::GeneralLedger => "General Ledger",
                _ => "Account Statement",
            };
            Some(ledger_reports::account_statement(title, &entries, *id, normal, state.openings.get(id).copied().unwrap_or_default(), from, to))
        }),
    };
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::Choice(choice) => state.choice = Some(choice),
        Message::From(from) => state.from = from,
        Message::To(to) => state.to = to,
        Message::Picker(which) => {
            let current = if which == 0 { state.from.clone() } else { state.to.clone() };
            state.picker.toggle(which, &current);
            return;
        }
        Message::PickerShift(delta) => {
            state.picker.shift(delta);
            return;
        }
        Message::Pick(which, date) => {
            state.picker.close();
            let text = datepicker::text_of(date);
            if which == 0 {
                state.from = text;
            } else {
                state.to = text;
            }
        }
        Message::Export(_) => return,
    }
    rebuild(state, ctx);
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    let mut fields = row![].spacing(spacing::SPACE_16).align_y(Alignment::Start);
    let options = choices(state);
    let has_choice = !options.is_empty();
    if has_choice {
        fields = fields.push(card_blocks::field(theme, kind(state), dropdown::form_select(theme, options, state.choice.clone(), Message::Choice).into(), 2));
    }
    for (which, label, value) in [(0usize, "From", &state.from), (1, "To", &state.to)] {
        let open = state.picker.open == Some(which);
        let mut body = column![datepicker::field(theme, value, open, Message::Picker(which))].spacing(spacing::SPACE_6);
        if open {
            body = body.push(datepicker::panel(theme, state.picker, calendar::parse(value), Message::PickerShift, move |d| Message::Pick(which, d)));
        }
        fields = fields.push(card_blocks::field(theme, label, body.into(), 1));
    }
    let title = if !has_choice { "Period".to_string() } else { format!("Choose {}", kind(state).to_lowercase()) };
    let mut content = column![card_blocks::card(theme, &title, "", fields.into())].spacing(spacing::SPACE_16);
    if let Some(error) = &state.error {
        content = content.push(text(error.clone()).color(theme.negative_front()));
    }
    content = match &state.table {
        Some(table) => content.push(report_page::panel(theme, table, &subtitle(state), Message::Export)),
        None => content.push(report_page::note(theme, "Choose above to build the report.".into())),
    };
    content.into()
}

/// What the picker chooses (`Account`, `Bank account`, `Customer`, `Vendor`).
fn kind(state: &State) -> &'static str {
    match state.which {
        Which::CustomerLedger => "Customer",
        Which::VendorLedger => "Vendor",
        Which::BankBook => "Bank account",
        _ => "Account",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::database::Database;
    use std::path::PathBuf;

    fn ctx() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        db.with_connection(|c| {
            c.execute("INSERT INTO companies(name, base_currency_code) VALUES ('A','PKR')", [])?;
            Ok(())
        })
        .unwrap();
        Ctx {
            db,
            company_id: 1,
            current_user_id: None,
            export_dir: PathBuf::from("."),
            uploads_dir: PathBuf::from("."),
        }
    }

    #[test]
    fn the_six_reports_are_named_as_in_the_artifact() {
        let names: Vec<&str> = REPORTS.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, vec!["General Ledger", "Cash Flow Statement", "Customer Ledger", "Vendor Ledger", "Bank Book", "Account Statement"]);
        assert_eq!(which("Bank Book"), Some(Which::BankBook));
        assert_eq!(which("Sales Summary"), None);
    }

    #[test]
    fn every_ledger_report_builds_in_both_themes_and_rejects_a_bad_date() {
        let ctx = ctx();
        for (_, which) in REPORTS {
            let mut state = load(&ctx, which);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
            }
            update(&mut state, Message::From("never".into()), &ctx);
            assert!(state.error.is_some());
            update(&mut state, Message::From(String::new()), &ctx);
            assert!(state.error.is_none());
        }
    }

    #[test]
    fn cash_flow_builds_without_choosing_anything() {
        let state = load(&ctx(), Which::CashFlow);
        assert_eq!(state.table.as_ref().unwrap().title, "Cash Flow Statement");
    }
}
