//! Settings, Templates: the print designer. Library of templates by document
//! type, Builder, Print & PDF page setup, Preview, Numbering, Automatic
//! selection, Version history and Import / Export (artifact `tplBlocks`).

use std::collections::{HashMap, HashSet};

use iced::widget::{button, column, container, row, scrollable, svg, text, text_editor, text_input};
use iced::{Element, Length};

use crate::backend::reports::document_print;
use crate::backend::reports::logo;
use crate::backend::reports::template_design::{self as design, Template, TemplateStore, Version};
use crate::backend::services::organization_service::OrganizationService;
use crate::backend::services::party_service::PartyService;
use crate::backend::settings::numbering::{self, Numbering};
use crate::backend::transactions::documents::Document;
use crate::database::exports::csv;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::record_drawer::{Editor, Field, FieldKind};
use crate::frontend::components::template_paper::{self, Paper};
use crate::frontend::components::{
    button as button_style, card_blocks, dialogs, dropdown, fonts, icons, inputs, labels, list_page, panels, spacing, states, tabs, typography,
};
use crate::frontend::views::Ctx;

pub const SUBS: [&str; 8] = ["Library", "Builder", "Print & PDF", "Preview", "Numbering", "Auto selection", "Version history", "Import / Export"];
const LIBRARY: usize = 0;
const BUILDER: usize = 1;
const PRINT: usize = 2;
const PREVIEW: usize = 3;
const NUMBERING: usize = 4;
const AUTO: usize = 5;
const HISTORY: usize = 6;
const IMPEX: usize = 7;

const COLUMN_LABELS: [&str; 10] = ["ID", "Template", "Document", "Used for", "Page", "Language", "Version", "Default", "Status", "Updated"];
const PAGE_SIZES: [usize; 1] = [25];
/// The text areas of the Builder, by template key.
const AREAS: [&str; 5] = ["hdr.lines", "tax.note", "terms", "cf", "import"];

/// The New template dialog.
#[derive(Debug, Clone, Default)]
pub struct NewDialog {
    pub name: String,
    pub doc: String,
    /// "" is a blank template.
    pub from: String,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub sub: usize,
    pub templates: Vec<Template>,
    /// The template the designer tabs work on.
    pub tid: Option<i64>,
    pub draft: Option<Template>,
    pub note: String,
    pub errors: Vec<String>,
    pub message: Option<String>,
    pub error: Option<String>,
    // Library
    pub tab: usize,
    pub search: String,
    pub language: String,
    pub selected: HashSet<i64>,
    pub columns_open: bool,
    pub column_visible: Vec<bool>,
    pub new_dialog: Option<NewDialog>,
    pub confirm_delete: Option<Vec<i64>>,
    // Preview
    pub samples: Vec<Document>,
    pub sample: usize,
    /// The paper's content for the current template and sample.
    pub preview: Option<design::Preview>,
    /// The logo image of the paper: path it was read from, picture, width over height.
    pub logo_view: Option<(String, svg::Handle, f32)>,
    /// The saved versions of the current template.
    pub history: HashMap<i64, Vec<Version>>,
    // Numbering
    pub numbering: Numbering,
    pub num_draft: Option<Numbering>,
    pub num_errors: Vec<String>,
    // Auto selection
    pub auto: bool,
    pub try_doc: String,
    pub try_customer: String,
    pub try_company: String,
    pub try_branch: String,
    // Import / Export
    pub import_name: String,
    pub import_errors: Vec<String>,
    pub editors: HashMap<&'static str, EditorBox>,
    // Choices
    pub customers: Vec<String>,
    pub companies: Vec<String>,
    pub branches: Vec<String>,
}

/// An editor with the traits the state needs.
#[derive(Debug, Clone, Default)]
pub struct EditorBox(pub Editor);

#[derive(Debug, Clone)]
pub enum Message {
    Sub(usize),
    PickTemplate(String),
    Set(&'static str, String),
    Flag(&'static str),
    /// Opens the file picker for the logo image.
    ChooseLogo,
    /// Imports this image file as the logo.
    LogoFile(std::path::PathBuf),
    /// Per-row Library buttons.
    DuplicateOne(i64),
    MakeDefaultOne(i64),
    AskDeleteOne(i64),
    Edit(&'static str, text_editor::Action),
    Note(String),
    Save,
    SaveNew,
    Discard,
    TestPdf,
    // Library
    Tab(usize),
    Search(String),
    Language(String),
    ResetAll,
    ToggleColumns,
    ColumnToggled(usize),
    SelectAllColumns,
    DeselectAllColumns,
    ResetColumns,
    RowSelected(i64, bool),
    SelectAllRows(Vec<i64>, bool),
    Preview(i64),
    EditTemplate(i64),
    DuplicateSelected,
    MakeDefault,
    AskDelete,
    ConfirmDelete,
    CancelDelete,
    ExportCsv,
    NewTemplate,
    NewName(String),
    NewDoc(String),
    NewFrom(String),
    CreateTemplate,
    CancelNew,
    // Preview
    Sample(String),
    // Numbering
    NumStart(String),
    NumPrefix(usize, String),
    NumDigits(usize, String),
    NumReset,
    NumDiscard,
    NumSave,
    // Auto selection
    AutoToggle,
    TryDoc(String),
    TryCustomer(String),
    TryCompany(String),
    TryBranch(String),
    // History
    Restore(i64),
    // Import / Export
    ExportAll,
    ExportSelected,
    ExportEverything,
    ChooseFile,
    ImportClear,
    Import,
    Noop,
}

fn default_visible() -> Vec<bool> {
    let mut v = vec![true; COLUMN_LABELS.len()];
    v[COLUMN_LABELS.len() - 1] = false;
    v
}

impl State {
    fn visible(&self) -> Vec<bool> {
        if self.column_visible.len() == COLUMN_LABELS.len() { self.column_visible.clone() } else { default_visible() }
    }

    fn current(&self) -> Option<&Template> {
        self.draft.as_ref().or_else(|| self.saved())
    }

    fn saved(&self) -> Option<&Template> {
        self.templates.iter().find(|t| t.id == self.tid).or_else(|| self.templates.first())
    }

    fn dirty(&self) -> bool {
        match (&self.draft, self.saved()) {
            (Some(d), Some(s)) => d != s,
            _ => false,
        }
    }

    fn editor(&self, key: &'static str) -> Editor {
        self.editors.get(key).map(|e| e.0.clone()).unwrap_or_default()
    }

    /// The toast text of the last success.
    pub fn message(&self) -> Option<String> {
        self.message.clone()
    }
}

fn store(ctx: &Ctx) -> TemplateStore {
    TemplateStore::new(ctx.db.clone())
}

pub fn load(ctx: &Ctx, sub: usize) -> State {
    let mut state = State { sub: sub.min(SUBS.len() - 1), try_doc: design::DOCS[0].to_string(), ..State::default() };
    state.language = String::new();
    reload(&mut state, ctx);
    refresh(&mut state, ctx);
    state
}

/// Reads everything the tabs show from the database.
pub fn reload(state: &mut State, ctx: &Ctx) {
    let s = store(ctx);
    state.templates = s.list(ctx.company_id).unwrap_or_default();
    state.auto = s.auto_selection(ctx.company_id);
    state.numbering = numbering::load(&ctx.db, ctx.company_id);
    state.customers = PartyService::new(ctx.db.clone()).list_customers(ctx.company_id).unwrap_or_default().into_iter().map(|c| c.name).collect();
    state.companies = OrganizationService::new(ctx.db.clone()).list_companies().unwrap_or_default().into_iter().map(|c| c.name).collect();
    state.branches = crate::backend::master_lists::MasterListRepository::new(ctx.db.clone())
        .list(ctx.company_id, crate::backend::master_lists::ListKind::Stores)
        .unwrap_or_default()
        .into_iter()
        .map(|r| r.name)
        .collect();
    if state.tid.is_none_or(|id| !state.templates.iter().any(|t| t.id == Some(id))) {
        state.tid = state.templates.first().and_then(|t| t.id);
    }
    state.selected.retain(|id| state.templates.iter().any(|t| t.id == Some(*id)));
    load_samples(state, ctx);
    sync_editors(state);
}

fn load_samples(state: &mut State, ctx: &Ctx) {
    let doc = state.current().map(|t| t.doc.clone()).unwrap_or_else(|| design::DOCS[0].to_string());
    state.samples = design::sample_documents(&ctx.db, ctx.company_id, &doc);
    state.sample = 0;
}

fn sync_editors(state: &mut State) {
    let values: Vec<(&'static str, String)> = AREAS.iter().filter(|k| **k != "import").map(|k| (*k, state.current().map(|t| t.get(k).to_string()).unwrap_or_default())).collect();
    for (k, v) in values {
        state.editors.insert(k, EditorBox(Editor::new(&v)));
    }
}

fn open(state: &mut State, ctx: &Ctx, id: i64, sub: usize) {
    state.tid = Some(id);
    state.draft = None;
    state.note.clear();
    state.errors.clear();
    state.sub = sub;
    load_samples(state, ctx);
    sync_editors(state);
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    apply(state, message, ctx);
    refresh(state, ctx);
}

/// Brings the sample documents, version list and paper up to date.
fn refresh(state: &mut State, ctx: &Ctx) {
    if state.samples.is_empty() {
        load_samples(state, ctx);
    }
    if let Some(id) = state.saved().and_then(|t| t.id) {
        state.history.insert(id, store(ctx).history(id));
    }
    state.preview = match (state.current(), state.samples.get(state.sample)) {
        (Some(t), Some(d)) => Some(design::preview(t, d)),
        _ => None,
    };
    let wanted = state.preview.as_ref().map(|p| p.logo_image.clone()).unwrap_or_default();
    if state.logo_view.as_ref().map(|l| l.0.as_str()) != Some(wanted.as_str()) {
        state.logo_view = logo::preview_svg(&wanted).map(|(bytes, w, h)| (wanted, svg::Handle::from_memory(bytes), w as f32 / h.max(1) as f32));
    }
}

fn apply(state: &mut State, message: Message, ctx: &Ctx) {
    state.message = None;
    state.error = None;
    let s = store(ctx);
    match message {
        Message::Sub(sub) => {
            state.sub = sub.min(SUBS.len() - 1);
            state.errors.clear();
            if sub == NUMBERING {
                state.numbering = numbering::load(&ctx.db, ctx.company_id);
            }
        }
        Message::PickTemplate(label) => {
            if state.dirty() {
                state.message = Some("Unsaved changes were discarded".into());
            }
            if let Some(id) = state.templates.iter().find(|t| template_label(t) == label).and_then(|t| t.id) {
                open(state, ctx, id, state.sub);
            }
        }
        Message::Set(key, value) => {
            let value = if matches!(key, "company" | "branch" | "customer") && value.starts_with("All ") { String::new() } else { value };
            edit(state, |t| {
                match key {
                    "name" => t.name = value,
                    "doc" => t.doc = value,
                    "status" => t.active = value == "Active",
                    _ => t.set(key, value),
                };
            });
        }
        Message::Flag("hdr.logoClear") => {
            edit(state, clear_logo);
            state.message = Some("Logo image removed".into());
        }
        Message::Flag(key) => edit(state, |t| {
            let on = !t.flag(key);
            t.set_flag(key, on);
        }),
        Message::ChooseLogo => {
            if let Some(path) = rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg"]).pick_file() {
                apply(state, Message::LogoFile(path), ctx);
            }
        }
        Message::LogoFile(path) => match logo::import(&path, &ctx.uploads_dir) {
            Ok((stored, w, h)) => {
                edit(state, |t| {
                    t.set("hdr.logoImg", stored.to_string_lossy().to_string());
                    t.set("hdr.logoW", w.to_string());
                    t.set("hdr.logoH", h.to_string());
                    t.set_flag("hdr.logo", true);
                });
                state.message = Some("Logo added".into());
            }
            Err(err) => state.error = Some(err),
        },
        Message::DuplicateOne(id) => {
            state.selected = HashSet::from([id]);
            apply(state, Message::DuplicateSelected, ctx);
        }
        Message::MakeDefaultOne(id) => {
            state.selected = HashSet::from([id]);
            apply(state, Message::MakeDefault, ctx);
            state.selected.clear();
        }
        Message::AskDeleteOne(id) => state.confirm_delete = Some(vec![id]),
        Message::Edit(key, action) => {
            if let Some(e) = state.editors.get_mut(key) {
                e.0.perform(action);
                let value = e.0.text();
                if key != "import" {
                    edit(state, |t| t.set(key, value));
                } else {
                    state.import_name.clear();
                    state.import_errors.clear();
                }
            }
        }
        Message::Note(note) => state.note = note,
        Message::Save | Message::SaveNew => {
            let as_new = matches!(message, Message::SaveNew);
            let Some(draft) = state.current().cloned() else { return };
            match s.save(ctx.company_id, ctx.current_user_id, &draft, &state.note, as_new) {
                Ok(saved) => {
                    state.message = Some(if as_new { "Saved as a new template".into() } else { format!("Template saved as version {}", saved.version) });
                    reload(state, ctx);
                    open(state, ctx, saved.id.unwrap_or_default(), state.sub);
                }
                Err(err) => state.errors = err.to_string().lines().map(String::from).collect(),
            }
        }
        Message::Discard => {
            state.draft = None;
            state.note.clear();
            state.errors.clear();
            sync_editors(state);
            state.message = Some("Changes discarded".into());
        }
        Message::TestPdf => test_pdf(state, ctx),
        Message::Tab(tab) => state.tab = tab.min(design::DOCS.len()),
        Message::Search(q) => state.search = q,
        Message::Language(l) => state.language = if l.starts_with("All ") { String::new() } else { l },
        Message::ResetAll => {
            state.tab = 0;
            state.search.clear();
            state.language.clear();
        }
        Message::ToggleColumns => state.columns_open = !state.columns_open,
        Message::ColumnToggled(i) => {
            let mut v = state.visible();
            if let Some(x) = v.get_mut(i) {
                *x = !*x;
            }
            state.column_visible = v;
        }
        Message::SelectAllColumns => state.column_visible = vec![true; COLUMN_LABELS.len()],
        Message::DeselectAllColumns => state.column_visible = vec![false; COLUMN_LABELS.len()],
        Message::ResetColumns => state.column_visible = default_visible(),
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
        Message::Preview(id) => open(state, ctx, id, PREVIEW),
        Message::EditTemplate(id) => open(state, ctx, id, BUILDER),
        Message::DuplicateSelected => {
            let ids: Vec<i64> = state.selected.iter().copied().collect();
            match s.duplicate(ctx.company_id, ctx.current_user_id, &ids) {
                Ok(copies) => {
                    state.selected.clear();
                    state.message = Some(format!("{} duplicated", copies.len()));
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::MakeDefault => {
            if let Some(id) = state.selected.iter().next().copied().filter(|_| state.selected.len() == 1) {
                match s.make_default(ctx.company_id, ctx.current_user_id, id) {
                    Ok(()) => {
                        let name = state.templates.iter().find(|t| t.id == Some(id)).map(|t| t.name.clone()).unwrap_or_default();
                        state.message = Some(format!("{name} is now the default template"));
                        reload(state, ctx);
                    }
                    Err(err) => state.error = Some(err.to_string()),
                }
            }
        }
        Message::AskDelete => state.confirm_delete = Some(state.selected.iter().copied().collect()),
        Message::CancelDelete => state.confirm_delete = None,
        Message::ConfirmDelete => {
            let ids = state.confirm_delete.take().unwrap_or_default();
            match s.delete(ctx.company_id, ctx.current_user_id, &ids) {
                Ok(n) => {
                    state.selected.clear();
                    state.message = Some(format!("{n} deleted"));
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::ExportCsv => {
            let rows: Vec<Vec<String>> = library_rows(state).iter().map(|t| library_cells(state, t)).collect();
            let path = ctx.export_path("templates.csv");
            match std::fs::write(&path, csv::export_csv(&COLUMN_LABELS, &rows)) {
                Ok(()) => state.message = Some(format!("Exported {} template(s) to {}", rows.len(), path.display())),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::NewTemplate => state.new_dialog = Some(NewDialog { doc: design::DOCS[0].to_string(), ..NewDialog::default() }),
        Message::NewName(v) => {
            if let Some(d) = state.new_dialog.as_mut() {
                d.name = v;
                d.errors.clear();
            }
        }
        Message::NewDoc(v) => {
            if let Some(d) = state.new_dialog.as_mut() {
                d.doc = v;
            }
        }
        Message::NewFrom(v) => {
            if let Some(d) = state.new_dialog.as_mut() {
                d.from = if v == BLANK { String::new() } else { v };
            }
        }
        Message::CancelNew => state.new_dialog = None,
        Message::CreateTemplate => {
            let Some(d) = state.new_dialog.clone() else { return };
            let from = state.templates.iter().find(|t| template_label(t) == d.from).and_then(|t| t.id);
            match s.create(ctx.company_id, ctx.current_user_id, &d.name, &d.doc, from) {
                Ok(t) => {
                    state.new_dialog = None;
                    state.message = Some("Template created".into());
                    reload(state, ctx);
                    open(state, ctx, t.id.unwrap_or_default(), BUILDER);
                }
                Err(err) => {
                    if let Some(dialog) = state.new_dialog.as_mut() {
                        dialog.errors = err.to_string().lines().map(String::from).collect();
                    }
                }
            }
        }
        Message::Sample(label) => {
            if let Some(i) = state.samples.iter().position(|d| sample_label(d) == label) {
                state.sample = i;
            }
        }
        Message::NumStart(v) => numbering_edit(state, |n| n.start = v),
        Message::NumPrefix(i, v) => numbering_edit(state, |n| n.set_prefix(numbering::KINDS[i], v)),
        Message::NumDigits(i, v) => numbering_edit(state, |n| n.set_digits(numbering::KINDS[i], v)),
        Message::NumReset => {
            state.num_draft = Some(Numbering::default());
            state.num_errors.clear();
        }
        Message::NumDiscard => {
            state.num_draft = None;
            state.num_errors.clear();
        }
        Message::NumSave => {
            let draft = state.num_draft.clone().unwrap_or_else(|| state.numbering.clone());
            match numbering::save(&ctx.db, ctx.company_id, &draft) {
                Ok(()) => {
                    state.numbering = numbering::load(&ctx.db, ctx.company_id);
                    state.num_draft = None;
                    state.num_errors.clear();
                    state.message = Some("Numbering saved".into());
                }
                Err(err) => state.num_errors = err.to_string().lines().map(String::from).collect(),
            }
        }
        Message::AutoToggle => match s.set_auto_selection(ctx.company_id, !state.auto) {
            Ok(()) => state.auto = s.auto_selection(ctx.company_id),
            Err(err) => state.error = Some(err.to_string()),
        },
        Message::TryDoc(v) => state.try_doc = v,
        Message::TryCustomer(v) => state.try_customer = if v.starts_with("Any ") { String::new() } else { v },
        Message::TryCompany(v) => state.try_company = if v.starts_with("Any ") { String::new() } else { v },
        Message::TryBranch(v) => state.try_branch = if v.starts_with("Any ") { String::new() } else { v },
        Message::Restore(version) => {
            if let Some(id) = state.tid {
                match s.restore(ctx.company_id, id, version) {
                    Ok(t) => {
                        state.draft = Some(t);
                        state.note = format!("Restored version {version}");
                        state.sub = BUILDER;
                        sync_editors(state);
                        state.message = Some(format!("Version {version} loaded. Review it and save."));
                    }
                    Err(err) => state.error = Some(err.to_string()),
                }
            }
        }
        Message::ExportAll => export_file(state, ctx, "templates.json", None, false),
        Message::ExportSelected => {
            if let Some(id) = state.saved().and_then(|t| t.id) {
                export_file(state, ctx, &format!("template_{id}.json"), Some(vec![id]), false);
            }
        }
        Message::ExportEverything => export_file(state, ctx, "templates_all.json", None, true),
        Message::ChooseFile => {
            if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                match std::fs::read_to_string(&path) {
                    Ok(text) => {
                        state.editors.insert("import", EditorBox(Editor::new(&text)));
                        state.import_name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        state.import_errors.clear();
                    }
                    Err(err) => state.import_errors = vec![err.to_string()],
                }
            }
        }
        Message::ImportClear => {
            state.editors.insert("import", EditorBox::default());
            state.import_name.clear();
            state.import_errors.clear();
        }
        Message::Import => {
            let text = state.editor("import").text();
            match s.import(ctx.company_id, ctx.current_user_id, &text) {
                Ok((added, skipped)) => {
                    state.import_errors = skipped.clone();
                    state.editors.insert("import", EditorBox::default());
                    state.import_name.clear();
                    state.message = Some(format!("Imported {added} template(s){}", if skipped.is_empty() { "" } else { ". Some items were skipped." }));
                    reload(state, ctx);
                }
                Err(err) => state.import_errors = err.to_string().lines().map(String::from).collect(),
            }
        }
        Message::Noop => {}
    }
}

const BLANK: &str = "Blank template";

fn edit(state: &mut State, change: impl FnOnce(&mut Template)) {
    let Some(mut t) = state.current().cloned() else { return };
    let doc_before = t.doc.clone();
    change(&mut t);
    let doc_changed = t.doc != doc_before;
    state.draft = Some(t);
    state.errors.clear();
    if doc_changed {
        state.samples.clear();
    }
}

fn clear_logo(t: &mut Template) {
    for key in ["hdr.logoImg", "hdr.logoW", "hdr.logoH"] {
        t.set(key, if key == "hdr.logoImg" { "" } else { "0" });
    }
}

fn numbering_edit(state: &mut State, change: impl FnOnce(&mut Numbering)) {
    let mut n = state.num_draft.clone().unwrap_or_else(|| state.numbering.clone());
    change(&mut n);
    state.num_draft = Some(n);
    state.num_errors.clear();
}

fn export_file(state: &mut State, ctx: &Ctx, name: &str, ids: Option<Vec<i64>>, everything: bool) {
    match store(ctx).export(ctx.company_id, ids.as_deref(), everything) {
        Ok(text) => {
            let path = ctx.export_path(name);
            match std::fs::write(&path, text) {
                Ok(()) => state.message = Some(format!("Saved {}", path.display())),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Err(err) => state.error = Some(err.to_string()),
    }
}

fn test_pdf(state: &mut State, ctx: &Ctx) {
    let Some(t) = state.current().cloned() else { return };
    let problems = t.problems(&state.templates);
    if !problems.is_empty() {
        state.errors = problems;
        return;
    }
    let Some(doc) = state.samples.get(state.sample).cloned() else {
        state.error = Some("There is no sample document for this template".into());
        return;
    };
    let bytes = document_print::render(&doc, &t.print_options(Some(&doc)), chrono::Utc::now().date_naive());
    let path = ctx.export_path(&format!("template_test_{}.pdf", doc.number.replace(['/', ' '], "_")));
    match std::fs::write(&path, bytes) {
        Ok(()) => state.message = Some(format!("Saved {}", path.display())),
        Err(err) => state.error = Some(err.to_string()),
    }
}

fn template_label(t: &Template) -> String {
    format!("{} · {}", t.name, t.doc)
}

fn sample_label(d: &Document) -> String {
    let party = d.get("Customer");
    let party = if party.is_empty() { d.get("Vendor") } else { party };
    let party = party.split_once(" · ").map_or(party, |(_, n)| n);
    if party.is_empty() { format!("{} · {}", d.number, d.kind.label()) } else { format!("{} · {} · {party}", d.number, d.kind.label()) }
}

// ---- the library --------------------------------------------------------

fn library_rows(state: &State) -> Vec<&Template> {
    let q = state.search.trim().to_lowercase();
    state
        .templates
        .iter()
        .filter(|t| state.tab == 0 || t.doc == design::DOCS[state.tab - 1])
        .filter(|t| state.language.is_empty() || t.get("lang") == state.language)
        .filter(|t| {
            q.is_empty() || format!("{} {} {} {}", t.name, t.doc, scope(state, t), t.get("lang")).to_lowercase().contains(&q)
        })
        .collect()
}

fn scope(_state: &State, t: &Template) -> String {
    t.scope(&|name| name.to_string())
}

fn library_cells(state: &State, t: &Template) -> Vec<String> {
    vec![
        t.code.clone(),
        t.name.clone(),
        t.doc.clone(),
        scope(state, t),
        t.page_text(),
        t.get("lang").to_string(),
        format!("v{}", t.version),
        if t.is_default() { "Default" } else { "—" }.to_string(),
        if t.active { "Active" } else { "Inactive" }.to_string(),
        if t.updated.is_empty() { "—".to_string() } else { t.updated.clone() },
    ]
}

/// `rowBtns` after Edit: Make default is left out for the default template.
fn row_buttons(is_default: bool) -> Vec<&'static str> {
    let mut v = vec!["Duplicate"];
    if !is_default {
        v.push("Make default");
    }
    v.push("Delete");
    v
}

fn library(state: &State, theme: Theme) -> Element<'_, Message> {
    let found = library_rows(state);
    let total = found.len();
    let mut tabs_list: Vec<(String, Option<usize>)> = vec![("All".into(), Some(state.templates.len()))];
    tabs_list.extend(design::DOCS.iter().map(|d| (d.to_string(), Some(state.templates.iter().filter(|t| t.doc == *d).count()))));
    let languages = std::iter::once("All languages".to_string()).chain(design::LANGS.iter().map(|l| l.to_string())).collect::<Vec<_>>();
    let language_select: Element<'_, Message> = container(
        dropdown::form_select(theme, languages, Some(if state.language.is_empty() { "All languages".to_string() } else { state.language.clone() }), Message::Language).width(Length::Fill),
    )
    .width(Length::Fixed(spacing::grown(170.0)))
    .into();
    let segments = tabs::segmented(theme, &tabs_list, state.tab, Message::Tab);
    let search_box: Element<'_, Message> = container(
        text_input("Search templates...", &state.search)
            .on_input(Message::Search)
            .style(inputs::text(theme))
            .padding(iced::Padding { top: spacing::SPACE_8, right: spacing::SPACE_12, bottom: spacing::SPACE_8, left: spacing::SPACE_12 })
            .size(typography::small())
            .width(Length::Fill),
    )
    .width(Length::Fixed(list_page::search_width()))
    .into();
    let add = button(
        row![icons::icon(icons::ADD).size(typography::label()), text("New template").size(typography::caption()).font(fonts::MEDIUM)]
            .spacing(spacing::SPACE_6)
            .align_y(iced::Alignment::Center),
    )
    .padding([spacing::SPACE_8, spacing::SPACE_12])
    .style(button_style::primary(theme))
    .on_press(Message::NewTemplate);
    let bar: Element<'_, Message> = column![
        segments,
        row![
            search_box,
            language_select,
            iced::widget::Space::with_width(Length::Fill),
            list_page::tool_button(theme, "Reset All", Message::ResetAll),
            list_page::tool_button(theme, "Columns", Message::ToggleColumns),
            add,
        ]
        .spacing(spacing::SPACE_8)
        .align_y(iced::Alignment::Center),
    ]
    .spacing(spacing::SPACE_12)
    .into();
    let visible = state.visible();
    let columns: Vec<ColumnDef> = COLUMN_LABELS
        .iter()
        .enumerate()
        .map(|(i, l)| ColumnDef::new(l, Length::FillPortion([2, 6, 4, 3, 3, 3, 2, 2, 2, 3][i])))
        .collect();
    let rows: Vec<Row> = found
        .iter()
        .map(|t| {
            let c = library_cells(state, t);
            Row::new(vec![
                Cell::text(c[0].clone()),
                Cell::strong(c[1].clone()),
                Cell::text(c[2].clone()),
                Cell::text(c[3].clone()),
                Cell::text(c[4].clone()),
                Cell::text(c[5].clone()),
                Cell::text(c[6].clone()),
                if t.is_default() { Cell::status("Default", BadgeTone::Neutral) } else { Cell::status("—", BadgeTone::Neutral) },
                if t.active { Cell::status("Active", BadgeTone::Positive) } else { Cell::status("Inactive", BadgeTone::Neutral) },
                Cell::text(c[9].clone()),
            ])
            .with_primary_action("Edit")
            .with_extra_actions(row_buttons(t.is_default()).iter().map(|l| l.to_string()).collect())
        })
        .collect();
    let ids: Vec<i64> = found.iter().map(|t| t.id.unwrap_or_default()).collect();
    let flags: Vec<bool> = ids.iter().map(|id| state.selected.contains(id)).collect();
    let defaults: Vec<bool> = found.iter().map(|t| t.is_default()).collect();
    let (row_ids, select_ids, open_ids, edit_ids, extra_ids) = (ids.clone(), ids.clone(), ids.clone(), ids.clone(), ids);
    let table = data_table::view_flat_actions(
        theme,
        columns,
        &visible,
        rows,
        Some(flags),
        move |i, on| Message::RowSelected(row_ids[i], on),
        move |on| Message::SelectAllRows(select_ids.clone(), on),
        move |i| Message::Preview(open_ids[i]),
        move |i| Message::EditTemplate(edit_ids[i]),
        move |i, n| match row_buttons(defaults[i]).get(n) {
            Some(&"Duplicate") => Message::DuplicateOne(extra_ids[i]),
            Some(&"Make default") => Message::MakeDefaultOne(extra_ids[i]),
            _ => Message::AskDeleteOne(extra_ids[i]),
        },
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
    let mut content = column![
        note(theme, "Each document type has its own templates. Open a template name to preview it, choose Edit to change it, or Make default to use it when nothing more specific matches."),
        bar
    ]
    .spacing(spacing::SPACE_16);
    if !state.selected.is_empty() {
        let bulk = |label: &'static str, m: Message, destructive: bool| {
            let b = button(text(label).size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_14]).on_press(m);
            if destructive { b.style(button_style::destructive(theme)) } else { b.style(button_style::neutral(theme)) }
        };
        let mut line = row![text(format!("{} selected", state.selected.len())).size(typography::label()).color(theme.neutral_front())]
            .spacing(spacing::SPACE_12)
            .align_y(iced::Alignment::Center);
        line = line.push(bulk("Duplicate Selected", Message::DuplicateSelected, false)).push(bulk("Delete Selected", Message::AskDelete, true));
        content = content.push(line);
    }
    if state.columns_open {
        content = content.push(data_table::columns_panel(
            theme,
            &COLUMN_LABELS,
            &visible,
            Message::ColumnToggled,
            Message::SelectAllColumns,
            Message::DeselectAllColumns,
            Message::ResetColumns,
        ));
    }
    content.push(list_page::card(theme, table, footer)).into()
}

// ---- small pieces -----------------------------------------------------------

/// `isNote`: a muted explanation line in a card.
fn note<'a>(theme: Theme, value: &str) -> Element<'a, Message> {
    // `.anote`: 12/16 padding, 14 px text in the normal colour.
    container(text(value.to_string()).size(typography::label()).color(theme.text_primary()))
        .padding([spacing::SPACE_12, spacing::SPACE_16])
        .width(Length::Fill)
        .style(panels::card(theme, states::RADIUS_LG))
        .into()
}

fn errors_card<'a>(theme: Theme, title: &str, items: &[String]) -> Element<'a, Message> {
    let mut list = column![].spacing(spacing::SPACE_4);
    for e in items {
        list = list.push(text(e.clone()).size(typography::label()).color(theme.negative_front()));
    }
    card_blocks::card(theme, title, "", list.into())
}

fn text_box<'a>(theme: Theme, value: &str, on_input: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    text_input("", value).on_input(on_input).style(inputs::text(theme)).size(typography::form_input()).padding([spacing::SPACE_10, spacing::SPACE_12]).width(Length::Fill).into()
}

fn read_only<'a>(theme: Theme, value: &str) -> Element<'a, Message> {
    // `.inp.aro`: read-only, but in the normal text colour.
    text_input("", value)
        .style(move |t, s| iced::widget::text_input::Style { value: theme.text_primary(), ..inputs::text(theme)(t, s) })
        .size(typography::form_input())
        .padding([spacing::SPACE_10, spacing::SPACE_12])
        .width(Length::Fill)
        .into()
}

fn select<'a>(theme: Theme, options: Vec<String>, value: &str, on: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    let selected = options.iter().find(|o| *o == value).cloned();
    dropdown::form_select(theme, options, selected, on).width(Length::Fill).into()
}

fn with_hint<'a>(theme: Theme, body: Element<'a, Message>, hint: &str) -> Element<'a, Message> {
    if hint.is_empty() {
        body
    } else {
        column![body, labels::muted(theme, hint.to_string(), typography::caption())].spacing(spacing::SPACE_6).into()
    }
}

fn actions<'a>(theme: Theme, buttons: Vec<(&'static str, Message, bool)>) -> Element<'a, Message> {
    let mut line = row![iced::widget::Space::with_width(Length::Fill)].spacing(spacing::SPACE_8);
    for (label, m, primary) in buttons {
        line = line.push(list_page::step_button(theme, label, primary, Some(m)));
    }
    line.into()
}

/// A field of a Builder card.
enum F {
    Text(&'static str, &'static str, bool, &'static str),
    Area(&'static str, &'static str, &'static str),
    Pick(&'static str, &'static str, Vec<String>, bool),
    Check(&'static str, &'static str),
    Read(&'static str, String, bool),
    /// A file field: label, what it holds, the button's message.
    File(&'static str, String, Message),
}

fn render<'a>(state: &'a State, theme: Theme, t: &'a Template, f: F) -> (u16, Element<'a, Message>) {
    match f {
        F::Text(label, key, wide, hint) => {
            let value = match key {
                "name" => t.name.as_str(),
                k => t.get(k),
            };
            (if wide { 2 } else { 1 }, card_blocks::field(theme, label, with_hint(theme, text_box(theme, value, move |v| Message::Set(key, v)), hint), 1))
        }
        F::Area(label, key, hint) => {
            let editor = state.editors.get(key).map(|e| e.0.content());
            let body: Element<'a, Message> = match editor {
                Some(content) => text_editor(content)
                    .on_action(move |a| Message::Edit(key, a))
                    .style(inputs::text_edit(theme))
                    .size(typography::form_input())
                    .padding([spacing::SPACE_10, spacing::SPACE_12])
                    .height(Length::Fixed(spacing::grown(spacing::TEXT_AREA_HEIGHT)))
                    .into(),
                None => read_only(theme, ""),
            };
            (2, card_blocks::field(theme, label, with_hint(theme, body, hint), 1))
        }
        F::Pick(label, key, options, wide) => {
            let value = match key {
                "doc" => t.doc.clone(),
                "status" => if t.active { "Active" } else { "Inactive" }.to_string(),
                "company" | "branch" | "customer" if t.get(key).is_empty() => options.first().cloned().unwrap_or_default(),
                k => t.get(k).to_string(),
            };
            let hint = match key {
                "page.size" => "Thermal receipts grow to fit the content.",
                "page.pages" => "Fit on one page shrinks the text if needed.",
                _ => "",
            };
            let body = with_hint(theme, select(theme, options, &value, move |v| Message::Set(key, v)), hint);
            (if wide { 2 } else { 1 }, card_blocks::field(theme, label, body, 1))
        }
        F::Check(label, key) => {
            let on = if key == "def" { t.is_default() } else { t.flag(key) };
            (1, card_blocks::check_field(theme, label.to_string(), on, Message::Flag(key)))
        }
        F::File(label, value, pick) => {
            let line: Element<'a, Message> = row![
                button(text("Choose image").size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_16]).style(button_style::outlined(theme, false)).on_press(pick),
                labels::muted(theme, value, typography::label()),
            ]
            .spacing(spacing::SPACE_12)
            .align_y(iced::Alignment::Center)
            .into();
            (2, card_blocks::field(theme, label, line, 1))
        }
        F::Read(label, value, wide) => {
            let hint = if label == "Orientation" { "Thermal paper is always portrait." } else { "" };
            (if wide { 2 } else { 1 }, card_blocks::field(theme, label, with_hint(theme, read_only(theme, &value), hint), 1))
        }
    }
}

fn card<'a>(state: &'a State, theme: Theme, t: &'a Template, title: &str, sub: &str, fields: Vec<F>) -> Element<'a, Message> {
    let items = fields.into_iter().map(|f| render(state, theme, t, f)).collect();
    container(card_blocks::card(theme, title, sub, card_blocks::grid(items, 2))).width(Length::FillPortion(1)).into()
}

fn two<'a>(a: Element<'a, Message>, b: Element<'a, Message>) -> Element<'a, Message> {
    row![a, b].spacing(spacing::SPACE_16).align_y(iced::Alignment::Start).into()
}

fn with_all(first: &str, list: &[String]) -> Vec<String> {
    std::iter::once(first.to_string()).chain(list.iter().cloned()).collect()
}

// ---- the designer tabs ----------------------------------------------------------

/// The Template card, the errors and the action row shared by the designer tabs.
fn toolbar<'a>(state: &'a State, theme: Theme, t: &'a Template) -> Vec<Element<'a, Message>> {
    let saved_version = state.saved().map_or(1, |s| s.version);
    let mut fields: Vec<(u16, Element<'a, Message>)> = vec![
        (
            2,
            card_blocks::field(
                theme,
                "Template",
                select(theme, state.templates.iter().map(template_label).collect(), &state.saved().map(template_label).unwrap_or_default(), Message::PickTemplate),
                1,
            ),
        ),
        (1, card_blocks::field(theme, "Saved version", read_only(theme, &format!("v{saved_version}{}", if state.dirty() { "  ·  unsaved changes" } else { "" })), 1)),
    ];
    let designing = state.sub == BUILDER || state.sub == PRINT;
    if designing {
        fields.push((2, card_blocks::field(theme, "Version note", text_input("What did you change? (optional)", &state.note).on_input(Message::Note).style(inputs::text(theme)).size(typography::form_input()).padding([spacing::SPACE_10, spacing::SPACE_12]).width(Length::Fill).into(), 1)));
    }
    let mut out: Vec<Element<'a, Message>> = vec![card_blocks::card(theme, "Template", &format!("{}  ·  {}", t.doc, t.get("lang")), card_blocks::grid(fields, 4))];
    if !state.errors.is_empty() {
        out.push(errors_card(theme, "Please fix the following before saving:", &state.errors));
    }
    if designing {
        out.push(actions(
            theme,
            vec![
                ("Back to library", Message::Sub(LIBRARY), false),
                ("Discard changes", Message::Discard, false),
                ("Download test PDF", Message::TestPdf, false),
                ("Save as new template", Message::SaveNew, false),
                ("Save template", Message::Save, true),
            ],
        ));
    }
    out
}

fn builder<'a>(state: &'a State, theme: Theme, t: &'a Template) -> Vec<Element<'a, Message>> {
    let docs: Vec<String> = design::DOCS.iter().map(|d| d.to_string()).collect();
    let langs: Vec<String> = design::LANGS.iter().map(|d| d.to_string()).collect();
    let pick = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let details = card(
        state,
        theme,
        t,
        "Template details",
        "Name, document and where this template is used.",
        vec![
            F::Text("Template name *", "name", true, ""),
            F::Pick("Document", "doc", docs, false),
            F::Pick("Status", "status", pick(&["Active", "Inactive"]), false),
            F::Check("Default for this document", "def"),
            F::Pick("Language", "lang", langs, false),
            F::Pick("Company", "company", with_all("All companies", &state.companies), false),
            F::Pick("Branch", "branch", with_all("All branches", &state.branches), false),
            F::Pick("Customer (customer-specific)", "customer", with_all("All customers", &state.customers), true),
        ],
    );
    let logo = card(
        state,
        theme,
        t,
        "Logo and header",
        "Company details at the top of the page.",
        vec![
            F::Check("Show logo", "hdr.logo"),
            F::Text("Logo text (if no image)", "hdr.logoText", false, ""),
            F::File(
                "Logo image",
                if t.get("hdr.logoImg").is_empty() { "No image. The logo text is used.".to_string() } else { format!("Image added ({} x {} px)", t.get("hdr.logoW"), t.get("hdr.logoH")) },
                Message::ChooseLogo,
            ),
            F::Check("Remove logo image (tick to clear)", "hdr.logoClear"),
            F::Text("Company name", "hdr.company", true, ""),
            F::Area("Address and contact lines", "hdr.lines", "One line per row."),
            F::Text("Document title", "hdr.title", true, "Leave empty to use the document name."),
            F::Check("Show title", "hdr.showTitle"),
            F::Pick("Header layout", "style.align", pick(&["Left", "Center", "Right"]), false),
            F::Check("Coloured line under header", "style.band"),
        ],
    );
    let fonts_card = card(
        state,
        theme,
        t,
        "Fonts and colours",
        "How the text and accents look.",
        vec![
            F::Pick("Font", "style.font", design::FONTS.iter().map(|f| f.to_string()).collect(), false),
            F::Text("Base font size", "page.fs", false, "In points, from 5 to 30."),
            F::Text("Accent colour", "style.color", false, "A colour code such as #1f4e8c."),
            F::Read("Colour code", t.get("style.color").to_string(), false),
        ],
    );
    let columns = card(
        state,
        theme,
        t,
        "Table columns",
        "Choose what shows on item lines.",
        vec![
            F::Check("Row number", "cols.sr"),
            F::Check("Item", "cols.item"),
            F::Check("Description", "cols.desc"),
            F::Check("Quantity", "cols.qty"),
            F::Check("Unit", "cols.unit"),
            F::Check("Price", "cols.price"),
            F::Check("Discount %", "cols.disc"),
            F::Check("Tax %", "cols.tax"),
            F::Check("Amount", "cols.amount"),
            F::Read("Note", "Receipts, vouchers and journals use fixed columns.".into(), true),
        ],
    );
    let tax = card(
        state,
        theme,
        t,
        "Tax details",
        "Tax numbers and notes on the document.",
        vec![
            F::Check("Show tax details", "tax.show"),
            F::Text("NTN", "tax.ntn", false, ""),
            F::Text("STRN", "tax.strn", false, ""),
            F::Check("Show tax breakup by rate", "tax.breakup"),
            F::Area("Tax note", "tax.note", ""),
            F::Check("Show due date", "meta.due"),
            F::Check("Show status", "meta.status"),
            F::Check("Show reference", "meta.ref"),
        ],
    );
    let footer = card(
        state,
        theme,
        t,
        "Footer, signature and terms",
        "Bottom of the page.",
        vec![
            F::Text("Footer text", "footer", true, ""),
            F::Check("Show signature lines", "sig.on"),
            F::Text("Left signature label", "sig.left", false, ""),
            F::Text("Right signature label", "sig.right", false, ""),
            F::Area("Terms and conditions", "terms", ""),
        ],
    );
    let codes = card(
        state,
        theme,
        t,
        "Codes and watermark",
        "QR code, barcode and background text.",
        vec![
            F::Check("QR code", "qr"),
            F::Check("Barcode (Code 39)", "barcode"),
            F::Pick("Watermark", "wm", design::WATERMARKS.iter().map(|w| w.to_string()).collect(), true),
            F::Text("Custom watermark text", "wmText", true, "Automatic shows Draft, Paid or Overdue from the document."),
        ],
    );
    let custom = card(
        state,
        theme,
        t,
        "Custom fields",
        "Extra lines shown under the header.",
        vec![F::Area("Fields", "cf", "One per line as Label: value. You can use {no}, {date}, {party}, {total} and {company}.")],
    );
    vec![two(details, logo), two(fonts_card, columns), two(tax, footer), two(codes, custom), paper(state, theme, t, "Live preview", &format!("Shows the saved and unsaved choices on a sample {}.", t.doc.to_lowercase()))]
}

fn print_tab<'a>(state: &'a State, theme: Theme, t: &'a Template) -> Vec<Element<'a, Message>> {
    let custom = t.get("page.size") == "Custom";
    let thermal = t.thermal();
    let (w, h) = t.page_mm();
    let options = t.print_options(None);
    let (aw, ah) = document_print::printable_area_mm(&options);
    let fields = vec![
        F::Pick("Page size", "page.size", design::SIZES.iter().map(|s| s.to_string()).collect(), false),
        if thermal {
            F::Read("Orientation", "Portrait".into(), false)
        } else {
            F::Pick("Orientation", "page.orient", vec!["Portrait".into(), "Landscape".into()], false)
        },
        if custom { F::Text("Custom width (mm)", "page.w", false, "") } else { F::Read("Custom width (mm)", t.get("page.w").to_string(), false) },
        if custom { F::Text("Custom height (mm)", "page.h", false, "") } else { F::Read("Custom height (mm)", t.get("page.h").to_string(), false) },
        F::Text("Top margin (mm)", "page.mt", false, ""),
        F::Text("Right margin (mm)", "page.mr", false, ""),
        F::Text("Bottom margin (mm)", "page.mb", false, ""),
        F::Text("Left margin (mm)", "page.ml", false, ""),
        F::Pick("Long documents", "page.pages", vec!["Flow to next page".into(), "Fit on one page".into()], false),
        F::Check("Repeat table heading on each page", "page.repeat"),
        F::Check("Show page numbers", "page.pageNo"),
        F::Text("Copies per print", "page.copies", false, "1 to 5. Extra copies are marked Copy 1, Copy 2 and so on."),
        F::Read("Paper size", format!("{w:.0} x {h:.0} mm"), false),
        F::Read("Printable area", format!("{aw} x {ah} mm"), false),
    ];
    let items = fields.into_iter().map(|f| render(state, theme, t, f)).collect();
    vec![
        card_blocks::card(theme, "Page setup and print settings", "Applies to every PDF made from this template.", card_blocks::grid(items, 4)),
        paper(state, theme, t, "Preview", "Shows the page at its real proportions."),
    ]
}

fn paper<'a>(state: &'a State, theme: Theme, t: &'a Template, title: &str, sub: &str) -> Element<'a, Message> {
    let Some(preview) = state.preview.as_ref() else {
        return note(theme, "There is no sample document for this template yet. Create one first to see a preview.");
    };
    let m = [t.number("page.mt"), t.number("page.mr"), t.number("page.mb"), t.number("page.ml")];
    card_blocks::card(
        theme,
        title,
        sub,
        template_paper::view(
            theme,
            Paper {
                preview,
                accent: t.get("style.color"),
                font: t.get("style.font"),
                align: t.get("style.align"),
                band: t.flag("style.band"),
                logo: t.flag("hdr.logo"),
                logo_text: t.get("hdr.logoText"),
                logo_image: state.logo_view.as_ref().map(|(_, h, r)| (h, *r)),
                show_title: t.flag("hdr.showTitle"),
                page_mm: t.page_mm(),
                margins_mm: m,
                font_pt: t.number("page.fs"),
                thermal: t.thermal(),
            },
        ),
    )
}

fn preview_tab<'a>(state: &'a State, theme: Theme, t: &'a Template) -> Vec<Element<'a, Message>> {
    let labels_list: Vec<String> = if state.samples.is_empty() { vec!["No documents of this type yet".into()] } else { state.samples.iter().map(sample_label).collect() };
    let current = labels_list.get(state.sample).cloned().unwrap_or_default();
    vec![
        card_blocks::card(
            theme,
            "Preview options",
            "",
            card_blocks::grid(vec![(2, card_blocks::field(theme, "Sample document", select(theme, labels_list, &current, Message::Sample), 1))], 4),
        ),
        actions(theme, vec![("Edit this template", Message::Sub(BUILDER), false), ("Download PDF", Message::TestPdf, true)]),
        paper(state, theme, t, &t.name, &format!("{}  ·  version {}", t.doc, state.saved().map_or(1, |s| s.version))),
    ]
}

fn history_tab<'a>(state: &'a State, theme: Theme, t: &'a Template) -> Vec<Element<'a, Message>> {
    let saved = state.saved().unwrap_or(t);
    let versions: Vec<Version> = saved.id.map(|id| store_history(state, id)).unwrap_or_default();
    let rows = versions
        .iter()
        .map(|v| {
            vec![
                card_blocks::Cell::Text(format!("v{}{}", v.version, if v.version == saved.version { " (current)" } else { "" })),
                card_blocks::Cell::Text(v.when.clone()),
                card_blocks::Cell::Text(v.who.clone()),
                card_blocks::Cell::Text(v.note.clone()),
                if v.version == saved.version || !v.has_snapshot { card_blocks::Cell::Text(String::new()) } else { card_blocks::Cell::Button("Restore this version".into(), Message::Restore(v.version)) },
            ]
        })
        .collect();
    vec![
        note(theme, "Every save creates a new version. Restoring an older version loads it into the Builder as an unsaved change, so you can check it and then save it as a new version."),
        card_blocks::table(
            theme,
            card_blocks::Table {
                title: format!("Versions of {}", saved.name),
                sub: String::new(),
                buttons: Vec::new(),
                cols: vec![
                    card_blocks::Col::new("Version", 2, false),
                    card_blocks::Col::new("When", 2, false),
                    card_blocks::Col::new("Who", 2, false),
                    card_blocks::Col::new("Note", 4, false),
                    card_blocks::Col::new("", 3, true),
                ],
                rows,
                foot: Vec::new(),
                empty: "No versions yet.".into(),
            },
        ),
    ]
}

/// The saved versions of a template (cached per render in `state.history`).
fn store_history(state: &State, id: i64) -> Vec<Version> {
    state.history.get(&id).cloned().unwrap_or_default()
}

fn numbering_tab<'a>(state: &'a State, theme: Theme) -> Vec<Element<'a, Message>> {
    let n = state.num_draft.as_ref().unwrap_or(&state.numbering);
    let mut fields: Vec<(u16, Element<'a, Message>)> = vec![(
        2,
        card_blocks::field(
            theme,
            "First number for a new prefix",
            with_hint(theme, text_box(theme, &n.start, Message::NumStart), "Used when no document with the prefix exists yet. The default is 1001."),
            1,
        ),
    )];
    for (i, kind) in numbering::KINDS.iter().enumerate() {
        fields.push((1, card_blocks::field(theme, &format!("{} prefix", kind.label()), text_input(&numbering::default_prefix(*kind), &n.prefix_text(*kind)).on_input(move |v| Message::NumPrefix(i, v)).style(inputs::text(theme)).size(typography::form_input()).padding([spacing::SPACE_10, spacing::SPACE_12]).width(Length::Fill).into(), 1)));
        fields.push((
            1,
            card_blocks::field(
                theme,
                &format!("{} digits", kind.label()),
                with_hint(
                    theme,
                    text_input("0", &n.digits_text(*kind)).on_input(move |v| Message::NumDigits(i, v)).style(inputs::text(theme)).size(typography::form_input()).padding([spacing::SPACE_10, spacing::SPACE_12]).width(Length::Fill).into(),
                    if *kind == crate::backend::transactions::documents::Kind::Quotation { "0 = no padding. 4 gives 0001." } else { "" },
                ),
                1,
            ),
        ));
    }
    let rows = numbering::KINDS
        .iter()
        .map(|k| {
            vec![
                card_blocks::Cell::Text(k.label().to_string()),
                card_blocks::Cell::Mono(n.prefix(*k)),
                card_blocks::Cell::Text(if n.digits(*k) == 0 { "—".to_string() } else { n.digits(*k).to_string() }),
                card_blocks::Cell::Mono(n.format(*k, n.first())),
            ]
        })
        .collect();
    let mut out: Vec<Element<'a, Message>> = Vec::new();
    if !state.num_errors.is_empty() {
        out.push(errors_card(theme, "Please fix the following before saving:", &state.num_errors));
    }
    out.push(card_blocks::card(theme, "Document numbering", "Choose a prefix and the number of digits for every document type.", card_blocks::grid(fields, 4)));
    out.push(actions(theme, vec![("Reset to defaults", Message::NumReset, false), ("Discard changes", Message::NumDiscard, false), ("Save numbering", Message::NumSave, true)]));
    out.push(card_blocks::table(
        theme,
        card_blocks::Table {
            title: "Next number preview".into(),
            sub: "What the next new document will get. Existing numbers do not change.".into(),
            buttons: Vec::new(),
            cols: vec![card_blocks::Col::new("Document", 3, false), card_blocks::Col::new("Prefix", 2, false), card_blocks::Col::new("Digits", 1, true), card_blocks::Col::new("Next number", 2, false)],
            rows,
            foot: Vec::new(),
            empty: String::new(),
        },
    ));
    out
}

fn auto_tab<'a>(state: &'a State, theme: Theme) -> Vec<Element<'a, Message>> {
    let pick = design::pick_from(&state.templates, &state.try_doc, &state.try_customer, &state.try_company, &state.try_branch, state.auto);
    let any = |v: &str, none: &str| if v.is_empty() { none.to_string() } else { v.to_string() };
    let result: Vec<(&str, String)> = vec![
        ("Document", state.try_doc.clone()),
        ("Customer", any(&state.try_customer, "Any")),
        ("Company", any(&state.try_company, "Any")),
        ("Branch", any(&state.try_branch, "Any")),
        ("Template used", pick.as_ref().map_or("No active template".to_string(), |(t, _)| format!("{} ({})", t.name, t.code))),
        ("Why", pick.as_ref().map_or("Create an active template for this document.".to_string(), |(_, why)| why.clone())),
        ("Page", pick.as_ref().map_or("—".to_string(), |(t, _)| t.page_text())),
        ("Language", pick.as_ref().map_or("—".to_string(), |(t, _)| t.get("lang").to_string())),
    ];
    let scoped: Vec<Vec<card_blocks::Cell<Message>>> = state
        .templates
        .iter()
        .filter(|t| !t.get("customer").is_empty() || !t.get("company").is_empty() || !t.get("branch").is_empty())
        .map(|t| {
            vec![
                card_blocks::Cell::Text(t.name.clone()),
                card_blocks::Cell::Text(t.doc.clone()),
                card_blocks::Cell::Text(any(t.get("customer"), "Any")),
                card_blocks::Cell::Text(any(t.get("company"), "Any")),
                card_blocks::Cell::Text(any(t.get("branch"), "Any")),
                card_blocks::Cell::Tag(if t.active { "Active" } else { "Inactive" }.into(), if t.active { BadgeTone::Positive } else { BadgeTone::Neutral }),
            ]
        })
        .collect();
    let half = |e: Element<'a, Message>| container(e).width(Length::FillPortion(1));
    let try_it = card_blocks::card(
        theme,
        "Try it",
        "See which template a document would use.",
        card_blocks::grid(
            vec![
                (1, card_blocks::field(theme, "Document", select(theme, design::DOCS.iter().map(|d| d.to_string()).collect(), &state.try_doc, Message::TryDoc), 1)),
                (1, card_blocks::field(theme, "Customer", select(theme, with_all("Any customer", &state.customers), &any(&state.try_customer, "Any customer"), Message::TryCustomer), 1)),
                (1, card_blocks::field(theme, "Company", select(theme, with_all("Any company", &state.companies), &any(&state.try_company, "Any company"), Message::TryCompany), 1)),
                (1, card_blocks::field(theme, "Branch", select(theme, with_all("Any branch", &state.branches), &any(&state.try_branch, "Any branch"), Message::TryBranch), 1)),
            ],
            2,
        ),
    );
    let result_table = card_blocks::table(
        theme,
        card_blocks::Table {
            title: "Result".into(),
            sub: String::new(),
            buttons: Vec::new(),
            cols: vec![card_blocks::Col::new("Check", 1, false), card_blocks::Col::new("Value", 2, false)],
            rows: result.into_iter().map(|(k, v)| vec![card_blocks::Cell::Text(k.to_string()), card_blocks::Cell::Text(v)]).collect(),
            foot: Vec::new(),
            empty: String::new(),
        },
    );
    vec![
        note(theme, "When a document is printed, the system looks for a template in this order: one made for the customer, then one for the company or branch, then the default template for that document. If several match, the most specific one wins."),
        card_blocks::card(theme, "Automatic selection", "", card_blocks::check_field(theme, "Choose the template automatically when printing".into(), state.auto, Message::AutoToggle)),
        row![half(try_it), half(result_table)].spacing(spacing::SPACE_16).align_y(iced::Alignment::Start).into(),
        card_blocks::table(
            theme,
            card_blocks::Table {
                title: "Templates made for a customer, company or branch".into(),
                sub: String::new(),
                buttons: Vec::new(),
                cols: ["Template", "Document", "Customer", "Company", "Branch", "Status"].iter().map(|h| card_blocks::Col::new(h, 1, false)).collect(),
                rows: scoped,
                foot: Vec::new(),
                empty: "No scoped templates yet. Set a customer, company or branch in the Builder.".into(),
            },
        ),
    ]
}

fn impex_tab<'a>(state: &'a State, theme: Theme) -> Vec<Element<'a, Message>> {
    let mut out: Vec<Element<'a, Message>> = Vec::new();
    if !state.import_errors.is_empty() {
        out.push(errors_card(theme, "The import could not be completed:", &state.import_errors));
    }
    let export = card_blocks::card(
        theme,
        "Export",
        "",
        actions(theme, vec![("Export all templates", Message::ExportAll, false), ("Export selected template", Message::ExportSelected, false), ("Export everything (with email templates and numbering)", Message::ExportEverything, false)]),
    );
    out.push(export);
    let editor = state.editors.get("import").map(|e| e.0.content());
    let area: Element<'a, Message> = match editor {
        Some(content) => text_editor(content)
            .on_action(|a| Message::Edit("import", a))
            .style(inputs::text_edit(theme))
            .size(typography::form_input())
            .padding([spacing::SPACE_10, spacing::SPACE_12])
            .height(Length::Fixed(spacing::grown(spacing::TEXT_AREA_HEIGHT)))
            .into(),
        None => read_only(theme, ""),
    };
    let file_row: Element<'a, Message> = row![
        button(text("Choose file").size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_16]).style(button_style::outlined(theme, false)).on_press(Message::ChooseFile),
        labels::muted(theme, if state.import_name.is_empty() { "No file chosen".to_string() } else { format!("Loaded: {}", state.import_name) }, typography::label()),
    ]
    .spacing(spacing::SPACE_12)
    .align_y(iced::Alignment::Center)
    .into();
    out.push(card_blocks::card(
        theme,
        "Import",
        "Choose a file made by Export, or paste its content. Imported templates are added as new templates and never replace existing ones.",
        column![card_blocks::field(theme, "JSON file", file_row, 1), card_blocks::field(theme, "Or paste the JSON here", area, 1)].spacing(spacing::SPACE_16).into(),
    ));
    out.push(actions(theme, vec![("Clear", Message::ImportClear, false), ("Import templates", Message::Import, true)]));
    out
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    let items: Vec<(String, Option<usize>)> = SUBS.iter().map(|s| (s.to_string(), None)).collect();
    let strip = tabs::segmented(theme, &items, state.sub, Message::Sub);
    let gutter = spacing::page_gutter();
    let blocks: Vec<Element<'_, Message>> = match state.sub {
        LIBRARY => vec![library(state, theme)],
        NUMBERING => numbering_tab(state, theme),
        AUTO => auto_tab(state, theme),
        IMPEX => impex_tab(state, theme),
        sub => match state.current() {
            None => vec![note(theme, "There are no templates yet. Open the Library and create one.")],
            Some(t) => {
                let mut v = toolbar(state, theme, t);
                v.extend(match sub {
                    BUILDER => builder(state, theme, t),
                    PRINT => print_tab(state, theme, t),
                    HISTORY => history_tab(state, theme, t),
                    _ => preview_tab(state, theme, t),
                });
                v
            }
        },
    };
    let mut body = column![row![strip, iced::widget::Space::with_width(Length::Fill)]].spacing(spacing::SPACE_16);
    for b in blocks {
        body = body.push(b);
    }
    scrollable(container(body).padding(iced::Padding { top: 0.0, right: gutter, bottom: gutter, left: gutter }).width(Length::Fill)).height(Length::Fill).into()
}

pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if let Some(d) = &state.new_dialog {
        let docs: Vec<String> = design::DOCS.iter().map(|x| x.to_string()).collect();
        let from: Vec<String> = std::iter::once(BLANK.to_string()).chain(state.templates.iter().map(template_label)).collect();
        let fields = vec![
            Field::new("Template name", &d.name, FieldKind::Text, Box::new(Message::NewName)).required().wide(),
            Field::new("Document", &d.doc, FieldKind::Select(docs), Box::new(Message::NewDoc)),
            Field::new("Start from", if d.from.is_empty() { BLANK } else { &d.from }, FieldKind::Select(from), Box::new(Message::NewFrom)),
        ];
        return Some(dialogs::form(dialogs::Form {
            theme,
            title: "New template".into(),
            subtitle: "Start from a blank template or copy an existing one.".into(),
            fields,
            errors: d.errors.clone(),
            cancel: Message::CancelNew,
            save_label: "Create template".into(),
            on_save: Message::CreateTemplate,
        }));
    }
    if let Some(ids) = &state.confirm_delete {
        return Some(dialogs::notice(
            theme,
            "Please confirm".into(),
            String::new(),
            vec![format!("Delete {} selected template(s)? This cannot be undone.", ids.len())],
            vec![dialogs::Action { label: "Cancel", on_press: Message::CancelDelete, primary: false }, dialogs::Action { label: "Yes, delete", on_press: Message::ConfirmDelete, primary: true }],
            Message::CancelDelete,
        ));
    }
    None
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
        let dir = std::env::temp_dir().join(format!("mb_tpl_{}", std::process::id()));
        Ctx { db, company_id: 1, current_user_id: None, export_dir: dir, uploads_dir: PathBuf::from(".") }
    }

    fn build_all(state: &State) {
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(state, theme);
            let _ = overlay(state, theme);
        }
    }

    #[test]
    fn every_sub_tab_builds_in_both_themes_with_and_without_templates() {
        let ctx = ctx();
        let mut state = load(&ctx, 0);
        for sub in 0..SUBS.len() {
            update(&mut state, Message::Sub(sub), &ctx);
            build_all(&state);
        }
        design::seed_standard(&store(&ctx), 1).unwrap();
        reload(&mut state, &ctx);
        for sub in 0..SUBS.len() {
            update(&mut state, Message::Sub(sub), &ctx);
            build_all(&state);
        }
        update(&mut state, Message::ToggleColumns, &ctx);
        update(&mut state, Message::NewTemplate, &ctx);
        build_all(&state);
        update(&mut state, Message::CancelNew, &ctx);
        update(&mut state, Message::RowSelected(1, true), &ctx);
        update(&mut state, Message::AskDelete, &ctx);
        build_all(&state);
    }

    #[test]
    fn building_saving_and_restoring_a_template_goes_through_versions() {
        let ctx = ctx();
        design::seed_standard(&store(&ctx), 1).unwrap();
        let mut state = load(&ctx, 1);
        let id = state.templates[0].id.unwrap();
        update(&mut state, Message::EditTemplate(id), &ctx);
        update(&mut state, Message::Set("hdr.company", "Zed Traders".into()), &ctx);
        update(&mut state, Message::Flag("cols.desc"), &ctx);
        update(&mut state, Message::Set("style.color", "nope".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.errors.iter().any(|e| e.contains("accent colour")), "{:?}", state.errors);
        update(&mut state, Message::Set("style.color", "#336699".into()), &ctx);
        update(&mut state, Message::Note(" new look ".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.errors.is_empty(), "{:?}", state.errors);
        assert_eq!(state.saved().unwrap().version, 2);
        update(&mut state, Message::Sub(HISTORY), &ctx);
        build_all(&state);
        assert_eq!(state.history[&id].len(), 2);
        update(&mut state, Message::Restore(1), &ctx);
        assert_eq!(state.sub, BUILDER);
        assert_eq!(state.draft.as_ref().unwrap().get("hdr.company"), "Memonbooks Trading Pvt Ltd");
        assert!(state.dirty());
        update(&mut state, Message::Discard, &ctx);
        assert!(!state.dirty());
    }

    #[test]
    fn page_setup_numbering_auto_selection_and_import_export_work_from_the_view() {
        let ctx = ctx();
        design::seed_standard(&store(&ctx), 1).unwrap();
        let mut state = load(&ctx, PRINT);
        update(&mut state, Message::Set("page.size", "Custom".into()), &ctx);
        update(&mut state, Message::Set("page.w", "30".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.errors.iter().any(|e| e.contains("Custom page width")), "{:?}", state.errors);
        update(&mut state, Message::Set("page.w", "120".into()), &ctx);
        update(&mut state, Message::Set("page.h", "200".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.errors.is_empty(), "{:?}", state.errors);
        assert_eq!(state.saved().unwrap().page_mm(), (120.0, 200.0));
        update(&mut state, Message::Sub(PREVIEW), &ctx);
        update(&mut state, Message::TestPdf, &ctx);
        assert!(state.error.is_some() || state.message.is_some());
        // Numbering
        update(&mut state, Message::NumPrefix(3, "INV".into()), &ctx);
        update(&mut state, Message::NumSave, &ctx);
        assert!(state.num_errors.is_empty());
        assert_eq!(state.numbering.prefix(numbering::KINDS[3]), "INV");
        update(&mut state, Message::NumStart(String::new()), &ctx);
        update(&mut state, Message::NumSave, &ctx);
        assert!(!state.num_errors.is_empty());
        update(&mut state, Message::NumDiscard, &ctx);
        // Auto selection
        update(&mut state, Message::AutoToggle, &ctx);
        assert!(!state.auto);
        update(&mut state, Message::Sub(AUTO), &ctx);
        build_all(&state);
        // Export then import the file's text.
        update(&mut state, Message::ExportAll, &ctx);
        let text = std::fs::read_to_string(ctx.export_path("templates.json")).unwrap();
        state.editors.insert("import", EditorBox(Editor::new(&text)));
        update(&mut state, Message::Import, &ctx);
        assert!(state.import_errors.is_empty(), "{:?}", state.import_errors);
        assert_eq!(state.templates.len(), 20);
        let _ = std::fs::remove_dir_all(&ctx.export_dir);
    }

    #[test]
    fn a_logo_image_is_stored_previewed_printed_and_removed_and_row_buttons_work() {
        let dir = std::env::temp_dir().join(format!("mb_tpl_logo_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("logo.png");
        {
            let mut enc = png::Encoder::new(std::fs::File::create(&src).unwrap(), 4, 2);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&[90u8; 24]).unwrap();
        }
        let mut ctx = ctx();
        ctx.uploads_dir = dir.join("uploads");
        design::seed_standard(&store(&ctx), 1).unwrap();
        let mut state = load(&ctx, 0);
        let id = state.templates[0].id.unwrap();
        update(&mut state, Message::EditTemplate(id), &ctx);
        update(&mut state, Message::LogoFile(src.clone()), &ctx);
        let stored = state.draft.as_ref().unwrap().get("hdr.logoImg").to_string();
        assert!(std::path::Path::new(&stored).starts_with(&ctx.uploads_dir) && std::path::Path::new(&stored).exists());
        assert_eq!(state.draft.as_ref().unwrap().get("hdr.logoW"), "4");
        assert!(logo::preview_svg(&stored).is_some());
        build_all(&state);
        let o = state.draft.as_ref().unwrap().print_options(None);
        assert!(o.logo.is_some());
        update(&mut state, Message::LogoFile(dir.join("missing.png")), &ctx);
        assert!(state.error.is_some());
        update(&mut state, Message::Flag("hdr.logoClear"), &ctx);
        assert_eq!(state.draft.as_ref().unwrap().get("hdr.logoImg"), "");
        assert!(state.logo_view.is_none());
        assert!(state.draft.as_ref().unwrap().print_options(None).logo.is_none());
        // Library row buttons.
        update(&mut state, Message::Sub(LIBRARY), &ctx);
        build_all(&state);
        let before = state.templates.len();
        update(&mut state, Message::DuplicateOne(id), &ctx);
        assert_eq!(state.templates.len(), before + 1);
        let other = state.templates.iter().find(|t| t.doc == state.templates.iter().find(|x| x.id == Some(id)).unwrap().doc && t.id != Some(id)).and_then(|t| t.id).unwrap();
        update(&mut state, Message::MakeDefaultOne(other), &ctx);
        assert!(state.templates.iter().find(|t| t.id == Some(other)).unwrap().is_default());
        update(&mut state, Message::AskDeleteOne(other), &ctx);
        assert_eq!(state.confirm_delete, Some(vec![other]));
        build_all(&state);
        assert_eq!(row_buttons(true), vec!["Duplicate", "Delete"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_library_filters_creates_duplicates_and_refuses_to_delete_the_last_template() {
        let ctx = ctx();
        design::seed_standard(&store(&ctx), 1).unwrap();
        let mut state = load(&ctx, 0);
        update(&mut state, Message::Tab(2), &ctx);
        assert_eq!(library_rows(&state).len(), 1);
        update(&mut state, Message::ResetAll, &ctx);
        update(&mut state, Message::Search("thermal".into()), &ctx);
        assert_eq!(library_rows(&state).len(), 1);
        update(&mut state, Message::ResetAll, &ctx);
        update(&mut state, Message::NewTemplate, &ctx);
        update(&mut state, Message::NewName("Std invoice".into()), &ctx);
        update(&mut state, Message::NewDoc("Invoice".into()), &ctx);
        update(&mut state, Message::NewFrom("Standard invoice · Invoice".into()), &ctx);
        update(&mut state, Message::CreateTemplate, &ctx);
        assert_eq!(state.sub, BUILDER);
        assert_eq!(state.templates.len(), 11);
        update(&mut state, Message::Sub(LIBRARY), &ctx);
        let id = state.templates.iter().find(|t| t.name == "Std invoice").and_then(|t| t.id).unwrap();
        update(&mut state, Message::RowSelected(id, true), &ctx);
        update(&mut state, Message::DuplicateSelected, &ctx);
        assert_eq!(state.templates.len(), 12);
        let quote = state.templates.iter().find(|t| t.doc == "Quotation").and_then(|t| t.id).unwrap();
        state.selected = HashSet::from([quote]);
        update(&mut state, Message::AskDelete, &ctx);
        update(&mut state, Message::ConfirmDelete, &ctx);
        assert!(state.error.as_deref().is_some_and(|e| e.contains("Keep at least one template")));
        update(&mut state, Message::ExportCsv, &ctx);
        assert!(state.message.is_some());
        let _ = std::fs::remove_dir_all(&ctx.export_dir);
    }
}
