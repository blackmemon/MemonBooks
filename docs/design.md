# MemonBooks – UI Design Standard

This document is the documented UI standard for MemonBooks. It describes what the code in `frontend/components/` actually contains, plus the colour palette supplied by the product owner and where the code still differs from it.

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
| 7 | **Shared page card.** Vendors, Bank Accounts and Warehouses build their page with `panels::page_card` (one outer rounded card: header, body, optional footer). | `vendors_bank_accounts_and_warehouses_build_their_page_with_the_shared_page_card` |
| 8 | **Responsive breakpoints come from `spacing.rs`** (`BREAKPOINT_NARROW`, `BREAKPOINT_WIDE`, `BREAKPOINT_XWIDE`); pages never hard-code widths. | `spacing::layout_class` |
| 9 | **Type scale comes from `typography.rs`**; sizes are never typed inline. | `tests/style_consistency` |
| 10 | **No popups.** Create, edit and detail flows use a side panel or a full detail page with a **Back** button. (Native OS file dialogs for import/attach are the only external windows.) | Convention. `modal.rs`, `dialogs.rs` and `confirmation.rs` are unused stubs (`// TODO`) |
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

Fixed sizes from the artifact: `TOP_BAR_HEIGHT` 64 (`.hd`, `.sbh`), `CONTROL_HEIGHT` 36 (`.btn`, `.inp`), `CONTROL_HEIGHT_SM` 32, `TABLE_ROW_HEIGHT` 65 (`--rowh`), `TABLE_HEADER_HEIGHT` 36, `CARD_PAD` 20 (`--pad`), `SEARCH_WIDTH` 288, side drawer `side_panel::WIDTH` 360, sidebar `SIDEBAR_WIDTH` 260 / `SIDEBAR_COLLAPSED_WIDTH` 68, `AVATAR_SIZE` 32, `ICON_BOX_SIZE` 40.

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
| `--scrim` | black 60 % | black 40 % | `scrim` |

Status pills are solid (`.bd`): fill = status colour, label = its `--on-*`. Soft variants (icon boxes, timeline dots, coloured text) use the status colour at 18 % with the colour itself as ink (`badges::tone_colors`).

Unit tests in `colors.rs` lock every value above and the WCAG ratios (text 7:1, secondary text and `--pri-ink` 4.5:1, labels on fills 4.5:1; sidebar muted on `--sba` is 4.3:1 in the light artifact, so it is tested at 4:1).

## 6. Components

* **Buttons** (`button.rs`): `primary` (`.btn`), `neutral`/`secondary` (`.btn.sec`), `outlined` (`.btn.out`), `plain` (`.btn.gh`/`.sq`), `destructive`/`negative` (`.btn.des`), `positive`, `nav_item` (`.ni`); radius 8, disabled 50 %.
* **Inputs** (`inputs.rs`, `dropdown.rs`, `search.rs`): `--card` fill, 1 px `--bd`, radius 8; focus 2 px `--pri-ink`.
* **Tables** (`data_table.rs`, `table.rs`): 36 px header with a rule, 65 px rows, 60 % dividers, 55 % `--mut` hover, 16 px checkbox, solid status pills, 32 px initials avatars.
* **Cards and pages** (`panels.rs`): `card`/`flat_card` (`.card`), `page` (`.ph`), `section_card` (`.ch`/`.cb`), `auth_card` (centred sign-in card).
* **Tabs** (`tabs.rs`): underline tabs (`.utabs`).
* **Side drawer** (`side_panel.rs`): 360 px, `--pop` fill.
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
    C --> F[Footer: pagination / counts]
    C -. side panel .-> P[Side panel<br/>add / edit]
```

The sidebar (`sidebar.rs`) is a full-height rail (see section 6): a 64 px brand header, a scrolling navigation list (primary routes, divider, secondary routes), then the user row, theme toggle and collapse button. The artifact's top bar (global search, notifications) is not built: the app has neither feature. Routes are listed in `src/main.rs` (`NAV_ITEMS`).

### 7.2 Page header

`page_header.rs`: title and description on the left, search box and the primary action button ("+ Add …") on the right. The search box shrinks to `SEARCH_MIN_WIDTH` (140) and buttons never narrower than `BUTTON_MIN_WIDTH` (72), so labels never wrap. Variants exist with a view switcher and with a custom action style. `page_header::detail` is the header of a detail page and carries the **Back** button (`icons::ARROW_LEFT`).

### 7.3 Toolbar

`toolbar.rs` (`view`, `list_toolbar`, `card_header`, `filter_bar`): status filter chips with counts (`filter_count` size), column chooser, reset and export buttons, sized to `toolbar::control_height()`.

### 7.4 Table

`table.rs` / `data_table.rs`: bordered rounded card (`RADIUS_LG`), header row with sortable headings (`sort_header`), 65 px rows rendered as buttons for hover feedback, 1 px dividers, optional select-box column (44 px) and action column (48 px) with a kebab menu. A header aligned above a scrolled body reserves `SCROLLBAR_WIDTH` on its right.

### 7.5 Card list (row-snap)

Vendors, Bank Accounts and Warehouses show cards in a grid (3/2/1 columns). `row_snap::RowSnap` keeps `first_row` in page state; mouse wheel, trackpad and the scrollbar all move whole rows (`Scroll::Lines`, `Scroll::Pixels`, `Scroll::ToRow`, 40 px of trackpad = one notch). The grid is drawn in a bounded-height `responsive` region between toolbar and footer, inside `panels::page_card(theme, header, body, footer)`.

### 7.6 Side panel

`side_panel.rs` (`card`, `split`) places the add/edit form next to the list on Medium and Wide pages (see [section 4](#4-spacing-radii-and-responsive-breakpoints)); on Narrow pages the panel replaces the list. Forms use `forms.rs`, `input_field.rs`, `dropdown.rs`, `datepicker.rs`.

### 7.7 Detail page with Back

A full-page view (for example a warehouse layout) uses `page_header::detail` with a Back button; Back returns to the list with its state (filters, `RowSnap` position) intact.

### 7.8 No popups

Results and errors are shown inline in the page or panel (`state.message` / `state.error` in the views), not in a modal. No view uses `modal`, `dialogs` or `confirmation`. Native OS file pickers (`rfd`) are used for import and attachments.

## 8. Component catalogue

`frontend/components/` contains: `badges`, `borders`, `bulk_action_bar`, `button`, `calendar`, `checkbox`, `colors`, `combobox`, `confirmation`, `data_table`, `datepicker`, `dialogs`, `dropdown`, `font_scale`, `fonts`, `forms`, `frames`, `headers`, `icons`, `input_field`, `inputs`, `labels`, `list`, `loading`, `menu`, `modal`, `notification`, `page_header`, `pagination`, `panels`, `radiobutton`, `row_snap`, `scrollbar`, `search`, `section_heading`, `separators`, `shadows`, `sidebar`, `side_panel`, `spacing`, `states`, `statusbar`, `table`, `tabs`, `textbox`, `theme`, `toolbar`, `tooltip`, `tree`, `typography`.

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

* Text size can be changed by the user (Small … Extra Large) and grows with the window width; controls grow with it (`spacing::grown`).
* Status pills combine a solid colour with the status word (no dot), as in the artifact.
* Disabled controls stay readable (opacity 0.45 light, 0.65 dark).
* There is no screen-reader integration: iced 0.13 does not expose an accessibility tree. This is a platform limitation, not a project decision.
* No high-contrast theme exists.

## 10. Keyboard support

**There is no application-level key handler.** The code contains no `keyboard::on_key_press`, no `Key::` matching and no keyboard subscription in `src/main.rs` or `frontend/` (the only `subscription` is in the test-only binary `native_ui_check`). Consequences:

* No shortcuts (save, new, search, close panel, navigate list).
* No documented or tested Tab order. Whatever iced 0.13 provides by default for focused `text_input` widgets (typing, caret, selection, clipboard) works; focus traversal of other widgets was not verified.
* Enter-to-submit: `on_submit` is set in only one place in `frontend/`.

Treat keyboard accessibility as **Planned**.

## 11. Known limitations

| Limitation | Detail |
|------------|--------|
| **Geist has no Urdu/Arabic glyphs** | The embedded Geist files cover Latin scripts only. Urdu and Arabic text would render as missing glyphs or a system fallback. `frontend/i18n/{en,ur,ar}.rs` are one-line stubs, so no translated UI exists yet. |
| **No Rupee sign (₹ U+20B9, or Pakistani Rupee ₨ U+20A8) glyph** | Not present in the Latin subset. Currency is shown by code (for example `PKR`, `USD`) or text, never by the symbol. |
| No right-to-left layout | iced 0.13 has no RTL layout support. |
| Light-theme `primary` (`#51A2FF`) has 2.64:1 contrast against white | See [section 9](#9-accessibility). |
| Dark theme still contains `PLACEHOLDER` tokens | See [section 6](#6-palette-vs-code). |
| Live OS theme switching is not supported | Theme is detected at launch only (`dark-light` offers a one-shot `detect()`); use the manual toggle. |

### Intentional differences from the artifact

- **Fixed assets (Business Setup):** once a fixed asset's purchase is posted, its cost and purchase date are locked. The artifact lets them be edited at any time because it posts nothing; the app posts a journal entry for the purchase, and editing the cost or date afterwards would leave that entry wrong. A wrong asset is corrected by disposing of it and adding it again.

## 12. Open questions

1. The artifact's top bar (global search, notifications bell, user menu) has no matching feature in the app; build it or leave the page headers as the only top row?
2. The artifact's primary colour is a neutral grey (`#4E4E52`); it also lets the user pick another primary (`--pri-default`). Should a primary colour picker be added to Settings?
3. `modal.rs`, `dialogs.rs` and `confirmation.rs` are `// TODO` stubs that no view uses (the artifact has a dialog, `.dlg`); build them if a confirmation flow is wanted.
4. Is a build with Urdu/Arabic coverage (or a second bundled font) planned? Which Rupee representation should be used?
5. Which keyboard shortcuts and tab order are required (Planned)?
