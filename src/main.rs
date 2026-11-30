// Application entry point -- Iced application foundation
// (Development Order step 1), now wired to real views module-by-module
// (Development Order step 19).
//
// Views route all data access through backend/services/*.rs, per
// Architecture Rules (Section 3: "Iced View -> Service -> Repository ->
// Database"). This file itself is the composition root -- it still
// talks to repositories directly for one-time bootstrap (creating the
// default company/admin before any session exists to route a service
// call through), which is the same exception every service's own
// constructor makes.

use std::path::PathBuf;

use chrono::{Datelike, Utc};

use iced::widget::{column, container, row};
use iced::{Element, Length, Task};

use memonbooks::backend::accounting::fiscal_periods::FiscalPeriod;
use memonbooks::backend::core::auth::passwords::hash_password;
use memonbooks::backend::core::logging;
use memonbooks::backend::core::roles::Role;
use memonbooks::backend::core::users::User;
use memonbooks::backend::organization::companies::Company;
use memonbooks::backend::repositories::accounting_repository::AccountingRepository;
use memonbooks::backend::repositories::organization_repository::OrganizationRepository;
use memonbooks::backend::repositories::user_repository::UserRepository;
use memonbooks::configs::app::AppConfig;
use memonbooks::configs::{font_scale_preference, theme_preference};
use memonbooks::database::database::Database;
use memonbooks::frontend::components::colors::Theme;
use memonbooks::frontend::components::font_scale::{self, FontScale};
use memonbooks::frontend::components::sidebar::{self, NavEntry, NavGroup};
use memonbooks::frontend::components::{
    appearance, confirmation, fonts, icons, list_page, notification as toast, spacing, tabs, topbar,
};
use memonbooks::frontend::views::accounting::general_ledger_view;
use memonbooks::backend::master_lists::ListKind;
use memonbooks::backend::transactions::documents::Kind;
use memonbooks::frontend::views::search::advanced_search_view;
use memonbooks::frontend::views::setup::master_list_view;
use memonbooks::frontend::views::accounting::maintain::maintain_view::{self, Section};
use memonbooks::frontend::views::workflows::workflow_view;
use memonbooks::frontend::views::accounting::trial_balance_view;
use memonbooks::frontend::views::setup::setup_lists_view;
use memonbooks::frontend::views::auth::{login_view, password_change_view};
use memonbooks::frontend::views::dashboard::dashboard_view;
use memonbooks::frontend::views::accounting::maintain::{bank_accounts_view, chart_of_accounts_view, customers_view, vendors_view};
use memonbooks::frontend::views::hr::hr_admin_view;
use memonbooks::frontend::views::inventory::warehouses_view;
use memonbooks::frontend::views::inventory::{items_view, lists_view};
use memonbooks::frontend::views::pos::pos_view;
use memonbooks::backend::reports::document_reports::ReportTable;
use memonbooks::frontend::views::reports::{document_report_view, ledger_report_view, report_page, reports_view};
use memonbooks::frontend::views::settings::{
    companies_view, settings_view, system_settings_view, users_view,
};
use memonbooks::frontend::views::Ctx;

/// First run: no companies exist yet. Creates one and an open fiscal
/// period covering the current year, so the rest of the app has
/// somewhere to post to immediately. Not a real onboarding wizard --
/// that's future work -- but enough for the app to be usable today.
fn ensure_default_company(db: &Database) -> i64 {
    let org_repo = OrganizationRepository::new(db.clone());
    if let Ok(companies) = org_repo.list_companies() {
        if let Some(company) = companies.into_iter().next() {
            return company.id.expect("persisted company must have an id");
        }
    }

    let company = org_repo
        .create_company(&Company::new("My Company", "USD"))
        .expect("failed to create default company");
    let company_id = company.id.expect("persisted company must have an id");

    let today = Utc::now().date_naive();
    let year_start = chrono::NaiveDate::from_ymd_opt(today.year(), 1, 1).unwrap_or(today);
    let year_end = chrono::NaiveDate::from_ymd_opt(today.year(), 12, 31).unwrap_or(today);
    let accounting_repo = AccountingRepository::new(db.clone());
    accounting_repo
        .create_fiscal_period(&FiscalPeriod::new(
            company_id,
            format!("FY{}", today.year()),
            year_start,
            year_end,
        ))
        .expect("failed to create default fiscal period");

    company_id
}

/// First run: no users exist yet, so nobody could log in at all. Creates
/// an Administrator role with every known permission and a single admin
/// account with a freshly-generated password, logged once (not printed
/// to a UI) so it isn't a silently-shipped hardcoded credential -- the
/// operator is expected to read it from the log and change it.
fn ensure_default_admin(db: &Database) {
    use rand::Rng;

    let user_repo = UserRepository::new(db.clone());
    if matches!(user_repo.list_roles(), Ok(roles) if !roles.is_empty()) {
        return;
    }

    let mut admin_role = Role::new("Administrator");
    admin_role.permissions = memonbooks::backend::core::permissions::KNOWN_PERMISSIONS
        .iter()
        .map(|p| p.to_string())
        .collect();
    let role = user_repo
        .create_role(&admin_role)
        .expect("failed to create default administrator role");

    let password: String = rand::thread_rng()
        .sample_iter(rand::distributions::Alphanumeric)
        .take(16)
        .map(char::from)
        .collect();
    let password_hash = hash_password(&password).expect("failed to hash default admin password");
    let mut user = User::new(
        "admin",
        "Administrator",
        password_hash,
        role.id.expect("persisted role must have an id"),
    );
    user.must_change_password = true;
    user_repo
        .create_user(&user)
        .expect("failed to create default admin user");

    log::warn!("No users existed yet -- created a default administrator account.");
    log::warn!("Username: admin");
    log::warn!("Password: {password}");
    log::warn!("Log in and change this password as soon as possible.");
}

/// Temporary development startup session: open the app directly as an
/// active user while authentication UI is being finalized. An active user
/// who may manage users (an administrator) is preferred, so Settings opens
/// with Users & Roles; otherwise the first active user.
fn load_startup_user(db: &Database) -> User {
    let users = UserRepository::new(db.clone()).list_users().expect("failed to load startup user");
    let auth = memonbooks::backend::services::auth_service::AuthService::new(db.clone());
    pick_startup_user(users, |user| auth.has_permission(user, "users.manage").unwrap_or(false))
        .expect("no active user available for startup session")
}

/// The startup user among `users`: the first active one who `is_admin`,
/// else the first active one. The password-change flag is cleared.
fn pick_startup_user(users: Vec<User>, is_admin: impl Fn(&User) -> bool) -> Option<User> {
    let active: Vec<User> = users.into_iter().filter(|user| user.is_active).collect();
    let index = active.iter().position(&is_admin).or(if active.is_empty() { None } else { Some(0) })?;
    let mut user = active.into_iter().nth(index)?;
    user.must_change_password = false;
    Some(user)
}

/// OS-level light/dark detection, consulted only at launch and only
/// when no manual preference has been saved yet (see `theme_preference`).
///
/// Live OS-level switching (the app updating the moment Windows/macOS/
/// Linux display settings change, with no restart) was attempted and
/// deliberately not shipped: `dark-light`, the one maintained
/// cross-platform crate for this, only offers a one-shot `detect()` --
/// there's no bundled change-subscription API. Getting live updates
/// would mean either polling `detect()` on a timer (wasteful, and
/// laggy for something that should feel instant) or hand-rolling three
/// separate platform-specific event subscriptions (a Windows registry
/// key-change notification, a macOS `NSApplication.effectiveAppearance`
/// KVO observer, and a Linux `org.freedesktop.appearance` D-Bus signal)
/// with no shared abstraction and no way to test two of the three on a
/// Windows dev machine. Detect-at-launch plus the sidebar's manual
/// sun/moon toggle (persisted via `theme_preference`) is the supported
/// path instead.
fn detect_os_theme() -> Theme {
    match dark_light::detect() {
        dark_light::Mode::Dark => Theme::Dark,
        dark_light::Mode::Light | dark_light::Mode::Default => Theme::Light,
    }
}

#[cfg(feature = "screenshot")]
mod shot;

fn main() -> iced::Result {
    let config = AppConfig::load().expect("failed to resolve application configuration");
    logging::init(&config).expect("failed to initialize logging");

    log::info!("MemonBooks starting in {} mode", config.environment);
    log::info!("database path: {}", config.database_path.display());

    let database = Database::open(&config.database_path).expect("failed to open database");
    database
        .run_migrations(&memonbooks::all_migrations())
        .expect("failed to run database migrations");

    let company_id = ensure_default_company(&database);
    ensure_default_admin(&database);
    let startup_user = load_startup_user(&database);

    let ctx = Ctx {
        db: database,
        company_id,
        current_user_id: startup_user.id,
        export_dir: config.data_dir.join("exports"),
        uploads_dir: config.data_dir.join("uploads"),
    };

    let theme_path = config.data_dir.join("theme_preference.txt");
    let theme = theme_preference::load(&theme_path).unwrap_or_else(detect_os_theme);

    let font_scale_path = config.data_dir.join("font_scale_preference.txt");
    let font_scale = font_scale_preference::load(&font_scale_path).unwrap_or_default();
    // Every `typography`/`headers`/`fonts` size getter reads through
    // this global mirror (see `frontend::components::font_scale`) -- set it
    // once here before the first `view()` so the very first frame
    // already renders at the persisted size, then again whenever the
    // Settings picker changes it.
    font_scale::set(font_scale);
    let appearance_path = config.data_dir.join("appearance_preference.txt");
    appearance::set(appearance::preference::load(&appearance_path).unwrap_or_default());

    #[cfg(feature = "screenshot")]
    if std::env::var("MB_SHOT").is_ok() {
        return shot::run(MemonBooks::new(
            ctx,
            theme,
            theme_path,
            font_scale,
            font_scale_path,
            appearance_path,
            startup_user,
        ));
    }
    let app = iced::application("MemonBooks", MemonBooks::run_update, MemonBooks::view);
    // Every font is compiled into the binary (see `fonts::EMBEDDED`);
    // nothing is read from disk or the system at runtime.
    fonts::EMBEDDED
        .into_iter()
        .fold(app, |app, bytes| app.font(bytes))
        .default_font(fonts::DEFAULT)
        .theme(|state: &MemonBooks| state.theme.iced())
        .subscription(MemonBooks::subscription)
        .window(iced::window::Settings {
            size: iced::Size::new(1280.0, 800.0),
            min_size: Some(iced::Size::new(960.0, 600.0)),
            position: iced::window::Position::Centered,
            resizable: true,
            ..iced::window::Settings::default()
        })
        .run_with(move || {
            (
                MemonBooks::new(
                    ctx,
                    theme,
                    theme_path,
                    font_scale,
                    font_scale_path,
                    appearance_path,
                    startup_user,
                ),
                Task::none(),
            )
        })
}

/// The lists that have their own artifact-style screen.
fn lists_which(list: ListKind) -> Option<lists_view::Which> {
    match list {
        ListKind::Units => Some(lists_view::Which::Units),
        ListKind::Categories => Some(lists_view::Which::Categories),
        ListKind::Stores => Some(lists_view::Which::Stores),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    Accounting,
    Dashboard,
    /// Customers, Vendors, Bank Accounts, Chart of Accounts or Warehouses.
    Contacts(Section),
    /// One of the 14 trade, money and journal document types.
    Doc(Kind),
    /// One of the small master lists (Stores, Units, Item Categories).
    Master(ListKind),
    Products,
    Employees,
    Pos,
    Reports,
    AdvancedSearch,
    /// Warehouses with their stock by warehouse and stock transfer tabs.
    Warehouses,
    Setup,
    HrAdmin,
    Settings,
    Companies,
}

/// The report groups of the artifact (`REPORTS`), each with its reports.
const REPORT_GROUPS: [(&str, &[&str]); 5] = [
    (
        "Financial",
        &[
            "Balance Sheet",
            "Profit & Loss",
            "Cash Flow Statement",
            "Trial Balance",
            "General Ledger",
            "General Journal",
        ],
    ),
    (
        "Sales",
        &[
            "Sales Summary",
            "Sales by Customer",
            "Sales by Item",
            "Outstanding Invoices",
        ],
    ),
    (
        "Purchase",
        &["Purchase Summary", "Purchase by Vendor", "Outstanding Bills"],
    ),
    (
        "Inventory",
        &["Stock Summary", "Stock Valuation", "Stock Movement"],
    ),
    (
        "Account",
        &[
            "Customer Ledger",
            "Vendor Ledger",
            "Bank Book",
            "Account Statement",
            "Accounts Receivable Aging",
            "Accounts Payable Aging",
        ],
    ),
];

type NavItem = (Route, &'static str, &'static str);

/// The artifact's navigation (`NAV2`), group by group.
/// What the Top Nav bar spends on everything but the group buttons: the
/// wordmark, the search box, the right-hand buttons and the gaps.
const TOP_BAR_FIXED_WIDTH: f32 = 670.0;
/// Below this width the sidebar is hidden behind the menu button (the
/// artifact's `max-width: 1023px`).
const MOBILE_BREAKPOINT: f32 = 1024.0;

const NAV_GROUPS: &[(&str, &[NavItem])] = &[
    (
        "Overview",
        &[
            (Route::Dashboard, "Dashboard", icons::NAV_HOME),
            (Route::Accounting, "General Ledger", icons::NAV_ACCOUNTING),
            (Route::AdvancedSearch, "Advanced Search", icons::SEARCH),
        ],
    ),
    (
        "Sales",
        &[
            (Route::Doc(Kind::Quotation), "Quotations", icons::NAV_LEDGER_DOCUMENTS),
            (Route::Doc(Kind::SaleOrder), "Sale Orders", icons::NAV_LEDGER_DOCUMENTS),
            (Route::Doc(Kind::DeliveryChallan), "Delivery Challans", icons::NAV_LEDGER_DOCUMENTS),
            (Route::Doc(Kind::SaleInvoice), "Sale Invoices", icons::NAV_LEDGER_DOCUMENTS),
            (Route::Doc(Kind::SaleReturn), "Sale Returns", icons::NAV_LEDGER_DOCUMENTS),
        ],
    ),
    (
        "Purchases",
        &[
            (Route::Doc(Kind::PurchaseOrder), "Purchase Orders", icons::PACKAGE),
            (Route::Doc(Kind::GoodsReceipt), "Goods Receipts", icons::PACKAGE),
            (Route::Doc(Kind::PurchaseInvoice), "Purchase Invoices", icons::PACKAGE),
            (Route::Doc(Kind::PurchaseReturn), "Purchase Returns", icons::PACKAGE),
        ],
    ),
    (
        "Money",
        &[
            (Route::Doc(Kind::CashReceipt), "Cash Receipts", icons::NAV_PAYROLL),
            (Route::Doc(Kind::BankReceipt), "Bank Receipts", icons::NAV_PAYROLL),
            (Route::Doc(Kind::CashPayment), "Cash Payments", icons::NAV_PAYROLL),
            (Route::Doc(Kind::BankPayment), "Bank Payments", icons::NAV_PAYROLL),
            (Route::Doc(Kind::JournalVoucher), "Journal Vouchers", icons::NAV_PAYROLL),
        ],
    ),
    (
        "Contacts & Banking",
        &[
            (Route::Contacts(Section::Customers), "Customers", icons::NAV_USERS),
            (Route::Contacts(Section::Vendors), "Vendors", icons::NAV_COMPANIES),
            (Route::Contacts(Section::BankAccounts), "Bank Accounts", icons::LANDMARK),
            (Route::Contacts(Section::ChartOfAccounts), "Chart of Accounts", icons::NAV_MAINTAIN),
        ],
    ),
    (
        "Inventory",
        &[
            (Route::Products, "Items / Products", icons::PACKAGE),
            (Route::Warehouses, "Warehouses", icons::WAREHOUSE),
            (Route::Master(ListKind::Stores), "Stores", icons::LAYOUT_GRID),
            (Route::Master(ListKind::Units), "Units of Measure", icons::NAV_TAX_RATES),
            (Route::Master(ListKind::Categories), "Item Categories", icons::ARCHIVE),
        ],
    ),
    (
        "HR & Payroll",
        &[
            (Route::Employees, "Employees", icons::NAV_EMPLOYEES),
            (Route::HrAdmin, "HR Admin", icons::NAV_ADVANCED_MASTERS),
        ],
    ),
    (
        "Business",
        &[
            (Route::Pos, "Point of Sale", icons::NAV_POINT_OF_SALE),
            (Route::Reports, "Reports", icons::NAV_REPORTS),
            (Route::Setup, "Business Setup", icons::NAV_FIXED_ASSETS),
            (Route::Settings, "Settings", icons::NAV_SETTINGS),
            (Route::Companies, "Companies", icons::NAV_COMPANIES),
        ],
    ),
];

/// What a tab of the Settings strip shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsPane {
    Users,
    /// A system tab, by its index in `system_settings_view::TABS`.
    System(usize),
    Appearance,
}

struct MemonBooks {
    general_ledger: general_ledger_view::State,
    ctx: Ctx,
    session: Option<User>,
    /// Cached at login/switch-user time (not recomputed in `view()`, to
    /// keep it a pure render function) -- whether the signed-in user's
    /// role currently grants `users.manage`. Filters the "Users" nav
    /// entry out of the sidebar when false; the real security boundary
    /// is still `AuthService::require_permission` inside every mutating
    /// call `users_view` makes, not this cosmetic gate.
    can_manage_users: bool,
    theme: Theme,
    /// Where the manual theme toggle's choice is persisted -- a plain
    /// text file under the app's data directory, not the database (this
    /// is a device-level UI preference, not company data).
    theme_path: PathBuf,
    /// The Settings screen's Font Size choice. Mirrored into
    /// `frontend::components::font_scale`'s global on every change (see
    /// `Message::Settings`) so every view's `.size()` call picks it up
    /// without a restart -- this field itself just drives the Settings
    /// picker's display and persistence, same relationship `theme` has
    /// with the sidebar toggle.
    font_scale: FontScale,
    /// Same reasoning as `theme_path`, for `font_scale`.
    font_scale_path: PathBuf,
    /// Where the accent, density and layout choice is persisted.
    appearance_path: PathBuf,
    /// Window width in logical pixels, kept from resize events: under 1024
    /// the sidebar collapses (tablet), under 700 it is hidden behind the
    /// menu button (mobile) -- the artifact's breakpoints.
    window_width: f32,
    palette_open: bool,
    /// "Mark all as read" was pressed on the bell.
    notifications_read: bool,
    /// A toast on show and when it appeared.
    toast: Option<(String, std::time::Instant)>,
    /// What the last toast said, so the same message is not shown twice.
    last_message: Option<String>,
    /// A question waiting for a yes: title, text, button label and the
    /// message to run when it is confirmed.
    confirm: Option<(String, String, String, Box<Message>)>,
    skip_confirm: bool,
    palette_query: String,
    notifications_open: bool,
    user_menu_open: bool,
    mobile_nav_open: bool,
    route: Route,
    /// Which side/document the "Transactions" area currently shows --
    /// independent of `route`, same reasoning as `maintain_selected`.
    sidebar_collapsed: bool,
    /// Sidebar groups folded by the chevron (indexes into `NAV_GROUPS`).
    folded_groups: Vec<usize>,
    workflow: workflow_view::State,
    master: master_list_view::State,
    search: advanced_search_view::State,
    warehouses: warehouses_view::State,
    lists: lists_view::State,
    items: items_view::State,
    setup: setup_lists_view::State,
    hr_admin: hr_admin_view::State,
    settings_tab: usize,
    system_settings: system_settings_view::State,
    report_group: usize,
    report_pick: usize,
    ledger_report: ledger_report_view::State,
    login: login_view::State,
    password_change: password_change_view::State,
    dashboard: dashboard_view::State,
    maintain: maintain_view::State,
    trial_balance: trial_balance_view::State,
    pos: pos_view::State,
    reports: reports_view::State,
    settings: settings_view::State,
    companies: companies_view::State,
    users: users_view::State,
}

#[derive(Debug, Clone)]
enum Message {
    GeneralLedger(general_ledger_view::Message),
    Navigate(Route),
    Workflow(workflow_view::Message),
    Resized(f32),
    Tick,
    Confirmed,
    /// A screen of `Kind` with a new, empty record open (the top bar's New Invoice).
    NewDocument(Kind),
    CancelConfirm,
    OpenPalette,
    MarkNotificationsRead,
    PaletteQuery(String),
    PalettePick(usize),
    ToggleNotifications,
    ToggleUserMenu,
    ToggleMobileNav,
    CloseOverlays,
    OpenSettings,
    Master(master_list_view::Message),
    Search(advanced_search_view::Message),
    Warehouses(warehouses_view::Message),
    Lists(lists_view::Message),
    Items(items_view::Message),
    /// Selects a Business Setup tab (the screenshot tool's `setup:N`).
    #[cfg_attr(not(feature = "screenshot"), allow(dead_code))]
    SetupTab(usize),
    HrAdmin(hr_admin_view::Message),
    SettingsTab(usize),
    SystemSettings(system_settings_view::Message),
    /// A report chosen in the Reports page's list (group, report).
    ReportSelect(usize, usize),
    ReportExport(report_page::Export),
    LedgerReport(ledger_report_view::Message),
    ToggleSidebar,
    ToggleGroup(usize),
    ToggleTheme,
    Logout,
    Login(login_view::Message),
    PasswordChange(password_change_view::Message),
    Dashboard(dashboard_view::Message),
    Maintain(maintain_view::Message),
    Setup(setup_lists_view::Message),
    Pos(pos_view::Message),
    Settings(settings_view::Message),
    Companies(companies_view::Message),
    Users(users_view::Message),
}

impl MemonBooks {
    fn new(
        ctx: Ctx,
        theme: Theme,
        theme_path: PathBuf,
        font_scale: FontScale,
        font_scale_path: PathBuf,
        appearance_path: PathBuf,
        startup_user: User,
    ) -> Self {
        let can_manage_users =
            memonbooks::backend::services::auth_service::AuthService::new(ctx.db.clone())
                .has_permission(&startup_user, "users.manage")
                .unwrap_or(false);
        Self {
            general_ledger: general_ledger_view::State::default(),
            ctx,
            session: Some(startup_user),
            can_manage_users,
            theme,
            theme_path,
            font_scale,
            font_scale_path,
            appearance_path,
            window_width: 1280.0,
            palette_open: false,
            notifications_read: false,
            toast: None,
            last_message: None,
            confirm: None,
            skip_confirm: false,
            palette_query: String::new(),
            notifications_open: false,
            user_menu_open: false,
            mobile_nav_open: false,
            route: Route::Dashboard,
            sidebar_collapsed: false,
            folded_groups: Vec::new(),
            workflow: workflow_view::State::default(),
            master: master_list_view::State::default(),
            search: advanced_search_view::State::default(),
            warehouses: warehouses_view::State::default(),
            lists: lists_view::State::default(),
            items: items_view::State::default(),
            setup: setup_lists_view::State::default(),
            hr_admin: hr_admin_view::State::default(),
            settings_tab: 0,
            system_settings: system_settings_view::State::default(),
            report_group: 0,
            report_pick: 0,
            ledger_report: ledger_report_view::State::default(),
            login: login_view::State::default(),
            password_change: password_change_view::State::default(),
            dashboard: dashboard_view::State::default(),
            maintain: maintain_view::State::default(),
            trial_balance: trial_balance_view::State::default(),
            pos: pos_view::State::default(),
            reports: reports_view::State::default(),
            settings: settings_view::State::default(),
            companies: companies_view::State::default(),
            users: users_view::State::default(),
        }
    }

    /// Loads whichever screen's data the route needs, freshly, each time
    /// navigation lands on it.
    fn load_route(&mut self, route: Route) {
        match route {
            Route::Accounting => self.general_ledger = general_ledger_view::load(&self.ctx),
            Route::Dashboard => self.dashboard = dashboard_view::load(&self.ctx),
            Route::Contacts(section) => {
                self.maintain = maintain_view::load(&self.ctx);
                maintain_view::update(
                    &mut self.maintain,
                    maintain_view::Message::Select(section),
                    &self.ctx,
                );
            }
            Route::Doc(kind) => self.workflow = workflow_view::load(&self.ctx, kind),
            Route::Master(list) => match lists_which(list) {
                Some(which) => self.lists = lists_view::load(&self.ctx, which),
                None => self.master = master_list_view::load(&self.ctx, list),
            },
            Route::HrAdmin => self.hr_admin = hr_admin_view::load(&self.ctx),
            Route::AdvancedSearch => self.search = advanced_search_view::load(&self.ctx),
            Route::Warehouses => self.warehouses = warehouses_view::load(&self.ctx),
            Route::Setup => {
                self.setup = setup_lists_view::load(&self.ctx, memonbooks::backend::setup_lists::SetupList::TaxRates);
            }
            Route::Products => self.items = items_view::load(&self.ctx),
            Route::Employees => self.workflow = workflow_view::load(&self.ctx, Kind::Employee),
            Route::Pos => self.pos = pos_view::load(&self.ctx),
            Route::Reports => {
                self.reports = reports_view::load(&self.ctx);
                self.trial_balance = trial_balance_view::load(&self.ctx);
            }
            Route::Settings => {
                self.settings_tab = 0;
                self.settings = settings_view::load(&self.ctx);
                self.users = users_view::load(&self.ctx);
                if let Some((_, SettingsPane::System(internal))) = self.settings_panes().first() {
                    self.system_settings = system_settings_view::load(&self.ctx, *internal);
                }
            }
            Route::Companies => self.companies = companies_view::load(&self.ctx),
        }
    }

    /// [`MemonBooks::update`] plus the one side effect a message can ask for:
    /// copying text to the clipboard.
    fn run_update(&mut self, message: Message) -> Task<Message> {
        let copy = match &message {
            Message::Maintain(maintain_view::Message::Customers(customers_view::Message::Copy(text)))
            | Message::Maintain(maintain_view::Message::Vendors(vendors_view::Message::Copy(text)))
            | Message::Workflow(workflow_view::Message::Copy(text))
            | Message::Maintain(maintain_view::Message::BankAccounts(bank_accounts_view::Message::Copy(text)))
            | Message::Maintain(maintain_view::Message::ChartOfAccounts(chart_of_accounts_view::Message::Copy(text)))
                if !text.is_empty() =>
            {
                Some(text.clone())
            }
            _ => None,
        };
        self.update(message);
        match copy {
            Some(text) => {
                self.toast = Some(("Copied".to_string(), std::time::Instant::now()));
                iced::clipboard::write(text)
            }
            None => Task::none(),
        }
    }

    fn update(&mut self, message: Message) {
        // Hard-to-undo actions ask first (unless this is the confirmed rerun).
        if !self.skip_confirm {
            if let Some(question) = Self::question_for(&message) {
                self.close_overlays();
                self.confirm = Some((question.0, question.1, question.2, Box::new(message)));
                return;
            }
        }
        self.skip_confirm = false;
        self.handle(message);
        self.sync_toast();
    }

    /// The question to ask before `message`, if it needs one.
    fn question_for(message: &Message) -> Option<(String, String, String)> {
        let ask = |t: &str, b: &str, l: &str| Some((t.to_string(), b.to_string(), l.to_string()));
        match message {
            Message::Workflow(workflow_view::Message::Unpost) => ask(
                "Unpost this record?",
                "Its ledger entry will be reversed and the record becomes a draft again.",
                "Unpost",
            ),
            Message::Workflow(workflow_view::Message::Reverse) | Message::Dashboard(dashboard_view::Message::Reverse(_)) => ask(
                "Reverse this entry?",
                "A new entry that mirrors it will be posted today and the original is kept, marked Reversed.",
                "Reverse",
            ),
            Message::Workflow(workflow_view::Message::Delete(_)) => {
                ask("Please confirm", "Delete this record? This cannot be undone.", "Yes, delete")
            }
            Message::Workflow(workflow_view::Message::DeleteSelected) => {
                ask("Please confirm", "Delete the selected records? This cannot be undone.", "Yes, delete")
            }
            Message::Master(master_list_view::Message::Delete)
            | Message::SystemSettings(system_settings_view::Message::List(master_list_view::Message::Delete))
            | Message::HrAdmin(hr_admin_view::Message::List(master_list_view::Message::Delete)) => {
                ask("Please confirm", "Delete this record? This cannot be undone.", "Yes, delete")
            }
            Message::Logout => ask("Log out?", "You will need to sign in again.", "Log out"),
            _ => None,
        }
    }

    /// Shows a toast for the newest success message any page set.
    fn sync_toast(&mut self) {
        let current = self
            .workflow
            .message
            .clone()
            .or_else(|| self.master.message.clone())
            .or_else(|| self.hr_admin.message.clone())
            .or_else(|| self.hr_admin.list.message.clone())
            .or_else(|| self.system_settings.message.clone())
            .or_else(|| self.system_settings.list.message.clone())
            .or_else(|| self.users.message())
            .or_else(|| self.settings.message())
            .or_else(|| self.companies.message());
        if current != self.last_message {
            if let Some(message) = &current {
                self.toast = Some((message.clone(), std::time::Instant::now()));
            }
            self.last_message = current;
        }
    }

    fn handle(&mut self, message: Message) {
        match message {
            Message::Tick => {
                if self
                    .toast
                    .as_ref()
                    .is_some_and(|(_, at)| at.elapsed() >= toast::SHOW_FOR)
                {
                    self.toast = None;
                }
            }
            Message::Confirmed => {
                if let Some((_, _, _, message)) = self.confirm.take() {
                    self.skip_confirm = true;
                    self.update(*message);
                }
            }
            Message::CancelConfirm => self.confirm = None,
            Message::NewDocument(kind) => {
                self.close_overlays();
                self.new_document(kind);
            }
            Message::GeneralLedger(m) => general_ledger_view::update(&mut self.general_ledger, m, &self.ctx),
            Message::Navigate(route) => {
                self.close_overlays();
                self.route = route;
                self.load_route(route);
            }
            Message::Resized(width) => self.window_width = width,
            Message::OpenPalette => {
                self.close_overlays();
                self.palette_open = true;
                self.palette_query.clear();
            }
            Message::MarkNotificationsRead => self.notifications_read = true,
            Message::PaletteQuery(query) => self.palette_query = query,
            Message::PalettePick(index) => {
                if let Some(route) = self.palette_results().get(index).map(|(route, _, _, _)| *route) {
                    self.close_overlays();
                    self.route = route;
                    self.load_route(route);
                }
            }
            Message::ToggleNotifications => {
                let open = !self.notifications_open;
                self.close_overlays();
                self.notifications_open = open;
            }
            Message::ToggleUserMenu => {
                let open = !self.user_menu_open;
                self.close_overlays();
                self.user_menu_open = open;
            }
            Message::ToggleMobileNav => self.mobile_nav_open = !self.mobile_nav_open,
            Message::CloseOverlays => self.close_overlays(),
            Message::OpenSettings => {
                self.close_overlays();
                self.route = Route::Settings;
                self.load_route(Route::Settings);
            }
            Message::Workflow(inner) => workflow_view::update(&mut self.workflow, inner, &self.ctx),
            Message::Warehouses(warehouses_view::Message::Copy(_)) => {}
            Message::Warehouses(inner) => warehouses_view::update(&mut self.warehouses, inner, &self.ctx),
            Message::Lists(lists_view::Message::Copy(_)) => {}
            Message::Lists(lists_view::Message::AddItemFor(category)) => {
                self.close_overlays();
                self.route = Route::Products;
                self.load_route(Route::Products);
                items_view::start_in_category(&mut self.items, &category);
            }
            Message::Lists(inner) => lists_view::update(&mut self.lists, inner, &self.ctx),
            Message::Items(items_view::Message::Copy(_)) => {}
            Message::Items(inner) => items_view::update(&mut self.items, inner, &self.ctx),
            // A result's entry link opens the same entry dialog as the Dashboard;
            // "Query saved" and its empty-name warning are toasts, as in the artifact.
            Message::Search(advanced_search_view::Message::OpenEntry(entry)) => {
                self.dashboard = dashboard_view::load(&self.ctx);
                dashboard_view::update(&mut self.dashboard, dashboard_view::Message::OpenEntry(entry), &self.ctx);
            }
            Message::Search(inner) => {
                advanced_search_view::update(&mut self.search, inner, &self.ctx);
                if let Some(message) = self.search.message.take() {
                    self.toast = Some((message, std::time::Instant::now()));
                }
            }
            Message::Master(inner) => master_list_view::update(&mut self.master, inner, &self.ctx),
            Message::SetupTab(tab) => {
                setup_lists_view::update(&mut self.setup, setup_lists_view::Message::Tab(tab), &self.ctx)
            }
            Message::Setup(setup_lists_view::Message::Copy(_)) => {}
            Message::Setup(inner) => setup_lists_view::update(&mut self.setup, inner, &self.ctx),
            Message::HrAdmin(inner) => {
                hr_admin_view::update(&mut self.hr_admin, inner, &self.ctx);
                // Preview in the attendance editor opens the employee's profile.
                if let Some(number) = self.hr_admin.open_profile.take() {
                    self.close_overlays();
                    self.route = Route::Employees;
                    self.load_route(Route::Employees);
                    if let Some(index) = self.workflow.docs.iter().position(|d| d.number == number) {
                        workflow_view::update(&mut self.workflow, workflow_view::Message::Open(index), &self.ctx);
                    }
                }
            }
            Message::SettingsTab(tab) => {
                self.settings_tab = tab;
                let panes = self.settings_panes();
                if let Some((_, SettingsPane::System(internal))) = panes.get(tab) {
                    self.system_settings = system_settings_view::load(&self.ctx, *internal);
                }
            }
            Message::SystemSettings(inner) => {
                system_settings_view::update(&mut self.system_settings, inner, &self.ctx)
            }
            Message::ReportSelect(group, pick) => {
                self.report_group = group;
                self.report_pick = pick;
                self.open_report();
            }
            Message::LedgerReport(ledger_report_view::Message::Export(format)) => {
                self.handle(Message::ReportExport(format))
            }
            Message::ReportExport(format) => {
                let name = self.selected_report();
                let message = match self.report_table(name) {
                    Some((table, sub)) => report_page::export(&self.ctx, &table, &sub, format).unwrap_or_else(|e| e),
                    None => "Nothing to export".to_string(),
                };
                self.toast = Some((message, std::time::Instant::now()));
            }
            Message::LedgerReport(inner) => {
                ledger_report_view::update(&mut self.ledger_report, inner, &self.ctx)
            }
            Message::ToggleSidebar => self.sidebar_collapsed = !self.sidebar_collapsed,
            Message::ToggleGroup(group) => {
                match self.folded_groups.iter().position(|g| *g == group) {
                    Some(i) => {
                        self.folded_groups.remove(i);
                    }
                    None => self.folded_groups.push(group),
                }
            }
            Message::ToggleTheme => {
                self.theme = match self.theme {
                    Theme::Light => Theme::Dark,
                    Theme::Dark => Theme::Light,
                };
                if let Err(err) = theme_preference::save(&self.theme_path, self.theme) {
                    log::warn!("failed to persist theme preference: {err}");
                }
            }
            Message::Logout => {
                self.session = None;
                self.ctx.current_user_id = None;
                self.login = login_view::State::default();
            }
            Message::Login(inner) => {
                if let login_view::Event::LoggedIn(user) =
                    login_view::update(&mut self.login, inner, &self.ctx)
                {
                    self.ctx.current_user_id = user.id;
                    self.can_manage_users =
                        memonbooks::backend::services::auth_service::AuthService::new(
                            self.ctx.db.clone(),
                        )
                        .has_permission(&user, "users.manage")
                        .unwrap_or(false);
                    self.session = Some(user);
                    self.login = login_view::State::default();
                    self.route = Route::Dashboard;
                    self.load_route(Route::Dashboard);
                }
            }
            Message::PasswordChange(inner) => {
                let Some(user) = self.session.clone() else {
                    return;
                };
                if let password_change_view::Event::Changed(updated_user) =
                    password_change_view::update(&mut self.password_change, inner, &self.ctx, &user)
                {
                    self.session = Some(updated_user);
                    self.password_change = password_change_view::State::default();
                    self.route = Route::Dashboard;
                    self.load_route(Route::Dashboard);
                }
            }
            Message::Dashboard(inner) => match inner {
                dashboard_view::Message::NewJournalEntry => self.new_document(Kind::JournalVoucher),
                dashboard_view::Message::OpenLedger => {
                    self.route = Route::Accounting;
                    self.load_route(Route::Accounting);
                }
                dashboard_view::Message::OpenDocument(id) => self.open_document(id),
                // The artifact opens the document's own drawer when a
                // document made the entry, and the entry dialog otherwise.
                dashboard_view::Message::OpenEntry(entry) => {
                    match self.dashboard.document_of(entry) {
                        Some(doc) => self.open_document(doc),
                        None => dashboard_view::update(&mut self.dashboard, inner, &self.ctx),
                    }
                }
                _ => dashboard_view::update(&mut self.dashboard, inner, &self.ctx),
            },
            Message::Maintain(maintain_view::Message::ChartOfAccounts(chart_of_accounts_view::Message::OpenDocument)) => {
                self.new_document(Kind::JournalVoucher);
            }
            Message::Maintain(maintain_view::Message::BankAccounts(bank_accounts_view::Message::OpenDocument)) => {
                self.new_document(Kind::BankPayment);
            }
            Message::Maintain(maintain_view::Message::Vendors(vendors_view::Message::OpenDocument(_))) => {
                // "New Purchase": a fresh purchase invoice, as in the artifact.
                self.new_document(Kind::PurchaseInvoice);
            }
            Message::Maintain(maintain_view::Message::Customers(customers_view::Message::OpenDocument(_))) => {
                // "New Sale": a fresh sale invoice, as in the artifact.
                self.new_document(Kind::SaleInvoice);
            }
            Message::Maintain(inner) => maintain_view::update(&mut self.maintain, inner, &self.ctx),
            Message::Pos(inner) => pos_view::update(&mut self.pos, inner, &self.ctx),
            Message::Settings(inner) => {
                match settings_view::update(&mut self.settings, inner, &self.ctx) {
                    settings_view::Event::ThemeChanged(theme) => {
                        self.theme = theme;
                        if let Err(err) = theme_preference::save(&self.theme_path, theme) {
                            log::warn!("failed to persist theme preference: {err}");
                        }
                    }
                    settings_view::Event::FontScaleChanged(scale) => {
                        self.font_scale = scale;
                        font_scale::set(scale);
                        if let Err(err) = font_scale_preference::save(&self.font_scale_path, scale)
                        {
                            log::warn!("failed to persist font size preference: {err}");
                        }
                    }
                    settings_view::Event::AppearanceChanged(value) => {
                        appearance::set(value);
                        if let Err(err) =
                            appearance::preference::save(&self.appearance_path, value)
                        {
                            log::warn!("failed to persist appearance preference: {err}");
                        }
                    }
                    settings_view::Event::None => {}
                }
            }
            Message::Companies(inner) => {
                if let companies_view::Event::Switched(company_id) =
                    companies_view::update(&mut self.companies, inner, &self.ctx)
                {
                    self.ctx.company_id = company_id;
                    self.route = Route::Dashboard;
                    self.load_route(Route::Dashboard);
                }
            }
            Message::Users(inner) => {
                let Some(user) = self.session.clone() else {
                    return;
                };
                users_view::update(&mut self.users, inner, &self.ctx, &user);
            }
        }
    }

    /// Window resizes (for the tablet and mobile layouts) and the keyboard:
    /// Ctrl/Cmd+K opens the command palette, Escape closes what is open.
    fn subscription(&self) -> iced::Subscription<Message> {
        use iced::keyboard::{self, key::Named, Key};
        iced::Subscription::batch([
            iced::window::resize_events().map(|(_, size)| Message::Resized(size.width)),
            if self.toast.is_some() {
                iced::window::frames().map(|_| Message::Tick)
            } else {
                iced::Subscription::none()
            },
            keyboard::on_key_press(|key, modifiers| match key {
                Key::Character(c) if c.as_str() == "k" && modifiers.command() => {
                    Some(Message::OpenPalette)
                }
                Key::Named(Named::Escape) => Some(Message::CloseOverlays),
                _ => None,
            }),
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        let Some(user) = &self.session else {
            return login_view::view(&self.login, self.theme).map(Message::Login);
        };

        // No way around this screen while set -- not even by navigating
        // directly, since nothing below here renders until it's clear.
        if user.must_change_password {
            return password_change_view::view(&self.password_change, self.theme)
                .map(Message::PasswordChange);
        }

        let groups: Vec<NavGroup> = NAV_GROUPS
            .iter()
            .enumerate()
            .map(|(index, (label, items))| NavGroup {
                label,
                open: !self.folded_groups.contains(&index),
                items: items
                    .iter()
                    .map(|(route, name, icon)| NavEntry::new(name, icon, self.is_active(*route)))
                    .collect(),
            })
            .collect();

        let layout = self.effective_layout();
        let has_sidebar = layout.has_sidebar() || self.is_mobile();
        let compact = layout == appearance::Layout::Compact && !self.is_mobile();
        let floating = layout == appearance::Layout::Floating && !self.is_mobile();
        let top_nav: Vec<(String, bool, Message)> = if layout.has_top_nav() {
            NAV_GROUPS
                .iter()
                .map(|(label, items)| {
                    (
                        label.to_string(),
                        items.iter().any(|(r, _, _)| self.is_active(*r)),
                        Message::Navigate(items[0].0),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };

        let sidebar = sidebar::view(
            self.theme,
            sidebar::Props {
                app_name: "MemonBooks",
                collapsed: self.sidebar_icons_only() && !self.mobile_nav_open,
                compact: compact && !self.sidebar_icons_only(),
                floating,
                on_toggle_collapse: Message::ToggleSidebar,
                groups,
                on_select: Box::new(|group, item| Message::Navigate(NAV_GROUPS[group].1[item].0)),
                on_toggle_group: Box::new(Message::ToggleGroup),
                user_name: &user.display_name,
                user_subtitle: "Signed in",
                on_user_click: Message::Logout,
                on_toggle_theme: Message::ToggleTheme,
            },
        );

        let topbar = topbar::view(
            self.theme,
            topbar::Props {
                user_name: user.display_name.clone(),
                on_menu: self.is_mobile().then_some(Message::ToggleMobileNav),
                on_search: Message::OpenPalette,
                on_notifications: Message::ToggleNotifications,
                unread: if self.notifications_read { 0 } else { self.notifications().len() },
                on_user: Message::ToggleUserMenu,
                on_new_invoice: Message::NewDocument(Kind::SaleInvoice),
                on_toggle_theme: Message::ToggleTheme,
                on_customize: Message::OpenSettings,
                show_logo: !has_sidebar,
                top_nav,
                window_width: self.window_width,
                nav_width: (self.window_width - TOP_BAR_FIXED_WIDTH).clamp(160.0, 900.0),
            },
        );

        // `responsive` gives the real available size at layout time; the page
        // sits beside the sidebar, below the top bar.
        let sidebar_width = if has_sidebar && !self.is_mobile() {
            sidebar::layout_width(
                self.sidebar_icons_only(),
                compact && !self.sidebar_icons_only(),
            )
        } else {
            0.0
        };
        let content_area: Element<'_, Message> = iced::widget::responsive(move |size| {
            font_scale::set_window_width(size.width + sidebar_width);
            container(self.screen())
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        })
        .into();

        let crumb: Element<'_, Message> = NAV_GROUPS
            .iter()
            .flat_map(|(g, items)| items.iter().map(move |(r, l, _)| (*g, *r, *l)))
            .find(|(_, r, _)| self.is_active(*r) && *r != Route::Dashboard)
            .map(|(g, _, l)| {
                container(memonbooks::frontend::components::labels::crumb(self.theme, "Dashboard", g, l, Message::Navigate(Route::Dashboard)))
                    .padding(iced::Padding { top: spacing::page_gutter(), right: 0.0, bottom: spacing::SPACE_8, left: spacing::page_gutter() })
                    .into()
            })
            .unwrap_or_else(|| iced::widget::Space::with_height(Length::Shrink).into());
        let page = column![topbar, topbar::rule(self.theme), crumb, content_area]
            .width(Length::Fill)
            .height(Length::Fill);
        let mut layers: Vec<Element<'_, Message>> = Vec::new();
        if self.is_mobile() {
            layers.push(page.into());
            if self.mobile_nav_open {
                layers.push(
                    container(sidebar)
                        .width(Length::Fixed(sidebar::width(false)))
                        .height(Length::Fill)
                        .into(),
                );
            }
        } else if !has_sidebar {
            layers.push(page.into());
        } else if floating {
            // `lay-float`: 12 px around the panel and between it and the page.
            layers.push(
                container(row![sidebar, page].spacing(spacing::SIDEBAR_FLOAT_MARGIN))
                    .padding(spacing::SIDEBAR_FLOAT_MARGIN)
                    .into(),
            );
        } else {
            layers.push(row![sidebar, page].into());
        }
        if self.palette_open {
            let results = self.palette_results();
            let labels_and_groups = results
                .iter()
                .map(|(_, label, group, icon)| (*icon, label.to_string(), group.to_string()))
                .collect();
            layers.push(topbar::palette(
                self.theme,
                &self.palette_query,
                labels_and_groups,
                Message::PaletteQuery,
                Message::PalettePick,
                Message::CloseOverlays,
            ));
        }
        if self.notifications_open {
            let rows = self
                .notifications()
                .into_iter()
                .map(|(title, sub, message)| topbar::Notice {
                    unread: !self.notifications_read,
                    title,
                    sub,
                    time: "Today".to_string(),
                    on_press: message,
                })
                .collect();
            layers.push(topbar::notifications(
                self.theme,
                rows,
                Message::MarkNotificationsRead,
                "You are all caught up.",
                Message::CloseOverlays,
            ));
        }
        if self.user_menu_open {
            layers.push(topbar::user_menu(
                self.theme,
                user.display_name.clone(),
                user.username.clone(),
                vec![
                    (icons::USER, "My account".to_string(), Message::OpenSettings),
                    (icons::NAV_SETTINGS, "Settings".to_string(), Message::OpenSettings),
                    (icons::NAV_COMPANIES, "Companies".to_string(), Message::Navigate(Route::Companies)),
                ],
                (icons::LOGOUT, "Log out".to_string(), Message::Logout),
                Message::CloseOverlays,
            ));
        }

        if matches!(self.route, Route::Master(list) if lists_which(list).is_some()) {
            if let Some(layer) = lists_view::overlay(&self.lists, self.theme) {
                layers.push(layer.map(Message::Lists));
            }
        }
        if self.route == Route::Pos {
            if let Some(layer) = pos_view::overlay(&self.pos, self.theme) {
                layers.push(layer.map(Message::Pos));
            }
        }
        if self.route == Route::Setup {
            if let Some(layer) = setup_lists_view::overlay(&self.setup, self.theme, &self.ctx) {
                layers.push(layer.map(Message::Setup));
            }
        }
        if matches!(self.route, Route::Master(list) if lists_which(list).is_none()) {
            if let Some(layer) = master_list_view::overlay(&self.master, self.theme) {
                layers.push(layer.map(Message::Master));
            }
        }
        if self.route == Route::HrAdmin {
            if let Some(layer) = hr_admin_view::overlay(&self.hr_admin, self.theme) {
                layers.push(layer.map(Message::HrAdmin));
            }
        }
        if self.route == Route::Settings {
            let panes = self.settings_panes();
            match panes[self.settings_tab.min(panes.len() - 1)].1 {
                SettingsPane::System(_) => {
                    if let Some(layer) = system_settings_view::overlay(&self.system_settings, self.theme) {
                        layers.push(layer.map(Message::SystemSettings));
                    }
                }
                SettingsPane::Users => {
                    if let Some(layer) = users_view::overlay(&self.users, self.theme) {
                        layers.push(layer.map(Message::Users));
                    }
                }
                SettingsPane::Appearance => {}
            }
        }
        if self.route == Route::Companies {
            if let Some(layer) = companies_view::overlay(&self.companies, self.theme) {
                layers.push(layer.map(Message::Companies));
            }
        }
        if self.route == Route::Products {
            if let Some(layer) = items_view::overlay(&self.items, self.theme) {
                layers.push(layer.map(Message::Items));
            }
        }
        if self.route == Route::Warehouses {
            if let Some(layer) = warehouses_view::overlay(&self.warehouses, self.theme) {
                layers.push(layer.map(Message::Warehouses));
            }
        }
        if matches!(self.route, Route::Contacts(_)) {
            if let Some(layer) = maintain_view::overlay(&self.maintain, self.theme) {
                layers.push(layer.map(Message::Maintain));
            }
        }
        if matches!(self.route, Route::Doc(_) | Route::Employees) {
            if let Some(layer) = workflow_view::overlay(&self.workflow, self.theme) {
                layers.push(layer.map(Message::Workflow));
            }
        }
        if matches!(self.route, Route::Dashboard | Route::AdvancedSearch) {
            if let Some(dialog) = dashboard_view::entry_dialog(&self.dashboard, self.theme) {
                layers.push(dialog.map(Message::Dashboard));
            }
        }
        if let Some((title, body, label, _)) = &self.confirm {
            layers.push(confirmation::dialog(
                self.theme,
                title,
                body.clone(),
                label,
                label != "Log out",
                Message::Confirmed,
                Message::CancelConfirm,
            ));
        }
        if let Some((message, _)) = &self.toast {
            layers.push(toast::view(self.theme, message, toast::Kind::Success));
        }
        container(iced::widget::Stack::with_children(layers))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(
                move |_iced_theme: &iced::Theme| iced::widget::container::Style {
                    background: Some(iced::Background::Color(self.theme.page_bg())),
                    ..iced::widget::container::Style::default()
                },
            )
            .into()
    }

    /// The route-matched screen `Element` for whatever `self.route`
    /// currently is -- split out from `view` so the `responsive` wrapper
    /// there can rebuild it on demand from a `Fn(Size)` closure (which
    /// can be invoked more than once over the widget's lifetime, so it
    /// can only borrow `self`, not consume an already-built `Element`).
    fn screen(&self) -> Element<'_, Message> {
        match self.route {
            Route::Accounting => general_ledger_view::view(&self.general_ledger, self.theme).map(Message::GeneralLedger),
            Route::Dashboard => {
                dashboard_view::view(&self.dashboard, self.theme).map(Message::Dashboard)
            }
            Route::Contacts(_) => {
                maintain_view::view(&self.maintain, self.theme).map(Message::Maintain)
            }
            Route::Doc(_) => {
                workflow_view::view(&self.workflow, self.theme).map(Message::Workflow)
            }
            Route::Warehouses => warehouses_view::view(&self.warehouses, self.theme).map(Message::Warehouses),
            Route::AdvancedSearch => {
                advanced_search_view::view(&self.search, self.theme).map(Message::Search)
            }
            Route::Master(list) => match lists_which(list) {
                Some(_) => lists_view::view(&self.lists, self.theme).map(Message::Lists),
                None => master_list_view::view(&self.master, self.theme).map(Message::Master),
            },
            Route::Setup => setup_lists_view::view(&self.setup, self.theme).map(Message::Setup),
            Route::HrAdmin => hr_admin_view::view(&self.hr_admin, self.theme).map(Message::HrAdmin),
            Route::Products => items_view::view(&self.items, self.theme).map(Message::Items),
            Route::Employees => {
                workflow_view::view(&self.workflow, self.theme).map(Message::Workflow)
            }
            Route::Pos => pos_view::view(&self.pos, self.theme).map(Message::Pos),
            Route::Reports => self.reports_page(),
            Route::Settings => self.settings_page(),
            Route::Companies => {
                companies_view::view(&self.companies, self.theme).map(Message::Companies)
            }
        }
    }

    /// The name of the report the Reports page has selected.
    fn selected_report(&self) -> &'static str {
        let group = self.report_group.min(REPORT_GROUPS.len() - 1);
        let reports = REPORT_GROUPS[group].1;
        reports[self.report_pick.min(reports.len() - 1)]
    }

    /// Loads the ledger-style report that was just selected, if it is one.
    fn open_report(&mut self) {
        if let Some(which) = ledger_report_view::which(self.selected_report()) {
            self.ledger_report = ledger_report_view::load(&self.ctx, which);
        }
    }

    /// The first Units / Categories / Stores record's id (screenshot tool).
    #[cfg(feature = "screenshot")]
    pub fn lists_first(&self) -> Option<i64> {
        self.lists.first_id()
    }

    /// The first item's id (screenshot tool).
    #[cfg(feature = "screenshot")]
    pub fn items_first(&self) -> Option<i64> {
        self.items.first_id()
    }

    /// The first Business Setup record's id (used by the screenshot tool).
    #[cfg(feature = "screenshot")]
    pub fn setup_first(&self) -> Option<i64> {
        self.setup.first_id()
    }

    /// The first customer's id (used by the screenshot tool).
    #[cfg(feature = "screenshot")]
    pub fn warehouses_first(&self) -> Option<i64> {
        self.warehouses.first_id()
    }

    /// The first customer's id (used by the screenshot tool).
    #[cfg(feature = "screenshot")]
    pub fn maintain_first_customer(&self) -> Option<i64> {
        self.maintain.first_customer_id()
    }

    /// The first account's id (used by the screenshot tool).
    #[cfg(feature = "screenshot")]
    pub fn maintain_first_coa(&self) -> Option<i64> {
        self.maintain.first_coa_id()
    }

    /// The first bank account's id (used by the screenshot tool).
    #[cfg(feature = "screenshot")]
    pub fn maintain_first_bank(&self) -> Option<i64> {
        self.maintain.first_bank_id()
    }

    /// The first vendor's id (used by the screenshot tool).
    #[cfg(feature = "screenshot")]
    pub fn maintain_first_vendor(&self) -> Option<i64> {
        self.maintain.first_vendor_id()
    }

    /// The newest entry on the Dashboard (used by the screenshot tool).
    #[cfg(feature = "screenshot")]
    pub fn dashboard_first_entry(&self) -> Option<i64> {
        self.dashboard.filtered().first().and_then(|e| e.id)
    }

    /// Opens `kind`'s screen with a new, empty record in its form.
    fn new_document(&mut self, kind: Kind) {
        self.route = Route::Doc(kind);
        self.load_route(self.route);
        workflow_view::update(&mut self.workflow, workflow_view::Message::New, &self.ctx);
    }

    /// Shows a document in its own screen, opened (the artifact's drawer).
    fn open_document(&mut self, id: i64) {
        use memonbooks::backend::repositories::document_repository::DocumentRepository;
        self.dashboard.open = None;
        if let Ok(doc) = DocumentRepository::new(self.ctx.db.clone()).get(self.ctx.company_id, id) {
            self.route = Route::Doc(doc.kind);
            self.load_route(self.route);
            if let Some(index) = self.workflow.docs.iter().position(|d| d.id == Some(id)) {
                workflow_view::update(&mut self.workflow, workflow_view::Message::Open(index), &self.ctx);
            }
        }
    }

    fn close_overlays(&mut self) {
        self.palette_open = false;
        self.notifications_open = false;
        self.user_menu_open = false;
        self.mobile_nav_open = false;
    }

    /// Phone-sized: the sidebar is hidden behind the top bar's menu button.
    fn is_mobile(&self) -> bool {
        self.window_width < MOBILE_BREAKPOINT
    }

    /// Whether the sidebar shows icons only: collapsed by hand, by the Mini
    /// layout, or because the window is tablet-sized.
    fn sidebar_icons_only(&self) -> bool {
        self.sidebar_collapsed
            || matches!(
                appearance::layout(),
                appearance::Layout::Mini | appearance::Layout::Hybrid
            )
    }

    /// The chosen layout; on a phone-sized window the sidebar is a drawer
    /// whatever was chosen (the artifact hides `.tnav` and `.tlogo` there).
    fn effective_layout(&self) -> appearance::Layout {
        if self.is_mobile() {
            appearance::Layout::Default
        } else {
            appearance::layout()
        }
    }

    /// Pages the command palette lists for the current query: every page of
    /// the navigation as `(route, label, group)`.
    fn palette_results(&self) -> Vec<(Route, &'static str, &'static str, &'static str)> {
        let query = self.palette_query.trim().to_lowercase();
        NAV_GROUPS
            .iter()
            .flat_map(|(group, items)| items.iter().map(move |(r, l, icon)| (*r, *l, *group, *icon)))
            .filter(|(_, label, group, _)| {
                query.is_empty()
                    || label.to_lowercase().contains(&query)
                    || group.to_lowercase().contains(&query)
            })
            .collect()
    }

    /// What the bell shows: documents waiting for approval and drafts.
    fn notifications(&self) -> Vec<(String, String, Message)> {
        use memonbooks::backend::services::document_service::DocumentService;
        let service = DocumentService::new(self.ctx.db.clone());
        let mut rows = Vec::new();
        for kind in [Kind::JournalVoucher, Kind::SaleInvoice, Kind::PurchaseInvoice] {
            let docs = service.list(self.ctx.company_id, kind).unwrap_or_default();
            let pending = docs.iter().filter(|d| d.status == "Pending Approval").count();
            let drafts = docs.iter().filter(|d| d.status == "Draft").count();
            if pending > 0 {
                rows.push((
                    format!("{pending} {} waiting for approval", kind.label()),
                    "Open the list to review and approve.".to_string(),
                    Message::Navigate(Route::Doc(kind)),
                ));
            }
            if drafts > 0 {
                rows.push((
                    format!("{drafts} draft {}", kind.label()),
                    "Drafts are shown but not counted in the books.".to_string(),
                    Message::Navigate(Route::Doc(kind)),
                ));
            }
        }
        rows
    }

    /// Whether the sidebar row for `route` is the current page.
    fn is_active(&self, route: Route) -> bool {
        match (route, self.route) {
            (Route::Contacts(a), Route::Contacts(b)) => a == b,
            (a, b) => a == b,
        }
    }

    /// The panes of the Settings strip, in the artifact's order: Users &
    /// Roles (for those who may manage users), the system tabs, then the
    /// company and appearance page.
    fn settings_panes(&self) -> Vec<(String, SettingsPane)> {
        let mut panes = Vec::new();
        if self.can_manage_users {
            panes.push(("Users & Roles".to_string(), SettingsPane::Users));
        }
        for (label, tab) in system_settings_view::SHOWN {
            panes.push((label.to_string(), SettingsPane::System(tab)));
        }
        panes.push(("Appearance".to_string(), SettingsPane::Appearance));
        panes
    }

    /// Settings (artifact `settingsPage`): the title, a segmented control
    /// over the panes and the chosen pane.
    fn settings_page(&self) -> Element<'_, Message> {
        let panes = self.settings_panes();
        let active = self.settings_tab.min(panes.len() - 1);
        let strip = tabs::segmented(
            self.theme,
            &panes.iter().map(|(t, _)| (t.clone(), None)).collect::<Vec<_>>(),
            active,
            Message::SettingsTab,
        );
        let body: Element<'_, Message> = match panes[active].1 {
            SettingsPane::System(_) => {
                system_settings_view::view(&self.system_settings, self.theme).map(Message::SystemSettings)
            }
            SettingsPane::Users => users_view::view(&self.users, self.theme).map(Message::Users),
            SettingsPane::Appearance => {
                settings_view::view(&self.settings, self.theme, self.font_scale).map(Message::Settings)
            }
        };
        let header = container(
            column![list_page::title_block(self.theme, "Settings", "Users, security, compliance and logs."), strip]
                .spacing(0),
        )
        .padding(iced::Padding {
            top: 0.0,
            right: spacing::page_gutter(),
            bottom: spacing::SPACE_16,
            left: spacing::page_gutter(),
        });
        column![header, body].into()
    }

    /// The named report as a table with its subtitle, for the card and the
    /// exports; `None` when it is not one of the table reports.
    fn report_table(&self, name: &str) -> Option<(ReportTable, String)> {
        let today = chrono::Utc::now().date_naive();
        let sub = report_page::subtitle(name, today);
        let table = match name {
            "Balance Sheet" | "Profit & Loss" => reports_view::table(&self.reports, name)?,
            "Trial Balance" => trial_balance_view::table(&self.trial_balance)?,
            "General Journal" => report_page::general_journal(&self.ctx),
            other if ledger_report_view::which(other).is_some() => {
                let table = self.ledger_report.table.clone()?;
                let own = ledger_report_view::subtitle(&self.ledger_report);
                return Some((table, if own.is_empty() { sub } else { own }));
            }
            other if document_report_view::can_build(other) => document_report_view::build(&self.ctx, other)?,
            _ => return None,
        };
        Some((table, sub))
    }

    /// Reports (artifact `repPage`): the list of reports at the left and the
    /// chosen one in a card at the right.
    fn reports_page(&self) -> Element<'_, Message> {
        let group = self.report_group.min(REPORT_GROUPS.len() - 1);
        let pick = self.report_pick.min(REPORT_GROUPS[group].1.len() - 1);
        let name = REPORT_GROUPS[group].1[pick];
        let list = report_page::list_card(self.theme, &REPORT_GROUPS, (group, pick), Message::ReportSelect);
        let right: Element<'_, Message> = if ledger_report_view::which(name).is_some() {
            ledger_report_view::view(&self.ledger_report, self.theme).map(Message::LedgerReport)
        } else {
            match self.report_table(name) {
                Some((table, sub)) => report_page::panel(self.theme, &table, &sub, Message::ReportExport),
                None => report_page::note(self.theme, format!("{name} could not be built")),
            }
        };
        report_page::page(self.theme, list, right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> MemonBooks {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&memonbooks::all_migrations()).unwrap();
        let company = ensure_default_company(&db);
        let ctx = Ctx {
            db,
            company_id: company,
            current_user_id: None,
            export_dir: std::env::temp_dir(),
            uploads_dir: std::env::temp_dir(),
        };
        let user = User::new("admin", "Administrator", "hash", 1);
        MemonBooks::new(
            ctx,
            Theme::Dark,
            std::env::temp_dir().join("mb_theme_test"),
            FontScale::Medium,
            std::env::temp_dir().join("mb_font_test"),
            std::env::temp_dir().join("mb_appearance_test"),
            user,
        )
    }

    #[test]
    fn startup_user_prefers_an_administrator_else_the_first_active_user() {
        let user = |name: &str, active: bool| {
            let mut u = User::new(name, name, "hash", 1);
            u.is_active = active;
            u
        };
        let users = || vec![user("off", false), user("ayesha", true), user("sami", true)];
        assert_eq!(pick_startup_user(users(), |u| u.username == "sami").unwrap().username, "sami");
        assert_eq!(pick_startup_user(users(), |_| false).unwrap().username, "ayesha");
        assert!(pick_startup_user(vec![user("off", false)], |_| true).is_none());
    }

    #[test]
    fn settings_opens_on_users_and_roles_only_for_those_who_manage_users() {
        let mut app = app();
        app.can_manage_users = true;
        let panes = app.settings_panes();
        assert_eq!(panes.first().map(|p| p.0.as_str()), Some("Users & Roles"));
        assert_eq!(app.settings_tab, 0, "Settings opens on the first tab");
        for tab in 0..panes.len() {
            app.update(Message::SettingsTab(tab));
            app.route = Route::Settings;
            let _ = app.view();
        }
        app.can_manage_users = false;
        let panes = app.settings_panes();
        assert!(panes.iter().all(|p| p.0 != "Users & Roles"));
        assert_eq!(panes.first().map(|p| p.0.as_str()), Some("Config Lists"));
    }

    #[test]
    fn every_layout_builds_the_shell_and_changes_what_is_shown() {
        use appearance::{Appearance, Layout, LAYOUTS};
        let mut app = app();
        let before = appearance::layout();
        for layout in LAYOUTS {
            appearance::set(Appearance { layout, ..Appearance::default() });
            for width in [1400.0, 900.0, 500.0] {
                app.window_width = width;
                let _ = app.view();
            }
        }
        app.window_width = 1400.0;
        appearance::set(Appearance { layout: Layout::TopNav, ..Appearance::default() });
        assert!(!app.effective_layout().has_sidebar());
        appearance::set(Appearance { layout: Layout::Hybrid, ..Appearance::default() });
        assert!(app.sidebar_icons_only() && app.effective_layout().has_top_nav());
        app.window_width = 500.0;
        assert_eq!(app.effective_layout(), Layout::Default, "a phone always gets the drawer");
        appearance::set(Appearance { layout: before, ..Appearance::default() });
    }

    #[test]
    fn new_sale_new_purchase_and_new_invoice_open_an_empty_form_not_the_list() {
        use memonbooks::frontend::views::workflows::workflow_view::Mode;
        let mut app = app();
        for kind in [Kind::SaleInvoice, Kind::PurchaseInvoice, Kind::JournalVoucher] {
            app.update(Message::NewDocument(kind));
            assert_eq!(app.route, Route::Doc(kind));
            assert_eq!(app.workflow.mode, Mode::Form);
            let draft = app.workflow.draft.as_ref().expect("an empty record");
            assert_eq!((draft.kind, draft.id), (kind, None));
        }
        app.update(Message::Maintain(maintain_view::Message::Customers(customers_view::Message::OpenDocument(None))));
        assert_eq!(app.workflow.mode, Mode::Form);
        assert_eq!(app.workflow.kind, Kind::SaleInvoice);
        app.update(Message::Maintain(maintain_view::Message::Vendors(vendors_view::Message::OpenDocument(None))));
        assert_eq!(app.workflow.kind, Kind::PurchaseInvoice);
    }

    #[test]
    fn unposting_deleting_and_logging_out_ask_first_and_run_only_when_confirmed() {
        let mut app = app();
        app.update(Message::Logout);
        assert!(app.confirm.is_some(), "a question, not a log-out");
        assert!(app.session.is_some());
        app.update(Message::CancelConfirm);
        assert!(app.confirm.is_none() && app.session.is_some());
        app.update(Message::Logout);
        app.update(Message::Confirmed);
        assert!(app.session.is_none(), "confirmed: now logged out");
        let mut app = self::app();
        app.update(Message::Workflow(workflow_view::Message::Unpost));
        assert_eq!(app.confirm.as_ref().unwrap().2, "Unpost");
        app.update(Message::Workflow(workflow_view::Message::Delete(0)));
        assert_eq!(app.confirm.as_ref().unwrap().2, "Yes, delete", "a new question replaces the old one");
    }

    #[test]
    fn a_success_message_from_a_page_becomes_one_toast_that_expires() {
        let mut app = app();
        assert!(app.toast.is_none());
        app.workflow.message = Some("Saved.".into());
        app.sync_toast();
        assert_eq!(app.toast.as_ref().unwrap().0, "Saved.");
        app.toast = None;
        app.sync_toast();
        assert!(app.toast.is_none(), "the same message does not toast twice");
        app.toast = Some(("x".into(), std::time::Instant::now() - toast::SHOW_FOR));
        app.update(Message::Tick);
        assert!(app.toast.is_none(), "after 2.4 seconds it goes");
    }

    #[test]
    fn every_route_builds_and_the_shell_adapts_to_the_window_width() {
        let mut app = app();
        let routes: Vec<Route> = NAV_GROUPS.iter().flat_map(|(_, i)| i.iter().map(|(r, _, _)| *r)).collect();
        for route in routes {
            app.update(Message::Navigate(route));
            for theme in [Theme::Light, Theme::Dark] {
                app.theme = theme;
                for width in [1280.0, 820.0, 390.0] {
                    app.window_width = width;
                    let _ = app.view();
                }
            }
        }
        app.window_width = 390.0;
        assert!(app.is_mobile());
        app.window_width = 820.0;
        assert!(app.is_mobile(), "a tablet gets the drawer, as in the artifact");
        app.window_width = 1280.0;
        assert!(!app.is_mobile());
        assert!(!app.sidebar_icons_only());
    }

    #[test]
    fn all_22_reports_of_the_artifact_have_a_screen() {
        const EXISTING: [&str; 5] = [
            "Balance Sheet",
            "Profit & Loss",
            "Trial Balance",
            "General Ledger",
            "General Journal",
        ];
        let names: Vec<&str> = REPORT_GROUPS.iter().flat_map(|(_, r)| r.iter().copied()).collect();
        assert_eq!(names.len(), 22);
        for name in names {
            assert!(
                EXISTING.contains(&name)
                    || document_report_view::can_build(name)
                    || ledger_report_view::which(name).is_some(),
                "{name} has no screen"
            );
        }
    }

    #[test]
    fn every_menu_item_has_an_icon_from_the_bundled_font() {
        let face = ttf_parser::Face::parse(fonts::ICONS_TTF, 0).expect("icon font parses");
        for (_, label, glyph) in NAV_GROUPS.iter().flat_map(|(_, items)| items.iter()) {
            let mut chars = glyph.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else {
                panic!("{label}: icon is not a single character");
            };
            assert!(
                face.glyph_index(ch).is_some(),
                "{label}: icon missing from lucide.ttf"
            );
        }
    }
}
