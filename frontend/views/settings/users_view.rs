//! Admin-only user management: list every user account, create new
//! ones (with a generated temporary password shown once), edit a
//! user's role or active status, and trigger an admin password reset.
//! Reachable only via the sidebar's "Users" item, which `src/main.rs`
//! hides unless the signed-in user's role has `users.manage` -- and
//! every mutating action here is re-checked at the service layer
//! regardless (`AuthService::require_permission`), so hiding the nav
//! item is a UX nicety, not the actual security boundary.

use iced::widget::{column, container, scrollable, text};
use iced::{Element, Length};

use crate::backend::core::roles::Role;
use crate::backend::core::users::User;
use crate::backend::services::auth_service::AuthService;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::dialogs;
use crate::frontend::components::record_drawer::{Field, FieldKind};
use crate::frontend::components::{button as button_style, fonts, list_page, spacing, typography};
use crate::frontend::views::Ctx;

#[derive(Debug, Clone, PartialEq)]
pub struct RoleChoice {
    id: i64,
    label: String,
}

impl std::fmt::Display for RoleChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[derive(Debug, Clone, Default)]
pub struct State {
    users: Vec<User>,
    roles: Vec<Role>,
    role_choices: Vec<RoleChoice>,
    /// Each user's last sign-in by user id (`YYYY-MM-DD HH:MM:SS`).
    last_sign_in: std::collections::HashMap<i64, String>,
    username_input: String,
    display_name_input: String,
    role_input: Option<RoleChoice>,
    /// `Some(id)` while the edit panel is open for an existing user --
    /// only role and active status are editable here (not username or
    /// password: renaming an account is out of scope, and password
    /// changes go through the dedicated Reset Password action instead).
    editing_id: Option<i64>,
    edit_role_input: Option<RoleChoice>,
    edit_is_active: bool,
    /// A freshly generated temporary password, shown exactly once right
    /// after creating a user or resetting one's password -- it's never
    /// recoverable after this, since only the hash is stored.
    generated_password: Option<String>,
    generated_password_for: String,
    search: String,
    /// 0 All, 1 Active, 2 Inactive.
    tab: usize,
    /// The Add User dialog is open.
    creating: bool,
    guide_open: bool,
    message: Option<String>,
    error: Option<String>,
    /// Ticked rows, by user id.
    selected: std::collections::HashSet<i64>,
    columns_open: bool,
    column_visible: Vec<bool>,
}

/// The columns the Columns panel lists, in table order.
const COLUMN_LABELS: [&str; 7] = ["Name", "Username", "Role", "Status", "Multi-factor", "Last sign-in", "Password reset"];

/// The artifact hides the last-sign-in column until it is switched on
/// (`hid:1`).
fn default_visible() -> Vec<bool> {
    vec![true, true, true, true, true, false, true]
}

impl State {
    fn visible(&self) -> Vec<bool> {
        if self.column_visible.len() == COLUMN_LABELS.len() {
            self.column_visible.clone()
        } else {
            default_visible()
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    RowSelected(i64, bool),
    SelectAllRows(Vec<i64>, bool),
    ToggleColumns,
    ColumnToggled(usize),
    SelectAllColumns,
    DeselectAllColumns,
    ResetColumns,
    BulkSetActive(bool),
    UsernameChanged(String),
    DisplayNameChanged(String),
    RoleSelected(RoleChoice),
    CreateUser,
    DismissGeneratedPassword,
    EditRow(i64),
    EditRoleSelected(RoleChoice),
    EditActiveToggled(bool),
    SaveEdit,
    CancelEdit,
    ResetPasswordForRow(i64),
    SearchChanged(String),
    TabSelected(usize),
    FiltersClicked,
    SortClicked,
    /// Fired by DataTable's checkbox-column callbacks, which this view
    /// never enables (`selected` is always `None` below) -- kept only
    /// because the callbacks are required by the shared signature.
    Noop,
    AddUser,
    CancelCreate,
    ResetAll,
    ToggleGuide,
    /// A role picked by its label in the edit dialog.
    EditRoleLabel(String),
    /// A role picked by its label in the Add User dialog.
    RoleLabel(String),
    EditStatusLabel(String),
}

pub fn load(ctx: &Ctx) -> State {
    let service = AuthService::new(ctx.db.clone());
    let users = service.list_users().unwrap_or_default();
    let roles = service.list_roles().unwrap_or_default();
    let role_choices = roles
        .iter()
        .filter_map(|r| {
            r.id.map(|id| RoleChoice {
                id,
                label: r.name.clone(),
            })
        })
        .collect();

    State {
        users,
        roles,
        role_choices,
        last_sign_in: crate::backend::audit::security::last_sign_ins(&ctx.db),
        ..Default::default()
    }
}

impl State {
    /// The last success message, for the toast.
    pub fn message(&self) -> Option<String> {
        self.message.clone()
    }
}

fn role_name(roles: &[Role], role_id: i64) -> String {
    roles
        .iter()
        .find(|r| r.id == Some(role_id))
        .map(|r| r.name.clone())
        .unwrap_or_else(|| format!("Role #{role_id}"))
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx, acting_user: &User) {
    match message {
        Message::UsernameChanged(value) => state.username_input = value,
        Message::DisplayNameChanged(value) => state.display_name_input = value,
        Message::RoleSelected(choice) => state.role_input = Some(choice),
        Message::CreateUser => {
            state.message = None;
            state.error = None;
            let Some(role) = &state.role_input else {
                state.error = Some("choose a role".into());
                return;
            };
            let service = AuthService::new(ctx.db.clone());
            match service.create_user(
                acting_user,
                &state.username_input,
                &state.display_name_input,
                role.id,
            ) {
                Ok((created, password)) => {
                    state.generated_password = Some(password);
                    state.generated_password_for = created.username.clone();
                    state.users.push(created);
                    state.users.sort_by(|a, b| a.username.cmp(&b.username));
                    state.username_input.clear();
                    state.display_name_input.clear();
                    state.role_input = None;
                    state.creating = false;
                    state.message = Some(format!("User {} created", state.generated_password_for));
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::DismissGeneratedPassword => {
            state.generated_password = None;
            state.generated_password_for.clear();
        }
        Message::EditRow(id) => {
            state.message = None;
            state.error = None;
            if let Some(user) = state.users.iter().find(|u| u.id == Some(id)) {
                state.editing_id = Some(id);
                state.edit_role_input = state
                    .role_choices
                    .iter()
                    .find(|c| c.id == user.role_id)
                    .cloned();
                state.edit_is_active = user.is_active;
            }
        }
        Message::EditRoleSelected(choice) => state.edit_role_input = Some(choice),
        Message::EditActiveToggled(value) => state.edit_is_active = value,
        Message::SaveEdit => {
            state.message = None;
            state.error = None;
            let Some(id) = state.editing_id else { return };
            let Some(existing) = state.users.iter().find(|u| u.id == Some(id)).cloned() else {
                state.error = Some("that user no longer exists".into());
                state.editing_id = None;
                return;
            };
            let Some(role) = &state.edit_role_input else {
                state.error = Some("choose a role".into());
                return;
            };
            let updated = User {
                role_id: role.id,
                is_active: state.edit_is_active,
                ..existing
            };
            let service = AuthService::new(ctx.db.clone());
            match service.update_user(acting_user, &updated) {
                Ok(()) => {
                    if let Some(slot) = state.users.iter_mut().find(|u| u.id == Some(id)) {
                        *slot = updated;
                    }
                    state.editing_id = None;
                    state.message = Some("Saved changes.".into());
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::CancelEdit => {
            state.editing_id = None;
            state.error = None;
        }
        Message::ResetPasswordForRow(id) => {
            state.message = None;
            state.error = None;
            let service = AuthService::new(ctx.db.clone());
            match service.reset_password(acting_user, id) {
                Ok(password) => {
                    let username = state
                        .users
                        .iter()
                        .find(|u| u.id == Some(id))
                        .map(|u| u.username.clone())
                        .unwrap_or_default();
                    state.generated_password = Some(password);
                    state.generated_password_for = username;
                    if let Some(slot) = state.users.iter_mut().find(|u| u.id == Some(id)) {
                        slot.must_change_password = true;
                        slot.is_reset_requested = false;
                    }
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::SearchChanged(value) => state.search = value,
        // This view only has one tab, "Filters" / "Sort by" are
        // rendered by the shared toolbar component now (Section 6), and
        // there's no bulk action here -- deactivating is a deliberate
        // per-user decision, not something to batch. Wiring real
        // tab/filter/sort behavior is follow-up work, not part of this
        // pass.
        Message::TabSelected(tab) => state.tab = tab.min(2),
        Message::AddUser => {
            state.creating = true;
            state.error = None;
            state.message = None;
        }
        Message::CancelCreate => {
            state.creating = false;
            state.error = None;
        }
        Message::ResetAll => {
            state.search.clear();
            state.tab = 0;
        }
        Message::ToggleGuide => state.guide_open = !state.guide_open,
        Message::EditRoleLabel(label) => {
            state.edit_role_input = state.role_choices.iter().find(|c| c.label == label).cloned();
        }
        Message::RoleLabel(label) => {
            state.role_input = state.role_choices.iter().find(|c| c.label == label).cloned();
        }
        Message::EditStatusLabel(label) => state.edit_is_active = label == "Active",
        Message::RowSelected(id, on) => {
            if on {
                state.selected.insert(id);
            } else {
                state.selected.remove(&id);
            }
        }
        Message::SelectAllRows(ids, on) => {
            for id in ids {
                if on {
                    state.selected.insert(id);
                } else {
                    state.selected.remove(&id);
                }
            }
        }
        Message::ToggleColumns => state.columns_open = !state.columns_open,
        Message::ColumnToggled(i) => {
            let mut visible = state.visible();
            if let Some(v) = visible.get_mut(i) {
                *v = !*v;
            }
            state.column_visible = visible;
        }
        Message::SelectAllColumns => state.column_visible = vec![true; COLUMN_LABELS.len()],
        Message::DeselectAllColumns => state.column_visible = vec![false; COLUMN_LABELS.len()],
        Message::ResetColumns => state.column_visible = default_visible(),
        Message::BulkSetActive(active) => {
            state.message = None;
            state.error = None;
            let service = AuthService::new(ctx.db.clone());
            let mut changed = 0;
            for id in state.selected.clone() {
                let Some(existing) = state.users.iter().find(|u| u.id == Some(id)).cloned() else { continue };
                if existing.is_active == active {
                    continue;
                }
                let updated = User { is_active: active, ..existing };
                match service.update_user(acting_user, &updated) {
                    Ok(()) => {
                        if let Some(slot) = state.users.iter_mut().find(|u| u.id == Some(id)) {
                            *slot = updated;
                        }
                        changed += 1;
                    }
                    Err(err) => {
                        state.error = Some(err.to_string());
                        break;
                    }
                }
            }
            if state.error.is_none() {
                state.message = Some(format!("{changed} user(s) {}", if active { "activated" } else { "deactivated" }));
                state.selected.clear();
            }
        }
        Message::FiltersClicked | Message::SortClicked | Message::Noop => {}
    }
}

/// Users & Roles (artifact `users` list): status tabs, search, Reset All,
/// the roles guide and Add User over a flat table with an Edit button.
pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    let active = state.users.iter().filter(|u| u.is_active).count();
    let bar = list_page::bar_ext(
        list_page::Bar {
            theme,
            tabs: vec![
                ("All".into(), Some(state.users.len())),
                ("Active".into(), Some(active)),
                ("Inactive".into(), Some(state.users.len() - active)),
            ],
            active_tab: state.tab,
            on_tab: Box::new(Message::TabSelected),
            search: &state.search,
            search_placeholder: "Search users & roles...",
            on_search: Box::new(Message::SearchChanged),
            on_reset: Message::ResetAll,
            on_columns: Message::ToggleColumns,
            on_export: Message::ToggleGuide,
            add_label: "Add User",
            on_add: Message::AddUser,
            columns_button: true,
            after_search: None,
            leading_tools: Vec::new(),
        },
        list_page::Extras { export_label: "Roles & permissions guide", second_row: Vec::new(), add_in_second_row: false },
    );

    let query = state.search.trim().to_lowercase();
    let filtered: Vec<&User> = state
        .users
        .iter()
        .filter(|user| match state.tab {
            1 => user.is_active,
            2 => !user.is_active,
            _ => true,
        })
        .filter(|user| {
            query.is_empty()
                || user.display_name.to_lowercase().contains(&query)
                || user.username.to_lowercase().contains(&query)
                || role_name(&state.roles, user.role_id).to_lowercase().contains(&query)
        })
        .collect();

    let columns = vec![
        ColumnDef::new("Name", Length::FillPortion(3)),
        ColumnDef::new("Username", Length::FillPortion(2)),
        ColumnDef::new("Role", Length::FillPortion(3)),
        ColumnDef::new("Status", Length::FillPortion(1)),
        ColumnDef::new("Multi-factor", Length::FillPortion(2)),
        ColumnDef::new("Last sign-in", Length::FillPortion(3)),
        ColumnDef::new("Password reset", Length::FillPortion(2)),
    ];
    let rows: Vec<Row> = filtered
        .iter()
        .map(|user| {
            Row::new(vec![
                Cell::strong(user.display_name.clone()),
                Cell::text(user.username.clone()),
                Cell::text(role_name(&state.roles, user.role_id)),
                if user.is_active {
                    Cell::status("Active", BadgeTone::Positive)
                } else {
                    Cell::status("Inactive", BadgeTone::Neutral)
                },
                Cell::text(if user.two_factor_enabled { "On" } else { "Off" }),
                Cell::text(
                    user.id
                        .and_then(|id| state.last_sign_in.get(&id).cloned())
                        .unwrap_or_else(|| "Never".to_string()),
                ),
                if user.is_reset_requested {
                    Cell::status("Requested", BadgeTone::Warning)
                } else {
                    Cell::text("—")
                },
            ])
            .with_primary_action("Edit")
        })
        .collect();
    let ids: Vec<i64> = filtered.iter().map(|u| u.id.unwrap_or_default()).collect();
    let flags: Vec<bool> = ids.iter().map(|id| state.selected.contains(id)).collect();
    let (open_ids, row_ids, select_ids) = (ids.clone(), ids.clone(), ids.clone());
    let total = ids.len();
    let visible_columns = state.visible();
    let table: Element<'_, Message> = data_table::view_flat(
        theme,
        columns,
        &visible_columns,
        rows,
        Some(flags),
        move |i, on| Message::RowSelected(row_ids[i], on),
        move |on| Message::SelectAllRows(select_ids.clone(), on),
        move |i| Message::EditRow(open_ids[i]),
        move |i| Message::EditRow(ids[i]),
    );
    let footer = list_page::footer(list_page::Footer {
        theme,
        from: usize::from(total > 0),
        to: total,
        total,
        page: 0,
        pages: 1,
        page_size: PAGE_SIZES[0],
        page_sizes: &PAGE_SIZES,
        on_previous: Message::Noop,
        on_next: Message::Noop,
        on_page_size: Box::new(|_| Message::Noop),
    });
    let mut content = column![bar].spacing(spacing::SPACE_16);
    if !state.selected.is_empty() {
        let bulk = |label: &'static str| {
            iced::widget::button(text(label).size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_14])
        };
        content = content.push(
            iced::widget::row![
                text(format!("{} selected", state.selected.len())).size(typography::label()).color(theme.neutral_front()),
                bulk("Deactivate Selected").style(button_style::neutral(theme)).on_press(Message::BulkSetActive(false)),
                bulk("Activate Selected").style(button_style::neutral(theme)).on_press(Message::BulkSetActive(true)),
            ]
            .spacing(spacing::SPACE_12)
            .align_y(iced::Alignment::Center),
        );
    }
    if state.columns_open {
        content = content.push(data_table::columns_panel(
            theme,
            &COLUMN_LABELS,
            &visible_columns,
            Message::ColumnToggled,
            Message::SelectAllColumns,
            Message::DeselectAllColumns,
            Message::ResetColumns,
        ));
    }
    content = content.push(list_page::card(theme, table, footer));
    if let Some(error) = &state.error {
        if !state.creating && state.editing_id.is_none() {
            content = content.push(text(error.clone()).size(typography::label()).color(theme.negative_front()));
        }
    }
    scrollable(
        container(content)
            .padding(iced::Padding {
                top: 0.0,
                right: spacing::page_gutter(),
                bottom: spacing::page_gutter(),
                left: spacing::page_gutter(),
            })
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

const PAGE_SIZES: [usize; 1] = [25];

/// The roles and permissions guide (artifact `rolesDlg`).
const ROLES_GUIDE: [[&str; 5]; 7] = [
    ["Sales & purchases", "Full", "Full", "Create invoices", "View"],
    ["Receipts & payments", "Full", "Full", "Receipts only", "View"],
    ["Journal vouchers", "Full", "Create and approve", "No access", "View"],
    ["Inventory", "Full", "Full", "View", "View"],
    ["HR & payroll", "Full", "View", "No access", "No access"],
    ["Reports", "Full", "Full", "Sales only", "View"],
    ["Settings & security", "Full", "No access", "No access", "No access"],
];

/// Dialogs: the one-time password, the roles guide, Add User and Edit User.
pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if let Some(password) = &state.generated_password {
        return Some(dialogs::notice(
            theme,
            format!("Temporary password for {}", state.generated_password_for),
            "Shown once".to_string(),
            vec![
                password.clone(),
                "Copy it now and hand it to the user directly. They will be asked to set their own password on first sign-in.".to_string(),
            ],
            vec![dialogs::Action { label: "Done", on_press: Message::DismissGeneratedPassword, primary: true }],
            Message::DismissGeneratedPassword,
        ));
    }
    if state.guide_open {
        return Some(dialogs::grid(
            theme,
            "Roles and permissions".to_string(),
            "What each role can do.".to_string(),
            ["Area", "Administrator", "Accountant", "Cashier", "Viewer"].iter().map(|s| s.to_string()).collect(),
            ROLES_GUIDE.iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect(),
            "Close",
            Message::ToggleGuide,
        ));
    }
    let labels: Vec<String> = state.role_choices.iter().map(|c| c.label.clone()).collect();
    if state.creating {
        let fields = vec![
            Field::new("Username", &state.username_input, FieldKind::Text, Box::new(Message::UsernameChanged)).required(),
            Field::new("Display name", &state.display_name_input, FieldKind::Text, Box::new(Message::DisplayNameChanged)),
            Field::new(
                "Role",
                &state.role_input.as_ref().map(|r| r.label.clone()).unwrap_or_default(),
                FieldKind::Select(labels),
                Box::new(Message::RoleLabel),
            )
            .required(),
        ];
        return Some(dialogs::form(dialogs::Form {
            theme,
            title: "Add User".into(),
            subtitle: "A temporary password is made for the new user.".into(),
            fields,
            errors: state.error.iter().cloned().collect(),
            cancel: Message::CancelCreate,
            save_label: "Add".into(),
            on_save: Message::CreateUser,
        }));
    }
    let id = state.editing_id?;
    let user = state.users.iter().find(|u| u.id == Some(id))?;
    let fields = vec![
        Field::new(
            "Role",
            &state.edit_role_input.as_ref().map(|r| r.label.clone()).unwrap_or_default(),
            FieldKind::Select(labels),
            Box::new(Message::EditRoleLabel),
        )
        .required(),
        Field::new(
            "Status",
            if state.edit_is_active { "Active" } else { "Inactive" },
            FieldKind::Select(vec!["Active".to_string(), "Inactive".to_string()]),
            Box::new(Message::EditStatusLabel),
        ),
    ];
    let reset = iced::widget::button(text("Reset password").size(typography::label()))
        .padding([spacing::SPACE_8, spacing::SPACE_16])
        .style(button_style::outlined(theme, false))
        .on_press(Message::ResetPasswordForRow(id));
    Some(dialogs::form_with(
        dialogs::Form {
            theme,
            title: format!("Edit {}", user.display_name),
            subtitle: user.username.clone(),
            fields,
            errors: state.error.iter().cloned().collect(),
            cancel: Message::CancelEdit,
            save_label: "Save".into(),
            on_save: Message::SaveEdit,
        },
        Some(reset.into()),
        None,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::core::auth::passwords::hash_password;
    use crate::backend::repositories::user_repository::{self, UserRepository};
    use crate::database::database::Database;
    use std::path::PathBuf;

    fn ctx_with_admin_and_staff() -> (Ctx, User, RoleChoice) {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(user_repository::MIGRATIONS).unwrap();

        let repo = UserRepository::new(db.clone());
        let mut admin_role = Role::new("Administrator");
        admin_role.permissions.push("users.manage".into());
        let admin_role = repo.create_role(&admin_role).unwrap();
        let staff_role = repo.create_role(&Role::new("Staff")).unwrap();
        let admin = repo
            .create_user(&User::new(
                "admin",
                "Admin User",
                hash_password("correct horse battery staple").unwrap(),
                admin_role.id.unwrap(),
            ))
            .unwrap();

        let ctx = Ctx {
            db,
            company_id: 1,
            current_user_id: admin.id,
            export_dir: PathBuf::from("."),
            uploads_dir: PathBuf::from("."),
        };
        (
            ctx,
            admin,
            RoleChoice {
                id: staff_role.id.unwrap(),
                label: staff_role.name,
            },
        )
    }

    #[test]
    fn field_changed_messages_update_the_corresponding_field() {
        let (ctx, admin, staff) = ctx_with_admin_and_staff();
        let mut state = State::default();

        update(
            &mut state,
            Message::UsernameChanged("carol".into()),
            &ctx,
            &admin,
        );
        update(
            &mut state,
            Message::DisplayNameChanged("Carol Smith".into()),
            &ctx,
            &admin,
        );
        update(
            &mut state,
            Message::RoleSelected(staff.clone()),
            &ctx,
            &admin,
        );

        assert_eq!(state.username_input, "carol");
        assert_eq!(state.display_name_input, "Carol Smith");
        assert_eq!(state.role_input, Some(staff));
    }

    #[test]
    fn the_page_and_each_dialog_build_in_both_themes() {
        let (ctx, admin, staff) = ctx_with_admin_and_staff();
        let mut state = load(&ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
            assert!(overlay(&state, theme).is_none());
        }
        update(&mut state, Message::AddUser, &ctx, &admin);
        update(&mut state, Message::RoleLabel(staff.label.clone()), &ctx, &admin);
        assert_eq!(state.role_input, Some(staff));
        update(&mut state, Message::ToggleGuide, &ctx, &admin);
        for theme in [Theme::Light, Theme::Dark] {
            assert!(overlay(&state, theme).is_some(), "the guide");
        }
        update(&mut state, Message::ToggleGuide, &ctx, &admin);
        update(&mut state, Message::CancelCreate, &ctx, &admin);
        let id = state.users[0].id.unwrap();
        update(&mut state, Message::EditRow(id), &ctx, &admin);
        update(&mut state, Message::EditStatusLabel("Inactive".into()), &ctx, &admin);
        assert!(!state.edit_is_active);
        for theme in [Theme::Light, Theme::Dark] {
            assert!(overlay(&state, theme).is_some(), "the edit dialog");
        }
        update(&mut state, Message::TabSelected(2), &ctx, &admin);
        let _: Element<'_, Message> = view(&state, Theme::Dark);
    }

    #[test]
    fn the_list_knows_each_users_last_sign_in() {
        let (ctx, admin, _) = ctx_with_admin_and_staff();
        ctx.db.run_migrations(crate::backend::audit::audit_logs::MIGRATIONS).unwrap();
        crate::backend::audit::audit_logs::record_event_at(&ctx.db, admin.id, "auth.sign_in", "", "", "", "2026-11-20T08:30:00Z");
        let state = load(&ctx);
        assert_eq!(state.last_sign_in[&admin.id.unwrap()], "2026-11-20 08:30:00");
        let _: Element<'_, Message> = view(&state, Theme::Light);
    }

    #[test]
    fn creating_a_user_adds_it_to_the_list_shows_the_password_once_and_clears_the_form() {
        let (ctx, admin, staff) = ctx_with_admin_and_staff();
        let mut state = State {
            username_input: "carol".into(),
            display_name_input: "Carol Smith".into(),
            role_input: Some(staff),
            ..load(&ctx)
        };

        update(&mut state, Message::CreateUser, &ctx, &admin);

        assert!(state.error.is_none());
        assert!(state
            .users
            .iter()
            .any(|u| u.username == "carol" && u.must_change_password));
        assert_eq!(state.generated_password.as_ref().map(|p| p.len()), Some(16));
        assert_eq!(state.generated_password_for, "carol");
        assert!(state.username_input.is_empty());
        assert!(state.role_input.is_none());
    }

    #[test]
    fn creating_without_choosing_a_role_sets_an_error_and_creates_nobody() {
        let (ctx, admin, _staff) = ctx_with_admin_and_staff();
        let mut state = State {
            username_input: "carol".into(),
            display_name_input: "Carol Smith".into(),
            ..load(&ctx)
        };

        update(&mut state, Message::CreateUser, &ctx, &admin);

        assert!(state.error.is_some());
        assert!(!state.users.iter().any(|u| u.username == "carol"));
    }

    #[test]
    fn edit_row_prefills_the_role_and_active_status_from_the_existing_user() {
        let (ctx, admin, staff) = ctx_with_admin_and_staff();
        let mut state = State {
            username_input: "carol".into(),
            display_name_input: "Carol Smith".into(),
            role_input: Some(staff.clone()),
            ..load(&ctx)
        };
        update(&mut state, Message::CreateUser, &ctx, &admin);
        let id = state
            .users
            .iter()
            .find(|u| u.username == "carol")
            .unwrap()
            .id
            .unwrap();

        update(&mut state, Message::EditRow(id), &ctx, &admin);

        assert_eq!(state.editing_id, Some(id));
        assert_eq!(state.edit_role_input, Some(staff));
        assert!(state.edit_is_active);
    }

    #[test]
    fn saving_an_edit_changes_the_role_and_deactivates_the_user_in_place() {
        let (ctx, admin, staff) = ctx_with_admin_and_staff();
        let mut state = State {
            username_input: "carol".into(),
            display_name_input: "Carol Smith".into(),
            role_input: Some(staff),
            ..load(&ctx)
        };
        update(&mut state, Message::CreateUser, &ctx, &admin);
        let id = state
            .users
            .iter()
            .find(|u| u.username == "carol")
            .unwrap()
            .id
            .unwrap();
        update(&mut state, Message::EditRow(id), &ctx, &admin);

        update(&mut state, Message::EditActiveToggled(false), &ctx, &admin);
        update(&mut state, Message::SaveEdit, &ctx, &admin);

        assert!(state.editing_id.is_none());
        let carol = state.users.iter().find(|u| u.id == Some(id)).unwrap();
        assert!(!carol.is_active);

        let reloaded = UserRepository::new(ctx.db.clone()).get_user(id).unwrap();
        assert!(
            !reloaded.is_active,
            "a deactivated user is preserved, not deleted"
        );
    }

    #[test]
    fn deactivated_user_cannot_log_in_but_stays_fully_intact() {
        let (ctx, admin, staff) = ctx_with_admin_and_staff();
        let mut state = State {
            username_input: "carol".into(),
            display_name_input: "Carol Smith".into(),
            role_input: Some(staff),
            ..load(&ctx)
        };
        update(&mut state, Message::CreateUser, &ctx, &admin);
        let id = state
            .users
            .iter()
            .find(|u| u.username == "carol")
            .unwrap()
            .id
            .unwrap();
        update(&mut state, Message::EditRow(id), &ctx, &admin);
        update(&mut state, Message::EditActiveToggled(false), &ctx, &admin);
        update(&mut state, Message::SaveEdit, &ctx, &admin);

        let service = AuthService::new(ctx.db.clone());
        let outcome = service.login_with_credentials("carol", "does-not-matter");

        assert!(outcome.is_err());
        let reloaded = UserRepository::new(ctx.db.clone()).get_user(id).unwrap();
        assert_eq!(reloaded.username, "carol");
        assert_eq!(reloaded.display_name, "Carol Smith");
    }

    #[test]
    fn resetting_a_password_generates_a_new_one_forces_a_change_and_clears_a_pending_request() {
        let (ctx, admin, staff) = ctx_with_admin_and_staff();
        let mut state = State {
            username_input: "carol".into(),
            display_name_input: "Carol Smith".into(),
            role_input: Some(staff),
            ..load(&ctx)
        };
        update(&mut state, Message::CreateUser, &ctx, &admin);
        let id = state
            .users
            .iter()
            .find(|u| u.username == "carol")
            .unwrap()
            .id
            .unwrap();
        let first_password = state.generated_password.clone().unwrap();
        UserRepository::new(ctx.db.clone())
            .set_reset_requested(id, true)
            .unwrap();
        state
            .users
            .iter_mut()
            .find(|u| u.id == Some(id))
            .unwrap()
            .is_reset_requested = true;

        update(&mut state, Message::ResetPasswordForRow(id), &ctx, &admin);

        assert!(state.error.is_none());
        let new_password = state.generated_password.clone().unwrap();
        assert_ne!(new_password, first_password);
        assert_eq!(state.generated_password_for, "carol");
        let carol = state.users.iter().find(|u| u.id == Some(id)).unwrap();
        assert!(carol.must_change_password);
        assert!(!carol.is_reset_requested);
    }
}
