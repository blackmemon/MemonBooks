# MemonBooks — Project Specification

**Status:** architecture rules and constraints are fixed; the folder layout in Section 2 follows the code and is updated with it
**Stack:** Rust + iced 0.13 + rusqlite (desktop only)
**Last updated:** 2026-11-28

> **Note on naming:** the product and crate are `MemonBooks` / `memonbooks`. The first version of this file spelled it "MemomBooks"; that was a typo.

---

## 0. Instructions for the Coding Agent (Claude Code)

You are implementing this project end-to-end. Treat this document as the single source of truth.

1. **Do not re-architect the folder structure.** Section 2 follows the code; if a file is genuinely missing for something you're implementing, add it in the most consistent existing location and update Section 2 — don't invent new top-level modules.
2. **Scaffold first.** Create every directory and file listed in Section 2 as empty stub modules (with `// TODO` and correct `pub mod` wiring through `mod.rs`/`lib.rs`) before writing real logic.
3. **Follow the Development Order in Section 5 sequentially.** Do not jump ahead to POS or HR before the accounting core (chart of accounts → journal entries → general ledger → trial balance) is working and tested.
4. **Money is never `f32`/`f64`.** Use a fixed-point/decimal-safe type for every monetary field (e.g. the `rust_decimal` crate — this is a suggestion, not a mandate; pick one and use it everywhere consistently).
5. **Apply the White Theme (Section 6) from the start.** Wire the tokens into `frontend/components/colors.rs` and `frontend/components/typography.rs` during foundation setup (Development Order step 1) — no hardcoded hex colors anywhere else in the frontend.
6. **Every posted journal entry must satisfy Total Debits = Total Credits** — enforce this at the transaction engine level, not just in the UI.
7. **Write tests as you go**, under `tests/`, matching the module you just built — not as a final pass at the end.
8. **Run `cargo build` and `cargo test` after each completed phase** before moving to the next.
9. **Keep packaging code (`packaging/`) free of business logic.**
10. Ask for clarification only if something is genuinely ambiguous or contradictory — not for style preferences already decided in this doc.

---

## 1. Technology Constraints

- Rust only.
- Iced only for the desktop UI.
- Targets: macOS App Store, Microsoft Store (Windows), and Linux Flatpak.
- No Electron, Tauri, Flutter, React, web frontend, or browser runtime.
- Business logic runs inside the Rust desktop application.
- Double-entry accounting is mandatory.
- Use fixed-point/decimal-safe money handling; never binary floating point for monetary values.

---

## 2. Project Structure

The tree below is the source layout as it stands (generated from the working tree; `mod.rs` files are left out, every folder has one that wires its children, and `backend/setup_lists/` holds only its `mod.rs`). Folders outside `src/` (`backend/`, `configs/`, `database/`, `frontend/`) are included by `src/lib.rs` with `#[path = "..."]`. Schema changes are numbered SQL files in `database/migrations/` (one `.sql` per migration, listed in `src/lib.rs::all_migrations()`). [docs/architecture.md](docs/architecture.md) explains how the pieces fit together.

```
MemonBooks/
├── backend/
│   ├── accounting/
│   │   ├── accounts_payable/
│   │   │   ├── aging.rs
│   │   │   ├── payables.rs
│   │   │   └── payments.rs
│   │   ├── accounts_receivable/
│   │   │   ├── aging.rs
│   │   │   ├── collections.rs
│   │   │   └── receivables.rs
│   │   ├── accounting_rules.rs
│   │   ├── advanced_search.rs
│   │   ├── chart_of_accounts.rs
│   │   ├── fiscal_periods.rs
│   │   ├── general_ledger.rs
│   │   ├── journal_entries.rs
│   │   ├── opening_balances.rs
│   │   ├── parties.rs
│   │   ├── period_closing.rs
│   │   └── trial_balance.rs
│   ├── audit/
│   │   ├── activity_logs.rs
│   │   ├── audit_logs.rs
│   │   ├── change_history.rs
│   │   └── security.rs
│   ├── backup/
│   │   ├── backup.rs
│   │   ├── backup_schedule.rs
│   │   └── restore.rs
│   ├── banking/
│   │   ├── bank_accounts.rs
│   │   ├── bank_ledger.rs
│   │   ├── bank_reconciliation.rs
│   │   ├── bank_transactions.rs
│   │   └── cash_management.rs
│   ├── core/
│   │   ├── auth/
│   │   │   ├── activation.rs
│   │   │   ├── authentication.rs
│   │   │   ├── licensing.rs
│   │   │   ├── passwords.rs
│   │   │   ├── sessions.rs
│   │   │   └── two_factor.rs
│   │   ├── errors.rs
│   │   ├── logging.rs
│   │   ├── permissions.rs
│   │   ├── reference_code.rs
│   │   ├── roles.rs
│   │   ├── telemetry.rs
│   │   ├── users.rs
│   │   └── validation.rs
│   ├── currency/
│   │   ├── currencies.rs
│   │   ├── currency_conversions.rs
│   │   └── exchange_rates.rs
│   ├── expenses/
│   │   ├── expense_categories.rs
│   │   ├── expense_claims.rs
│   │   └── expenses.rs
│   ├── fixed_assets/
│   │   ├── asset_categories.rs
│   │   ├── assets.rs
│   │   ├── depreciation.rs
│   │   ├── disposals.rs
│   │   └── transfers.rs
│   ├── hr/
│   │   ├── attendance.rs
│   │   ├── employees.rs
│   │   ├── leave.rs
│   │   ├── payroll.rs
│   │   └── salary.rs
│   ├── inventory/
│   │   ├── adjustments.rs
│   │   ├── categories.rs
│   │   ├── items.rs
│   │   ├── products.rs
│   │   ├── stock.rs
│   │   ├── stock_movements.rs
│   │   ├── transfers.rs
│   │   └── warehouses.rs
│   ├── master_lists/
│   │   ├── hr_reports.rs
│   │   ├── hr_rules.rs
│   │   └── settings_store.rs
│   ├── notifications/
│   │   ├── email.rs
│   │   ├── notifications.rs
│   │   ├── reminders.rs
│   │   ├── sms.rs
│   │   ├── templates.rs
│   │   └── whatsapp.rs
│   ├── organization/
│   │   ├── branches.rs
│   │   ├── companies.rs
│   │   ├── company_profiles.rs
│   │   └── departments.rs
│   ├── parties/
│   │   ├── addresses.rs
│   │   ├── contacts.rs
│   │   ├── customers.rs
│   │   └── vendors.rs
│   ├── pos/
│   │   ├── barcode.rs
│   │   ├── cash_drawer.rs
│   │   ├── payments.rs
│   │   ├── receipts.rs
│   │   ├── sales.rs
│   │   ├── sessions.rs
│   │   └── terminals.rs
│   ├── purchases/
│   │   ├── bills.rs
│   │   ├── debit_notes.rs
│   │   ├── payments.rs
│   │   ├── purchase_orders.rs
│   │   └── vendor_ledger.rs
│   ├── reports/
│   │   ├── account_statement.rs
│   │   ├── accounts_payable.rs
│   │   ├── accounts_receivable.rs
│   │   ├── aging_summary.rs
│   │   ├── balance_sheet.rs
│   │   ├── banking.rs
│   │   ├── barcode.rs
│   │   ├── cash_book.rs
│   │   ├── cash_flow.rs
│   │   ├── dashboard.rs
│   │   ├── document_print.rs
│   │   ├── document_reports.rs
│   │   ├── expenses.rs
│   │   ├── fixed_assets.rs
│   │   ├── general_ledger.rs
│   │   ├── inventory.rs
│   │   ├── ledger_reports.rs
│   │   ├── logo.rs
│   │   ├── pdf.rs
│   │   ├── profit_loss.rs
│   │   ├── purchases.rs
│   │   ├── retained_earnings.rs
│   │   ├── sales.rs
│   │   ├── tax.rs
│   │   ├── template_design.rs
│   │   ├── trial_balance.rs
│   │   └── vat_summary.rs
│   ├── repositories/
│   │   ├── accounting_repository.rs
│   │   ├── banking_repository.rs
│   │   ├── document_repository.rs
│   │   ├── expense_repository.rs
│   │   ├── fixed_asset_repository.rs
│   │   ├── inventory_repository.rs
│   │   ├── master_profiles.rs
│   │   ├── organization_repository.rs
│   │   ├── party_repository.rs
│   │   ├── purchase_repository.rs
│   │   ├── sales_repository.rs
│   │   ├── tax_repository.rs
│   │   └── user_repository.rs
│   ├── sales/
│   │   ├── credit_notes.rs
│   │   ├── invoices.rs
│   │   ├── payments.rs
│   │   └── quotations.rs
│   ├── services/
│   │   ├── accounting_service.rs
│   │   ├── api.rs
│   │   ├── auth_service.rs
│   │   ├── banking_service.rs
│   │   ├── commands.rs
│   │   ├── document_service.rs
│   │   ├── expense_service.rs
│   │   ├── fixed_asset_service.rs
│   │   ├── hr_admin_store.rs
│   │   ├── hr_service.rs
│   │   ├── inventory_service.rs
│   │   ├── organization_service.rs
│   │   ├── party_service.rs
│   │   ├── purchase_service.rs
│   │   ├── report_service.rs
│   │   ├── sales_service.rs
│   │   ├── tax_service.rs
│   │   └── transaction_service.rs
│   ├── settings/
│   │   ├── accounting_settings.rs
│   │   ├── company_settings.rs
│   │   ├── invoice_settings.rs
│   │   ├── localization.rs
│   │   ├── numbering.rs
│   │   ├── sync.rs
│   │   └── tax_settings.rs
│   ├── tax/
│   │   ├── tax_rates.rs
│   │   ├── tax_reports.rs
│   │   ├── tax_transactions.rs
│   │   └── vat.rs
│   ├── transactions/
│   │   ├── documents.rs
│   │   ├── transaction.rs
│   │   ├── transaction_engine.rs
│   │   ├── transaction_lines.rs
│   │   ├── transaction_status.rs
│   │   └── transaction_types.rs
│   └── warehouse_layout/
│       ├── layout.rs
│       ├── racks.rs
│       ├── repository.rs
│       └── service.rs
├── configs/
│   ├── app.rs
│   ├── environment.rs
│   ├── font_scale_preference.rs
│   └── theme_preference.rs
├── database/
│   ├── exports/
│   │   ├── csv.rs
│   │   ├── import.rs
│   │   ├── pdf.rs
│   │   └── xlsx.rs
│   ├── seeds/
│   └── database.rs
├── frontend/
│   ├── assets/
│   ├── components/
│   │   ├── appearance.rs
│   │   ├── attendance_grid.rs
│   │   ├── badges.rs
│   │   ├── bank_card.rs
│   │   ├── borders.rs
│   │   ├── bulk_action_bar.rs
│   │   ├── button.rs
│   │   ├── calendar.rs
│   │   ├── card_blocks.rs
│   │   ├── checkbox.rs
│   │   ├── colors.rs
│   │   ├── confirmation.rs
│   │   ├── data_table.rs
│   │   ├── datepicker.rs
│   │   ├── dialogs.rs
│   │   ├── dropdown.rs
│   │   ├── employee_card.rs
│   │   ├── flow_row.rs
│   │   ├── font_scale.rs
│   │   ├── fonts.rs
│   │   ├── headers.rs
│   │   ├── icons.rs
│   │   ├── inputs.rs
│   │   ├── labels.rs
│   │   ├── list_page.rs
│   │   ├── logo.rs
│   │   ├── notification.rs
│   │   ├── page_header.rs
│   │   ├── panels.rs
│   │   ├── pos_counter.rs
│   │   ├── record_drawer.rs
│   │   ├── record_preview.rs
│   │   ├── row_snap.rs
│   │   ├── scrollbar.rs
│   │   ├── search.rs
│   │   ├── section_heading.rs
│   │   ├── shadows.rs
│   │   ├── sidebar.rs
│   │   ├── spacing.rs
│   │   ├── states.rs
│   │   ├── table.rs
│   │   ├── tabs.rs
│   │   ├── template_paper.rs
│   │   ├── tile_card.rs
│   │   ├── toolbar.rs
│   │   ├── topbar.rs
│   │   └── typography.rs
│   ├── i18n/
│   │   ├── ar.rs
│   │   ├── en.rs
│   │   └── ur.rs
│   └── views/
│       ├── accounting/
│       │   ├── maintain/
│       │   │   ├── bank_accounts_view.rs
│       │   │   ├── chart_of_accounts_view.rs
│       │   │   ├── customers_view.rs
│       │   │   ├── maintain_view.rs
│       │   │   └── vendors_view.rs
│       │   ├── general_ledger_view.rs
│       │   ├── ledger_view.rs
│       │   └── trial_balance_view.rs
│       ├── auth/
│       │   ├── login_view.rs
│       │   └── password_change_view.rs
│       ├── dashboard/
│       │   └── dashboard_view.rs
│       ├── hr/
│       │   ├── hr_admin_view.rs
│       │   ├── hr_pages.rs
│       │   └── portal_view.rs
│       ├── inventory/
│       │   ├── items_view.rs
│       │   ├── lists_view.rs
│       │   ├── warehouse_stock_view.rs
│       │   └── warehouses_view.rs
│       ├── pos/
│       │   └── pos_view.rs
│       ├── reports/
│       │   ├── document_report_view.rs
│       │   ├── ledger_report_view.rs
│       │   ├── report_page.rs
│       │   └── reports_view.rs
│       ├── search/
│       │   └── advanced_search_view.rs
│       ├── settings/
│       │   ├── companies_view.rs
│       │   ├── settings_view.rs
│       │   ├── system_settings_view.rs
│       │   ├── templates_view.rs
│       │   └── users_view.rs
│       ├── setup/
│       │   ├── master_list_view.rs
│       │   └── setup_lists_view.rs
│       └── workflows/
│           └── workflow_view.rs
├── src/
│   ├── bin/
│   │   ├── clear_demo_data.rs
│   │   ├── native_ui_check.rs
│   │   └── seed_demo_data.rs
│   ├── demo_data.rs
│   ├── lib.rs
│   ├── main.rs
│   └── shot.rs
├── tests/
│   ├── accounting/
│   │   └── main.rs
│   ├── banking/
│   │   └── main.rs
│   ├── expenses/
│   │   └── main.rs
│   ├── fixed_assets/
│   │   └── main.rs
│   ├── inventory/
│   │   └── main.rs
│   ├── pos/
│   │   └── main.rs
│   ├── purchases/
│   │   └── main.rs
│   ├── reports/
│   │   └── main.rs
│   ├── sales/
│   │   └── main.rs
│   ├── style_consistency/
│   │   └── main.rs
│   ├── tax/
│   │   └── main.rs
│   ├── flows.rs
│   └── workflows.rs
├── tools/
│   └── artifact-render/
│       ├── .gitignore
│       ├── package.json
│       └── render.js
├── .gitignore
├── CHANGELOG.md
├── Cargo.lock
├── Cargo.toml
├── LICENSE
├── PROJECT_SPEC.md
├── Project_Structure.txt
├── README.md
└── rust-toolchain.toml

```

### How this layout differs from the first version of this spec

1. The UI styles and reusable widgets are one flat folder, `frontend/components/` (not `frontend/styles/` plus `frontend/components/common/`); there is no `loading.rs`, `modal.rs`, `pagination.rs` or `input_field.rs` (the dialogs live in `dialogs.rs` and `confirmation.rs`, pagination in `list_page.rs` and `data_table.rs`, inputs in `inputs.rs`).
2. Screens are `frontend/views/<area>/<name>_view.rs`; the 14 document screens share `workflows/workflow_view.rs`, and the master lists share `setup/master_list_view.rs` and `setup/setup_lists_view.rs`. The old `journal_entry_view.rs`, `bank_of_accounts_view.rs`, `warehouse_view.rs` and `views/sales/` no longer exist.
3. Added later: `backend/warehouse_layout/`, `backend/master_lists/`, `backend/setup_lists/`, `backend/services/{auth_service,document_service,hr_service,hr_admin_store}.rs`, `backend/transactions/documents.rs`, `backend/reports/{dashboard,document_print,template_design,pdf,logo,...}.rs`, `src/shot.rs` (screenshot mode), `src/demo_data.rs`, `src/bin/*`, `tools/artifact-render/`, `assets/` (fonts and logo) and `docs/artifact-design/` (the design the UI must match).
4. Test targets: one integration target per domain folder (`tests/<area>/main.rs`) plus `tests/workflows.rs`, `tests/flows.rs` and `tests/style_consistency/`.
5. Stub modules kept for later: `backend/services/{api,commands,transaction_service}.rs`, `backend/core/telemetry.rs`, `frontend/i18n/*`, most of `backend/settings/*`.

Any further structural change should be recorded here and in `docs/architecture.md` in the same commit.

---

## 3. Architecture Rules

- Iced View → Service → Repository → Database.
- Frontend must never directly manipulate database tables.
- Sales, purchases, POS, expenses, banking, inventory, and payroll must post accounting effects through the transaction engine.
- Every posted journal entry must satisfy Total Debits = Total Credits.
- Posted accounting entries are immutable; corrections use reversals/corrective transactions.
- Fiscal periods support open and closed/locked states with permission checks.
- Audit records cover posting, reversal, security events, configuration changes, and other important actions.
- Financial reports derive from ledger data instead of storing duplicated totals.
- Multi-table financial posting must be atomic: all changes commit or none commit.
- Keep platform-specific packaging code isolated under `packaging/`.

---

## 4. Core Accounting Flow

```
Business Event → Transaction Service → Transaction Engine → Journal Entry → General Ledger → Trial Balance → Financial Reports
```

**Hard invariant:** Total Debits = Total Credits for every posted journal entry.

---

## 5. Development Order

1. Cargo/Iced application foundation — **including White Theme setup (Section 6): `components/colors.rs`, `components/fonts.rs`, `components/typography.rs` wired before any view is built.**
2. Configuration, errors, logging, validation, and database.
3. Companies, branches, departments, currencies.
4. Users, authentication, roles, permissions, sessions, 2FA.
5. Chart of accounts and fiscal periods.
6. Journal entries and transaction engine.
7. General ledger and trial balance.
8. Opening balances and period closing.
9. Customers/vendors and AR/AP.
10. Sales and purchases.
11. Inventory and stock movements.
12. Banking and reconciliation.
13. Expenses and fixed assets.
14. Tax/VAT.
15. Reports and CSV/PDF/XLSX exports.
16. POS.
17. HR/payroll.
18. Notifications, backup/restore, licensing and activation.
19. Iced views/dashboards module by module.
20. Automated tests and cross-platform packaging.

---

## 6. UI Design System — White Theme

> **Superseded in part.** The shipped UI follows the design artifact (`docs/artifact-design/Memonbooks.html`) with a dark and a light theme (`Theme::{Dark, Light}` in `frontend/components/colors.rs`), Geist and Lucide fonts bundled in `assets/fonts/`, and a 14 px base size. The real token values, type scale and component rules are in [docs/design.md](docs/design.md); the table below is the original brief and is kept for the semantic roles (positive / negative / warning).

Original brief: a single light theme; token names use a `white_` prefix so a `dark_` set could be added later.

### Typography
- **Font:** originally the system default; the app now bundles Geist (text) and Lucide (icons).
- **Base size:** originally 12; now 14.

### Color Tokens

| Token | Hex | Role |
|---|---|---|
| `white_primary` | `#51A2FF` (superseded: now `#2563EB`, see design.md 5.5) | Primary accent — buttons, active nav item, links, focus rings |
| `white_positive_bg` | `#C6F1CE` | Success / positive background (badges, toasts, confirmations) |
| `white_positive_front` | `#006400` | Success / positive text & icon color |
| `white_negative_bg` | `#FFC8CE` | Error / negative background (validation errors, destructive confirmations) |
| `white_negative_front` | `#9C000A` | Error / negative text & icon color |
| `white_warning_bg` | `#FFEBA0` | Warning background (pending states, unsaved-changes notices) |
| `white_warning_front` | `#9C5A00` | Warning text & icon color |

> **Assumption:** the last two hex values (`#FFEBA0`, `#9C5A00`) weren't explicitly labeled in the source — mapped as a warning background/front pair following the same bg/front convention as positive and negative. Correct this table if that assumption is wrong.

### Suggested implementation (`frontend/components/colors.rs`)

```rust
use iced::Color;

// Typography
pub const BASE_FONT_SIZE: f32 = 12.0;

// Primary
pub const WHITE_PRIMARY: Color = Color::from_rgb8(0x51, 0xA2, 0xFF);

// Positive / success
pub const WHITE_POSITIVE_BG: Color = Color::from_rgb8(0xC6, 0xF1, 0xCE);
pub const WHITE_POSITIVE_FRONT: Color = Color::from_rgb8(0x00, 0x64, 0x00);

// Negative / error
pub const WHITE_NEGATIVE_BG: Color = Color::from_rgb8(0xFF, 0xC8, 0xCE);
pub const WHITE_NEGATIVE_FRONT: Color = Color::from_rgb8(0x9C, 0x00, 0x0A);

// Warning
pub const WHITE_WARNING_BG: Color = Color::from_rgb8(0xFF, 0xEB, 0xA0);
pub const WHITE_WARNING_FRONT: Color = Color::from_rgb8(0x9C, 0x5A, 0x00);
```

Adjust the exact API (`Color::from_rgb8` etc.) to match whichever Iced version is pinned in `Cargo.toml`.

**Usage rule:** no hex literals anywhere outside `components/colors.rs`. Every component and view imports these constants.

---

## 7. Platform Packaging

- **macOS:** native `.app` and Mac App Store packaging/signing configuration.
- **Windows:** MSIX packaging for Microsoft Store.
- **Linux:** Flatpak manifest, desktop entry, icons, permissions and metadata.
- No business logic inside packaging scripts.

---

## 8. Foundation Definition of Done

- App starts on macOS, Windows and Linux.
- Iced UI runs without a web runtime.
- Fresh database can be created through migrations.
- Company and chart of accounts can be created/seeded.
- Fiscal period can be opened and closed.
- Balanced journal can be posted.
- Unbalanced journal is rejected.
- Posted entries appear in General Ledger and Trial Balance.
- Reports derive from ledger data.
- Important accounting/security actions are audited.
- Accounting invariants have automated tests.
- White Theme tokens render consistently across all built views (no hardcoded colors).
