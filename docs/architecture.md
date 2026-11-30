# MemonBooks – Architecture

Related documents: [README](../README.md) · [PRD](prd.md) · [Design](design.md) · [Database](database.md) · [API / service layer](api.md) · [Security](security.md) · [Implementation](project-implementation.md) · [Feature development](feature-development.md)

## Table of contents

1. [Overview](#1-overview)
2. [Technology stack](#2-technology-stack)
3. [Source layout](#3-source-layout)
4. [Layers and dependency rule](#4-layers-and-dependency-rule)
5. [Start-up sequence](#5-start-up-sequence)
6. [UI architecture (Elm style)](#6-ui-architecture-elm-style)
7. [Data flow: posting a transaction](#7-data-flow-posting-a-transaction)
8. [Workflows](#8-workflows)
9. [Module map](#9-module-map)
10. [Cross-cutting concerns](#10-cross-cutting-concerns)
11. [Binaries and packaging](#11-binaries-and-packaging)
12. [Open questions](#12-open-questions)

---

## 1. Overview

MemonBooks is a single-process, offline, native desktop application written in Rust. There is no server, no HTTP API and no network access: the UI, the business rules and the SQLite database all run inside one executable. The source layout is recorded in `PROJECT_SPEC.md` (§2); the rule *"Iced View → Service → Repository → Database"* is its Architecture Rule (§3).

```mermaid
flowchart TB
    subgraph Process["memonbooks process"]
        UI["frontend/ – iced views + components"]
        SVC["backend/services/* – application services"]
        DOM["backend/domain modules – models, rules, validation"]
        REPO["backend/repositories/* – SQL"]
        DB[("SQLite file<br/>memonbooks.sqlite3")]
        UI --> SVC --> REPO --> DB
        SVC --> DOM
        REPO --> DOM
    end
    FS[("Data dir: uploads/, exports/,<br/>logs/, *_preference.txt")]
    UI -- "rfd file dialogs, std::fs" --> FS
```

## 2. Technology stack

All versions are from `Cargo.toml`.

| Concern | Crate / tool |
|---------|--------------|
| Language | Rust 2021, toolchain channel `stable` (`rust-toolchain.toml`) |
| UI | `iced` 0.13 (features `lazy`, `canvas`, `svg`, `advanced`), wgpu renderer |
| Database | `rusqlite` 0.32 (`bundled`, `chrono`) |
| Money | `rust_decimal` 1, `rust_decimal_macros` 1 |
| Errors / logging | `thiserror` 2, `log` 0.4, `simplelog` 0.12 |
| Paths | `directories` 5 |
| Passwords / 2FA | `argon2` 0.5, `totp-rs` 5, `rand` 0.8 |
| Licence signing | `hmac` 0.12, `sha2` 0.10 |
| Export | `rust_xlsxwriter` 0.79, `printpdf` 0.7, `png` 0.17, `qrcode` 0.15 |
| Import | `zip` 2.4 (deflate), `quick-xml` 0.41 (XLSX reading); CSV parser is hand-written |
| Native file dialog | `rfd` 0.15 with the `gtk3` feature (blocking `FileDialog`) |
| Theme detection | `dark-light` 1 |
| Dev | `ttf-parser` 0.25 (font tests) |

No HTTP client, no async runtime and no ORM are used. The `update` functions run blocking calls directly (no `iced::Task` chains for I/O), which is why `rfd` uses `gtk3`.

## 3. Source layout

```
MemonBooks/
├── Cargo.toml, rust-toolchain.toml, CHANGELOG.md, PROJECT_SPEC.md
├── src/
│   ├── main.rs            composition root + iced application (App, Route, Message)
│   ├── lib.rs             crate root: #[path] wiring + all_migrations()
│   ├── shot.rs            screenshot mode (cargo feature `screenshot`)
│   ├── demo_data.rs       DEMO- tagging helpers
│   └── bin/               seed_demo_data, clear_demo_data, native_ui_check
├── backend/               business logic (no UI types)
│   ├── core/              errors, validation, roles, permissions, users, auth/, logging
│   ├── accounting/        chart of accounts, fiscal periods, GL, trial balance, closing
│   ├── transactions/      Transaction, TransactionLine, engine, documents (workflow Kind)
│   ├── services/          application services called by views
│   ├── repositories/      SQL + schema migrations
│   ├── sales/ purchases/ inventory/ banking/ expenses/ fixed_assets/ tax/ hr/
│   ├── parties/ organization/ currency/ pos/ reports/ settings/ notifications/
│   ├── audit/ backup/ warehouse_layout/ master_lists/ setup_lists/ (Business Setup, Stores/Units/Categories lists, app settings)
├── database/              database.rs (connection, runner), exports/ (csv, xlsx, pdf, import), migrations/
├── configs/               app.rs (paths), environment.rs, theme/font-scale preference files
├── frontend/
│   ├── components/        every style and reusable widget (see design.md)
│   ├── views/             screens: accounting (maintain/, general ledger), auth, dashboard, hr, inventory, pos, reports, search, settings, setup, workflows (the 14 documents)
│   └── i18n/              en/ur/ar stubs (one line each)
├── assets/                fonts/ (Geist, Lucide), logo/ (mark and wordmark SVG)
├── tools/artifact-render/ Node script that renders the design artifact for comparison
├── packaging/             linux/flatpak, macos, windows (no business logic)
├── tests/                 integration tests per domain + style_consistency + workflows.rs
└── docs/                  this documentation, user guide, design reference images
```

The root crate is `memonbooks`. Because `backend/`, `configs/`, `database/` and `frontend/` sit outside `src/`, `src/lib.rs` includes them with `#[path = "../backend/mod.rs"]` etc.

## 4. Layers and dependency rule

```mermaid
flowchart LR
    V[frontend/views] --> S[backend/services]
    S --> R[backend/repositories]
    R --> D[(Database)]
    V --> C[frontend/components]
    S --> M[domain models + rules]
    R --> M
    V -. "only main.rs bootstrap<br/>and some exports" .-> R
```

| Layer | Responsibility | May depend on |
|-------|----------------|---------------|
| `frontend/components` | styles, tokens, reusable widgets; no business logic | iced, `colors`, `typography`, `spacing` |
| `frontend/views` | screen state, `Message`, `update`, `view`; calls services | components, services, domain types |
| `backend/services` | one service per area; permission checks (auth), orchestration | repositories, domain |
| `backend/repositories` | SQL, transactions, migrations for their tables | `Database`, domain |
| domain modules | models, `Validate` impls, pure rules (`transaction_engine`, `fiscal_periods`) | `core`, `rust_decimal` |

Exception recorded in `src/main.rs`: the composition root talks to repositories directly for one-time bootstrap (default company, admin user, fiscal period) because no session exists yet.

## 5. Start-up sequence

```mermaid
sequenceDiagram
    participant M as main()
    participant C as AppConfig
    participant L as logging
    participant D as Database
    participant B as Bootstrap
    participant I as iced::application
    M->>C: load() – resolve data dir (creates it), env from MEMONBOOKS_ENV
    M->>L: init() – log file (+ terminal in debug)
    M->>D: open(path) – foreign_keys ON, schema_migrations
    M->>D: run_migrations(all_migrations())
    M->>B: ensure_default_company() – "My Company", USD, FY (current year)
    M->>B: ensure_default_admin() – role + admin + random password in log
    M->>B: load_startup_user() – first active user
    M->>M: Ctx {db, company_id, current_user_id, export_dir, uploads_dir}
    M->>M: load theme_preference.txt (else OS theme), font_scale_preference.txt
    M->>I: load fonts (Geist Regular/Medium/SemiBold/Bold, Lucide) and run App
```

Important: `load_startup_user` is documented in code as a *temporary development startup session* – the app opens directly as the first active user and the login screen is only shown after signing out / switching user. See [security.md](security.md).

## 6. UI architecture (Elm style)

`App` in `src/main.rs` owns `Route`, the `Ctx`, the session user, theme, font scale, sidebar state and one `State` per view. Each view module exposes:

```rust
pub struct State { .. }          // screen state
pub enum Message { .. }          // user intents
pub fn update(state: &mut State, message: Message, ctx: &Ctx)   // may call services
pub fn view(state: &State, theme: Theme) -> Element<'_, Message>
```

`App::update` maps wrapper messages (for example `Message::Login(login_view::Message)`) to the view's `update`; `App::view` renders the login screen when there is no session, the forced password-change screen when `must_change_password` is set, otherwise the sidebar, top bar and the active route, with dialogs, drawers and the command palette pushed as layers. Routes come from `NAV_GROUPS`: Overview (Dashboard, General Ledger, Advanced Search), Sales, Purchases and Money (the 14 documents), Contacts & Banking (Customers, Vendors, Bank Accounts, Chart of Accounts), Inventory (Items, Warehouses, Stores, Units, Categories), HR & Payroll (Employees, HR Admin), Business (Point of Sale, Reports, Business Setup, Settings, Companies). The keyboard subscription handles Ctrl/Cmd+K (palette) and Escape.

Process-global UI state is limited to the font scale and window width (atomics in `font_scale.rs`) so size getters need no context.

## 7. Data flow: posting a transaction

```mermaid
sequenceDiagram
    participant V as View (e.g. journal_entry_view)
    participant S as AccountingService
    participant R as AccountingRepository
    participant E as transaction_engine
    participant DB as SQLite (one tx)
    V->>S: post_transaction(&Transaction)
    S->>R: post_transaction
    R->>R: find fiscal period for date
    R->>E: validate_for_posting(transaction, period)
    E-->>R: Err(Validation) if unbalanced / not draft / wrong company / outside or closed period
    R->>DB: BEGIN
    R->>DB: INSERT transactions + transaction_lines (status posted)
    R->>DB: INSERT audit_logs (same transaction)
    R->>DB: COMMIT
    R-->>S: posted Transaction
    S-->>V: Ok / AppError (shown inline)
```

`Transaction::is_balanced` compares `total_debits()` with `total_credits()` as `Decimal`. A posted transaction is immutable; `reverse_transaction` builds a mirror transaction (`Transaction::build_reversal`) and links both rows.

## 8. Workflows

### 8.1 Document lifecycle (native workflows)

The 23 `Kind`s in `backend/transactions/documents.rs` share one schema-driven model and storage (`workflow_*` tables, [database.md](database.md#611-native-document-workflows-2000)) behind `DocumentService`/`DocumentRepository`. **Status: Implemented.** `frontend/views/workflows/workflow_view.rs` is the one list, form and preview for all 14 document routes (Quotation to Return, the five money kinds, purchases), with Load Template, Archive, Unpost/Reverse and editable numbers; the backend is tested in `tests/workflows.rs` and `tests/flows.rs`. Master kinds (Account, Vendor, Item, Customer, Location) can be imported from CSV/XLSX through `DocumentService::import`, but no view calls it yet.

```mermaid
flowchart LR
    A[New / edit document<br/>DocumentService.save] --> B{Validate<br/>fields}
    B -- invalid --> A
    B -- ok --> C[DocumentRepository.save<br/>revision +1]
    C --> D{Posting kind?}
    D -- yes --> E[Build Transaction<br/>engine validation]
    E --> F[(One SQLite transaction:<br/>document, ledger, subledger, stock)]
    D -- no --> F
    Q[Quotation] --> SO[Sale Order] --> DC[Delivery Challan] --> SI[Sale Invoice]
    PO[Purchase Order] --> GR[Goods Receipt] --> PI[Purchase Invoice]
```

"Document, ledger, subledger and stock changes commit together" is the stated contract of `document_repository.rs`.

### 8.2 Login

```mermaid
flowchart TD
    L[Login screen] --> U[AuthService.login_with_credentials]
    U -- "wrong user / password / inactive" --> E["Generic error:<br/>invalid username or password"]
    U -- ok, 2FA off --> P{must_change_password?}
    U -- ok, 2FA on --> T[Enter TOTP code<br/>login_with_two_factor_code]
    T -- valid --> P
    T -- invalid --> E2[invalid two-factor code]
    P -- yes --> CP[Forced password change screen]
    P -- no --> H[Home]
    CP --> H
```

### 8.3 Import / export (CSV export has screens; import, XLSX and PDF are library code only)

```mermaid
flowchart LR
    F[CSV / XLSX file] --> RD[exports::import::read<br/>≤ 20 MB]
    RD --> DS[DocumentService.import<br/>header match, validate, save]
    DS --> OK[(imported, skipped counts)]
    V[List / report screens] --> EX[exports::csv::export_csv]
    EX --> OUT[exports/ in data dir]
    X[export_xlsx / export_pdf] -. library only, no screen .-> OUT
```

## 9. Module map

| Area | Domain module(s) | Service | Repository | View(s) |
|------|------------------|---------|------------|---------|
| Chart of accounts, GL, trial balance | `accounting/`, `transactions/` | `accounting_service` | `accounting_repository` | `accounting/maintain/chart_of_accounts_view`, `accounting/general_ledger_view`, `accounting/trial_balance_view` |
| Parties | `parties/` | `party_service` | `party_repository` | `accounting/maintain/customers_view`, `vendors_view` |
| Banking | `banking/` | `banking_service` | `banking_repository` | `accounting/maintain/bank_accounts_view` |
| Inventory and warehouses | `inventory/`, `warehouse_layout/`, `master_lists/` | `inventory_service`, `warehouse_layout/service` | `inventory_repository`, `warehouse_layout/repository` | `inventory/items_view`, `lists_view` (Stores, Units, Categories), `warehouses_view`, `warehouse_stock_view`, `setup/master_list_view` |
| Documents (14 kinds), templates, numbering | `transactions/documents`, `reports/template_design`, `settings/numbering` | `document_service` | `document_repository` | `workflows/workflow_view`, `settings/templates_view` |
| Dashboard, search, reports | `reports/` | `report_service` | (reads via accounting/party repos) | `dashboard/dashboard_view`, `search/advanced_search_view`, `reports/*` |
| POS | `pos/` | `sales_service` | `sales_repository` | `pos/pos_view` |
| Business Setup (tax, fixed assets, ...) | `setup_lists/`, `tax/`, `fixed_assets/` | `tax_service`, `fixed_asset_service` | `tax_repository`, `fixed_asset_repository` | `setup/setup_lists_view` |
| HR and payroll | `hr/` | `hr_service`, `hr_admin_store`, `organization_service` | `organization_repository` | `hr/hr_admin_view`, `hr_pages`, `portal_view` |
| Organisation | `organization/` | `organization_service` | `organization_repository` | `settings/companies_view` |
| Users, auth, settings | `core/`, `settings/` | `auth_service` | `user_repository` | `auth/*`, `settings/settings_view`, `system_settings_view`, `users_view` |
| Backup | `backup/` | - | - | none yet |

Empty or stub modules (single comment line or `// TODO`): `services/api.rs`, `services/commands.rs`, `services/transaction_service.rs`, `core/telemetry.rs`, `audit/activity_logs.rs`, `audit/change_history.rs`, the `backend/settings/*` files except `mod.rs` and `numbering.rs`, `frontend/i18n/*`, (the old `frontend/components` stubs were removed).

## 10. Cross-cutting concerns

| Concern | Implementation |
|---------|----------------|
| Errors | `AppError` (`Database`, `Migration`, `Io`, `Config`, `Validation`, `NotFound`, `Internal`) via `thiserror`; `AppResult<T>` everywhere; views show `error`/`message` strings inline |
| Validation | `Validate` trait + helpers in `core/validation.rs` (`require_non_empty`, `require_max_length`, `require_non_negative`, `require_positive`) |
| Logging | `simplelog`: file `<data>/logs/memonbooks.log`; Debug level in development/test, Info in production; terminal logger added when the level is Debug |
| Environment | `MEMONBOOKS_ENV` = `production`/`prod`, `test`, `development`/`dev`; default is development for debug builds, production for release |
| Audit | `audit_logs` row written inside the posting transaction (`audit::audit_logs::record`) |
| Money | `rust_decimal::Decimal` only |
| Multi-company | `company_id` on all business tables; `Ctx.company_id` |

## 11. Binaries and packaging

| Binary | Source | Purpose |
|--------|--------|---------|
| `memonbooks` | `src/main.rs` | the application |
| `seed_demo_data` | `src/bin/seed_demo_data.rs` | fill the configured DB with `DEMO-` data through the services |
| `clear_demo_data` | `src/bin/clear_demo_data.rs` | remove it |
| `native_ui_check` | `src/bin/native_ui_check.rs` | render real widgets against an in-memory DB for visual checks; never opens a user's DB |

### Screenshots and artifact comparison

The UI is held to the design artifact `docs/artifact-design/Memonbooks.html` by rendering both and comparing:

* **The artifact:** `tools/artifact-render/render.js` (Playwright; set `CHROME=` to use an installed browser) reads a jobs file and writes one PNG per job, with dark/light, layout, collapsed sidebar and `frame:WxH` for tablet and phone.
* **The app:** built with `--features screenshot`, `src/shot.rs` drives the real window through a jobs file (`MB_JOBS`) and writes PNGs to `MB_SHOT` using `iced::window::screenshot`; a job may carry scripts such as `setup:N`, `report:GROUP:REPORT` or `palette` to open a tab, dialog or palette.
* Both use the same job names so the pairs line up. Commands and job format are in [debugging.md](debugging.md#7-ui-problems); the per-screen record of what matches and what differs is [redesign-progress.md](redesign-progress.md); the deliberate differences are in [design.md](design.md#intentional-differences-from-the-artifact).
* Tests guard the rest: `tests/style_consistency` (no literals outside `components/`), view-construction tests in `src/main.rs`, and `tests/flows.rs` for end-to-end document flows.

Packaging manifests: `packaging/linux/flatpak/` (manifest, `.desktop`, metainfo), `packaging/macos/` (Info.plist, entitlements, icns), `packaging/windows/` (AppxManifest, assets, ico). The Flatpak manifest itself says it has not been built in the author's environment.

## 12. Open questions

1. `src/main.rs` bypasses login at start-up (`load_startup_user`). Is this to be removed before release?
2. Which of the typed modules (`sales/invoices`, `purchases/bills`, …, migrations 1000/1001) and which of the `workflow_*` documents is the long-term source of truth for invoices and bills?
3. Several domain modules (notifications, settings, currency conversions, attendance/leave) have models but no service or view; keep or remove?
4. The services layer is explicit about permission checks only in `auth_service`; should other services check permissions?
5. Should `services/api.rs` / `commands.rs` be deleted, since no API is planned?
6. macOS and Windows builds are targets in `PROJECT_SPEC.md`, but only Linux was verified for this documentation.
