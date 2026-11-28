use super::{bank_accounts_view, chart_of_accounts_view, customers_view};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::dropdown;
use crate::frontend::components::spacing;
use crate::frontend::views::accounting::maintain::vendors_view;
use crate::frontend::views::Ctx;
use iced::widget::pick_list;
use iced::{Element, Length};

/// The five record types grouped behind the sidebar's "Maintain" entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    ChartOfAccounts,
    Vendors,
    BankAccounts,
    Customers,
}

pub const SECTIONS: [Section; 4] = [
    Section::ChartOfAccounts,
    Section::Vendors,
    Section::BankAccounts,
    Section::Customers,
];

impl std::fmt::Display for Section {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Section::ChartOfAccounts => "Chart of Account",
            Section::Vendors => "Vendor",
            Section::BankAccounts => "Bank Accounts",
            Section::Customers => "Customers",
        })
    }
}

#[derive(Debug, Default)]
pub struct State {
    selected: Section,
    chart_of_accounts: chart_of_accounts_view::State,
    vendors: vendors_view::State,
    bank_accounts: bank_accounts_view::State,
    customers: customers_view::State,
}

impl State {
    /// The first customer's id (the screenshot tool opens it).
    pub fn first_customer_id(&self) -> Option<i64> {
        self.customers.first_id()
    }

    /// The first bank account's id (the screenshot tool opens it).
    /// The first account's id (the screenshot tool opens it).
    pub fn first_coa_id(&self) -> Option<i64> {
        self.chart_of_accounts.first_id()
    }

    pub fn first_bank_id(&self) -> Option<i64> {
        self.bank_accounts.first_id()
    }

    /// The first vendor's id (the screenshot tool opens it).
    pub fn first_vendor_id(&self) -> Option<i64> {
        self.vendors.first_id()
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Select(Section),
    ChartOfAccounts(chart_of_accounts_view::Message),
    Vendors(vendors_view::Message),
    BankAccounts(bank_accounts_view::Message),
    Customers(customers_view::Message),
}

pub fn load(ctx: &Ctx) -> State {
    let mut state = State::default();
    let selected = state.selected;
    load_section(&mut state, selected, ctx);
    state
}

fn load_section(state: &mut State, section: Section, ctx: &Ctx) {
    match section {
        Section::ChartOfAccounts => state.chart_of_accounts = chart_of_accounts_view::load(ctx),
        Section::Vendors => state.vendors = vendors_view::load(ctx),
        Section::BankAccounts => state.bank_accounts = bank_accounts_view::load(ctx),
        Section::Customers => state.customers = customers_view::load(ctx),
    }
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::Select(section) => {
            state.selected = section;
            load_section(state, section, ctx);
        }
        Message::ChartOfAccounts(inner) => {
            chart_of_accounts_view::update(&mut state.chart_of_accounts, inner, ctx)
        }
        Message::Vendors(inner) => vendors_view::update(&mut state.vendors, inner, ctx),
        Message::BankAccounts(inner) => {
            bank_accounts_view::update(&mut state.bank_accounts, inner, ctx)
        }
        Message::Customers(inner) => customers_view::update(&mut state.customers, inner, ctx),
    }
}

/// The layer over the page for the open section (drawers and dialogs).
pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    match state.selected {
        Section::Customers => customers_view::overlay(&state.customers, theme).map(|e| e.map(Message::Customers)),
        Section::ChartOfAccounts => chart_of_accounts_view::overlay(&state.chart_of_accounts, theme).map(|e| e.map(Message::ChartOfAccounts)),
        Section::BankAccounts => bank_accounts_view::overlay(&state.bank_accounts, theme).map(|e| e.map(Message::BankAccounts)),
        Section::Vendors => vendors_view::overlay(&state.vendors, theme).map(|e| e.map(Message::Vendors)),
    }
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    let selected = state.selected;
    let switcher = move || -> Element<'_, Message> {
        pick_list(SECTIONS, Some(selected), Message::Select)
            .style(dropdown::style(theme))
            .menu_style(dropdown::dropdown_menu(theme))
            .padding(spacing::SM)
            .width(Length::Fixed(220.0))
            .into()
    };

    match state.selected {
        Section::ChartOfAccounts => chart_of_accounts_view::page_header_view_with_switcher(
            &state.chart_of_accounts,
            theme,
            switcher(),
            Message::ChartOfAccounts,
        ),
        Section::Vendors => vendors_view::page_header_view_with_switcher(
            &state.vendors,
            theme,
            switcher(),
            Message::Vendors,
        ),
        Section::BankAccounts => bank_accounts_view::page_header_view_with_switcher(
            &state.bank_accounts,
            theme,
            switcher(),
            Message::BankAccounts,
        ),
        Section::Customers => customers_view::page_header_view_with_switcher(
            &state.customers,
            theme,
            switcher(),
            Message::Customers,
        ),
    }
}
