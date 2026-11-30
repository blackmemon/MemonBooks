# MemonBooks – UI Design Standard

This document is the documented UI standard for MemonBooks. It describes what the code in `frontend/components/` actually contains. The source of truth for the look is the artifact `docs/artifact-design/Memonbooks.html`; the app is built to match it, and the remaining differences are listed in [section 11](#intentional-differences-from-the-artifact).

Related documents: [README](../README.md) · [PRD](prd.md) · [Architecture](architecture.md) · [Feature development](feature-development.md) · [Testing & QA](testing-qa.md)

## Table of contents

1. [Project rules](#1-project-rules)
2. [Fonts and icons](#2-fonts-and-icons)
3. [Type scale](#3-type-scale)
4. [Spacing, radii and responsive breakpoints](#4-spacing-radii-and-responsive-breakpoints)
5. [Colours](#5-colours)
6. [Components](#6-components)
7. [Layout patterns](#7-layout-patterns)
8. [Component catalogue](#8-component-catalogue)
9. [Accessibility](#9-accessibility)
10. [Keyboard support](#10-keyboard-support)
11. [Known limitations](#11-known-limitations)
12. [Open questions](#12-open-questions)

---

## 1. Project rules

These rules are enforced partly by review and partly by the regression test `tests/style_consistency/main.rs` (see [testing-qa.md](testing-qa.md)).

| # | Rule | Where it lives / how it is checked |
|---|------|------------------------------------|
| 1 | **All styles live only in `frontend/components/`.** Views (`frontend/views/`) compose components; they never define colours, borders or shadows themselves. | `views_and_components_source_all_styling_from_styles_rs` |
| 2 | **One feature = one function.** Each UI feature (a header, a toolbar, a card, a table row) is one reusable function in `components/`; a view calls it instead of rebuilding it. | Review |
| 3 | **No raw literals** for colour (`Color { .. }` / hex), font family, font size, padding/spacing numbers, hand-built `Border { .. }`, or `\u{...}` glyphs outside `components/`. `Color::WHITE`, `Color::BLACK`, `Color::TRANSPARENT`, a bare `0` padding, and `checkbox(..).size(16)` are the documented exceptions. | `tests/style_consistency` |
| 4 | **Icons only via `icons.rs`.** Each icon is a named constant holding one Lucide code point, drawn with `icons::icon(..)`; never with the text font. | `icons.rs` unit tests check each glyph exists in the font |
| 5 | **Font family is named only in `fonts.rs`.** | `only_fonts_rs_names_a_font_family` |
| 6 | **Row-snap card lists.** Card grids scroll by whole rows through `row_snap.rs`, so a card is never cut at the top or bottom. | `row_snap.rs` |
| 7 | **Shared list page.** Every list screen (documents, customers, vendors, items, setup lists, ...) is built with `list_page` (title block, one-row toolbar, table card, footer) and `tabs::segmented`; screens do not assemble their own page chrome. | `bank_accounts_build_their_page_with_the_shared_list_toolbar` and review |
| 8 | **Responsive breakpoints come from `spacing.rs`** (`BREAKPOINT_NARROW`, `BREAKPOINT_WIDE`, `BREAKPOINT_XWIDE`); pages never hard-code widths. | `spacing::layout_class` |
| 9 | **Type scale comes from `typography.rs`**; sizes are never typed inline. | `tests/style_consistency` |
| 10 | **Dialogs, drawers and pages as in the artifact.** Details open in the 480 px record drawer (`record_drawer`) or a full-page preview (`record_preview`) with a Back button; Add/Edit forms are the artifact's centred dialog (`dialogs::form`) or a form page; confirmations (delete, unpost, reverse, log out) use `confirmation::dialog`; information dialogs use `dialogs::info`. Native OS file dialogs (`rfd`) serve import, attach and logo pictures. | Convention; every dialog sits on `topbar::scrim` |
| 11 | **Field names written once.** Vendor columns, bank fields and warehouse fields are each written in exactly one constant array. | `*_field_names_are_written_only_in_*` tests |
| 12 | **Money is never `f32`/`f64`.** Display only; values are `rust_decimal::Decimal` (stored as TEXT in SQLite). | `PROJECT_SPEC.md`, [database.md](database.md) |

## 2. Fonts and icons

The source of truth for every value below is the artifact design in `docs/artifact-design/Memonbooks.html` (its `THEME TOKENS` block). Nothing from the earlier design remains.

| Asset | File | Licence | Rust constant |
|-------|------|---------|---------------|
| Geist Regular (400) | `assets/fonts/geist/Geist-Regular.ttf` | SIL OFL 1.1 (`assets/fonts/geist/LICENSE`) | `fonts::DEFAULT`, bytes `REGULAR_TTF` |
| Geist Medium (500) | `.../Geist-Medium.ttf` | SIL OFL 1.1 | `fonts::MEDIUM` |
| Geist SemiBold (600) | `.../Geist-SemiBold.ttf` | SIL OFL 1.1 | `fonts::SEMIBOLD` |
| Geist Bold (700) | `.../Geist-Bold.ttf` | SIL OFL 1.1 | `fonts::BOLD` |
| Lucide icon font | `assets/fonts/lucide.ttf` | ISC (`assets/fonts/LICENSE-lucide.txt`) | `fonts::ICONS` |

* All five are embedded with `include_bytes!` (`fonts::EMBEDDED`) and loaded once at start-up in `src/main.rs`.
* Weight use follows the artifact: 500 for buttons, table headings, active nav rows and field labels; 600 for card/dialog headings; 700 for page titles and large figures.
* The iced palette (`Theme::iced()`, used by `.theme(..)` in `main.rs`) carries `--bg`, `--fg`, `--pri`, `--suc`, `--des`, so a widget with no style of its own still draws in artifact colours.
* `icons.rs` holds the icon constants, one Lucide code point each, drawn with `icons::icon(..)`.

## 3. Type scale

Base 14 px (`--fs-base`). Every size is `base x user Font Size multiplier` (`font_scale::scaled`); the window width no longer changes type (`width_factor` is 1.0).

| Multiplier (Settings > Font Size) | Small | Medium (default) | Large | Extra Large |
|---|--:|--:|--:|--:|
| | 0.875 | 1.0 | 1.125 | 1.25 |

| Function | px | Artifact step | Used for |
|----------|---:|---------------|----------|
| `micro()` | 10 | `--fs-10` | smallest text |
| `filter_count()` | 11 | `--fs-11` | count badges |
| `caption()` | 12 | `--fs-12` | table headings, badges, secondary lines |
| `small()` / `profile_name()` | 13 | `--fs-13` | dense lines, sidebar user name |
| `body()` / `label()` / `form_input()` | 14 | `--fs-14` | body, buttons, inputs, table cells |
| `emphasis()` / `panel_title()` | 16 | `--fs-16` | card headings |
| `icon()` | 18 | `.ic` | nav and tile icons |
| `subtitle()` / `app_name()` | 18 | `--fs-18` | dialog headings, brand |
| `title()` / `stat_value()` | 24 | `--fs-24` | page titles, stat figures |
| `display()` | 30 | `--fs-30` | hero figures |

Controls grow with the type scale through `spacing::grown(base)`.

## 4. Spacing, radii and breakpoints

Spacing tokens (`spacing.rs`) are the artifact's `--sp-*`: 1, 2, 4, 5, 6, 8, 10, 12, 14, 16, 18, 20, 24, 30, 32, 40 (`SPACE_n`; `XS`/`SM`/`MD`/`LG`/`XL` = 4/8/16/24/32).

Fixed sizes from the artifact: `TOP_BAR_HEIGHT` 64 (`.hd`, `.sbh`), `CONTROL_HEIGHT` 36 (`.btn`, `.inp`), `CONTROL_HEIGHT_SM` 32, `TABLE_ROW_HEIGHT` 65 (`--rowh`), `TABLE_HEADER_HEIGHT` 36, `CARD_PAD` 20 (`--pad`), `SEARCH_WIDTH` 288, record drawer 480 (`record_drawer`), sidebar `SIDEBAR_WIDTH` 260 / `SIDEBAR_COLLAPSED_WIDTH` 68, `AVATAR_SIZE` 32, `ICON_BOX_SIZE` 40.

Radii (`states.rs`): `RADIUS_BOX` 4 (`--r-4`), `RADIUS_BADGE` 5, `RADIUS_SM` 6 (badges), `RADIUS_MD` 8 (buttons, inputs, nav rows), `RADIUS_LG` 14 (cards, tables, dialogs), `RADIUS_PILL` 999.

Shadows (`shadows.rs`): `card` = `--shd`, `menu` = `--shadow-md`, `dialog` = `--shadow-lg`, `drawer` = `--shadow-drawer`, each with the artifact's light/dark alpha.

State values: disabled 0.5, row hover 55 % of `--mut`, row divider 60 % of `--bd`, tint (nav badge, avatar, progress rail) 18 % / 14 % of `--pri`, focused input border 2 px `--pri-ink`.

Breakpoints stay `Narrow` < 800, `Medium` < 1200, `Wide` (`spacing::layout_class`).

## 5. Colours

Colours are `Theme` methods in `frontend/components/colors.rs` (enum `Theme { Light, Dark }`). Dark is the artifact's default; light is its `.light` override. The theme is detected once with `dark-light`, toggled with the sidebar sun/moon button and persisted to `theme_preference.txt`.

| Artifact token | Dark | Light | `Theme` method |
|---|---|---|---|
| `--bg` | `#010101` | `#F9FAFB` | `page_bg` |
| `--fg` | `#E2E6E8` | `#060D11` | `text_primary`, `neutral_font` |
| `--card` | `#141414` | `#FFFFFF` | `surface` |
| `--pop` | `#181818` | `#FFFFFF` | `popover` |
| `--mut` | `#1E1E1E` | `#EFF2F4` | `neutral_bg`, `surface_hover` |
| `--mfg` | `#869197` | `#616B70` | `neutral_front` |
| `--bd` | `#292929` | `#E2E6E8` | `neutral_border` |
| `--trk` | `#EEEEEE` | `#E4E8EA` | `track` |
| `--pri` | `#4E4E52` | `#4E4E52` | `primary` |
| `--pri-ink` | `#B5B5B6` (pri 42 % + white) | `#4E4E52` | `primary_ink`, `neutral_border_hover` (focus) |
| `--prf` | `#FFFFFF` | `#FFFFFF` | `accent_front` |
| `--suc` / `--on-suc` | `#2F9F3D` / `#04140A` | `#007406` / `#FFFFFF` | `positive_bg`, `positive_front` / `positive_on` |
| `--des` / `--on-des` | `#FF3A37` / `#1C0302` | `#E7000B` / `#FFFFFF` | `negative_bg`, `negative_front` / `negative_on` |
| `--war` / `--on-war` | `#ED9A00` / `#1A1100` | same | `warning_bg`, `warning_front` / `warning_on` |
| `--c3` / `--on-info` | `#2389E2` / `#010D1A` | same | `info_bg` / `info_on` |
| `--c1..--c5` | `pri-ink`, `#009294`, `#2389E2`, `#D48E00`, `#A95CBB` | same (c1 = `--pri`) | `series(0..=4)` |
| `--sb` | `#040404` | `#FFFFFF` | `sidebar_bg` |
| `--sba` | `#161616` | `#EFF2F4` | `sidebar_hover`, `sidebar_active` |
| `--sbb` | `#242424` | `#E2E6E8` | `sidebar_divider` |
| `--sbt` / `--sbm` / `--sbi` | `#DBDFE1` / `#7D878C` / `#9AA4A9` | `#1B2327` / `#6A757A` / `#6A757A` | `sidebar_text` / `sidebar_muted` / `sidebar_icon` |
| `--scrim` | black 60 % (drawn at 86 %) | black 40 % (drawn at 68 %) | `scrim` (iced blends in linear light, so the alpha is raised to match the artifact) |

Status pills are solid (`.bd`): fill = status colour, label = its `--on-*`. Soft variants (icon boxes, timeline dots, coloured text) use the status colour at 18 % with the colour itself as ink (`badges::tone_colors`).

Unit tests in `colors.rs` lock every value above and the WCAG ratios (text 7:1, secondary text and `--pri-ink` 4.5:1, labels on fills 4.5:1; sidebar muted on `--sba` is 4.3:1 in the light artifact, so it is tested at 4:1).

## 6. Components

* **Buttons** (`button.rs`): `primary` (`.btn`), `neutral`/`secondary` (`.btn.sec`), `outlined` (`.btn.out`), `plain` (`.btn.gh`/`.sq`), `destructive`/`negative` (`.btn.des`), `positive`, `nav_item` (`.ni`); radius 8, disabled 50 %.
* **Inputs** (`inputs.rs`, `dropdown.rs`, `search.rs`): `--card` fill, 1 px `--bd`, radius 8; focus 2 px `--pri-ink`.
* **Tables** (`data_table.rs`, `table.rs`): 36 px header with a rule, 65 px rows, 60 % dividers, 55 % `--mut` hover, 16 px checkbox, solid status pills, 32 px initials avatars.
* **Cards and pages** (`panels.rs`, `card_blocks.rs`): `card`/`flat_card` (`.card`), `page` (`.ph`), `section_card` (`.ch`/`.cb`), `auth_card` (centred sign-in card); `card_blocks` has the card head, field, check field, card table, KV and item cards shared by Search, General Ledger and Reports.
* **List pages** (`list_page.rs`, `tabs::segmented`): title block, one-row wrapping toolbar (`bar` / `bar_ext`), flat 40 px table card, footer with the Rows selector.
* **Tabs** (`tabs.rs`): underline tabs (`.utabs`) and the segmented control.
* **Drawers, previews and dialogs** (`record_drawer.rs`, `record_preview.rs`, `dialogs.rs`, `confirmation.rs`): see section 7.
* **Top bar** (`topbar.rs`): breadcrumb, global search / command palette (Ctrl+K), bell, avatar menu, scrim and popover helpers.
* **Sidebar** (`sidebar.rs`): 260/68 px rail with a 64 px header, 36 px nav rows, user row and collapse button in the footer.
* **Scrollbars** (`scrollbar::style`): transparent rail, `--mfg` thumb.

## 7. Layout patterns

### 7.1 App shell

```mermaid
flowchart LR
    S[Sidebar<br/>260 px / 68 px collapsed] --- C[Content area]
    C --> H[Page header]
    C --> T[Toolbar / filters]
    C --> B[Body: table or row-snap cards]
    C --> F[Footer: Rows selector / counts]
    C -. drawer .-> P[Record drawer<br/>details / edit]
```

The sidebar (`sidebar.rs`) is a full-height rail: a 64 px brand header (wordmark), collapsible groups (Overview, Sales, Purchases, Money, Contacts & Banking, Inventory, HR & Payroll, Business), user row and collapse button. The top bar (`topbar.rs`) carries the breadcrumb, search, bell and avatar. Six layouts exist (Default, Compact, Mini, Top Nav, Hybrid, Floating); under 1024 px the sidebar becomes a drawer behind the menu button. Routes and groups are `NAV_GROUPS` in `src/main.rs`.

### 7.2 Page header

`page_header.rs` is the title row of non-list pages (title and description on the left, actions on the right); `page_header::detail` carries the **Back** button (`icons::ARROW_LEFT`). List screens use `list_page::title_block` instead.

### 7.3 Toolbar

`list_page::bar` / `bar_ext` is the artifact's one-row toolbar (search box, filters, Columns, Export, primary action). It always wraps and never squeezes into vertical text. `toolbar.rs` (`view`, `card_header`, `filter_bar`) holds the status-chip toolbar still used by a few pages.

### 7.4 Table

`data_table.rs` (flat tables, 40 px rows, sortable headings, `ColumnDef::right()`, `Cell::strong` / `Cell::money`, per-row action buttons, scrolls sideways under 1180 px) on top of `table.rs` (the lower-level grid, also used by card tables).

### 7.5 Card grids

Stores, Item Categories, Bank Accounts and Employees ("Meet the team") show picture/tile cards (`tile_card.rs`, `bank_card.rs`, `employee_card.rs`); `row_snap::RowSnap` scrolls a grid by whole rows so a card is never cut.

### 7.6 Drawer, preview, form

`record_drawer::details` (480 px drawer with tabs) and `record_drawer::form` (Add/Edit) are shared by every master list; `record_preview` is the full-page preview (profile card, balance card, tabs, T-account). Documents have their own form page (`workflows/workflow_view.rs`). A view that needs an overlay exposes `overlay(&State, Theme)` and `src/main.rs` pushes it as a layer.

### 7.7 Detail page with Back

A full-page view (preview, warehouse layout, employee profile) has a Back button; Back returns to the list with its state intact.

### 7.8 Narrow screens

Under 1024 px the sidebar is a drawer and the page gutter is 16 px; stat cards are 2 across under 1180 px and 1 under 540 px; toolbars wrap and flat tables scroll sideways.

## 8. Component catalogue

`frontend/components/` contains: `appearance`, `attendance_grid`, `badges`, `bank_card`, `borders`, `bulk_action_bar`, `button`, `calendar`, `card_blocks`, `checkbox`, `colors`, `confirmation`, `data_table`, `datepicker`, `dialogs`, `dropdown`, `employee_card`, `flow_row`, `font_scale`, `fonts`, `headers`, `icons`, `inputs`, `labels`, `list_page`, `logo`, `notification`, `page_header`, `panels`, `pos_counter`, `record_drawer`, `record_preview`, `row_snap`, `scrollbar`, `search`, `section_heading`, `shadows`, `sidebar`, `spacing`, `states`, `table`, `tabs`, `template_paper`, `tile_card`, `toolbar`, `topbar`, `typography`. Every file is used by a view or another component; unused stubs and old-design helpers were removed in the Part 3 cleanup.

## 9. Accessibility

### 9.1 Contrast (WCAG 2.x, calculated)

Ratios use the WCAG relative-luminance formula for the artifact values in section 5; AA needs 4.5:1 for normal text, 3:1 for large text and UI boundaries.

| Pair | Ratio | Verdict |
|------|------:|---------|
| Dark text on page `#E2E6E8` on `#010101` | **16.62:1** | AAA |
| Dark text on card `#E2E6E8` on `#141414` | **14.67:1** | AAA |
| Dark muted on card `#869197` on `#141414` | **5.71:1** | AA |
| Dark pri-ink on card `#B5B5B6` on `#141414` | **8.99:1** | AAA |
| Dark white on primary `#FFFFFF` on `#4E4E52` | **8.28:1** | AAA |
| Dark on-suc on suc `#04140A` on `#2F9F3D` | **5.54:1** | AA |
| Dark on-des on des `#1C0302` on `#FF3A37` | **5.56:1** | AA |
| Dark on-war on war `#1A1100` on `#ED9A00` | **8.20:1** | AAA |
| Dark suc text on card `#2F9F3D` on `#141414` | **5.39:1** | AA |
| Dark des text on card `#FF3A37` on `#141414` | **5.19:1** | AA |
| Dark border on card `#292929` on `#141414` | **1.27:1** | below 3:1 |
| Light text on page `#060D11` on `#F9FAFB` | **18.72:1** | AAA |
| Light muted on card `#616B70` on `#FFFFFF` | **5.46:1** | AA |
| Light pri-ink on card `#4E4E52` on `#FFFFFF` | **8.28:1** | AAA |
| Light white on primary `#FFFFFF` on `#4E4E52` | **8.28:1** | AAA |
| Light white on suc `#FFFFFF` on `#007406` | **6.00:1** | AA |
| Light white on des `#FFFFFF` on `#E7000B` | **4.77:1** | AA |
| Light on-war on war `#1A1100` on `#ED9A00` | **8.20:1** | AAA |
| Light war text on card `#ED9A00` on `#FFFFFF` | **2.28:1** | below 3:1 |
| Light border on card `#E2E6E8` on `#FFFFFF` | **1.26:1** | below 3:1 |
| Sidebar text on --sb (dark) `#DBDFE1` on `#040404` | **15.28:1** | AAA |
| Sidebar muted on --sba (light) `#6A757A` on `#EFF2F4` | **4.21:1** | large text / UI only |

Notes: hairline borders (`--bd`) are decorative and fall below 3:1 in both themes, as in the artifact; the warning colour as *text* on a white card is low in the light theme (artifact value), use it with its pill fill where possible.

### 9.2 Other accessibility facts

* Text size can be changed by the user (Small … Extra Large); controls grow with it (`spacing::grown`). The window width does not change type.
* Status pills combine a solid colour with the status word (no dot), as in the artifact.
* Disabled controls stay readable (opacity 0.45 light, 0.65 dark).
* There is no screen-reader integration: iced 0.13 does not expose an accessibility tree. This is a platform limitation, not a project decision.
* No high-contrast theme exists.

## 10. Keyboard support

The only application-level shortcuts are in `MemonBooks::subscription` (`src/main.rs`): **Ctrl/Cmd+K** opens the command palette and **Escape** closes the open dialog, drawer, menu or palette. There are no other shortcuts (save, new, navigate list), no documented Tab order, and `on_submit` is set in few places. Treat the rest of keyboard accessibility as **Planned**.

## 11. Known limitations

| Limitation | Detail |
|------------|--------|
| **Geist has no Urdu/Arabic glyphs** | The embedded Geist files cover Latin scripts only. Urdu and Arabic text would render as missing glyphs or a system fallback. `frontend/i18n/{en,ur,ar}.rs` are one-line stubs, so no translated UI exists yet. |
| **No Rupee sign (₹ U+20B9, or Pakistani Rupee ₨ U+20A8) glyph** | Not present in the Latin subset. Currency is shown by code (for example `PKR`, `USD`) or text, never by the symbol. |
| No right-to-left layout | iced 0.13 has no RTL layout support. |


| Live OS theme switching is not supported | Theme is detected at launch only (`dark-light` offers a one-shot `detect()`); use the manual toggle. |

### Intentional differences from the artifact

The app is checked against the artifact screen by screen (method in [debugging.md](debugging.md), per-screen record in [redesign-progress.md](redesign-progress.md)). These differences are deliberate, because the app is a working accounting engine and the artifact is a mock-up:

- **Users & Roles tab is permission-gated.** It is hidden unless the signed-in user has `users.manage`; for anyone else Settings opens on Config Lists. The artifact shows it to everybody.
- **Fixed assets (Business Setup):** once an asset's purchase is posted, its cost and purchase date are locked, because the app posts a journal entry for the purchase and editing it afterwards would leave that entry wrong (the artifact posts nothing). A wrong asset is disposed of (written off, cannot return) and added again.
- **Tax is not split on the Sale Invoice ledger entry.** The posted entry does not post tax to a separate tax account (see CHANGELOG).
- **Trade documents:** Discount is a percentage everywhere; Price Type shows on sales documents only; Rejected is Received less Accepted; links, second addresses and references stay in the engine but are hidden on the form. The document Number is an editable box on drafts (prefilled with the next number, blank refused) and stays unique per company (`UNIQUE(company_id, number)`); the artifact is unique per kind.
- **Money documents (Cash/Bank Receipts and Payments, Journal Vouchers):** the form shows only Receipt Type, account, reference and narration (cheque fields for a cheque Bank Payment), with Narration per line.
- **Dates:** date fields are pickers (`datepicker`) that open inline in the form, not as a native popup; General Ledger and a few filters take text dates (`YYYY-MM-DD`).
- **Logo image** is a PNG/JPEG copied to the uploads directory and **stored by path** (the artifact stores a data URL); exports carry the path.
- **Payroll run status is a tracker.** Draft, Pending Approval, Approved, Posted and Paid record the steps and post no journal; the payroll documents still post as before. The payslip preview is monospace text, not the artifact's earnings/deductions tables, and the payroll table is the document list, not per-employee lines.
- **Vendors:** the old vendor fields (type, website, shipping address, payment method, description, custom fields, attachments) are no longer shown or edited; they stay in the database untouched.
- **Warehouses:** old bins and placements stay in the database but are not shown.
- **Employees:** names in the HR team table do not open the profile; there are no Show status / Pay salaries from fields.
- **Point of Sale:** the artifact has no terminal or account picker, so the first terminal and the Sales/Cash/Tax Payable accounts are used by default, and a gear button opens a Session settings dialog.
- **Audit Log** has no integrity-hash column; Settings has no retention/backup form (Compliance only shows the read-only Data retention table).
- **Top Nav** wordmark is 7 px high on purpose; on a phone the top bar follows the artifact's CSS (bell and avatar run past the edge, as there).
- **Narrow viewports** (tablet, phone) and the Hybrid and Floating layouts follow the artifact's CSS and markup, not a picture, because the render tool cannot shrink the artifact's frame.

## 12. Open questions

1. The artifact's primary colour is a neutral grey (`#4E4E52`); it also lets the user pick another primary (`--pri-default`). Should a primary colour picker be added to Settings?
2. Is a build with Urdu/Arabic coverage (or a second bundled font) planned? Which Rupee representation should be used?
3. Which keyboard shortcuts and tab order are required (Planned)?
