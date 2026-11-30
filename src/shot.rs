//! Screenshot mode (`--features screenshot`, MB_SHOT=<dir>); see docs/debugging.md. Drives the real app through
//! a list of jobs, capturing each with `iced::window::screenshot`.
//! Jobs file: MB_JOBS=<file> with lines `name|theme|layout|WxH|collapsed|route[|msg]`.
use super::*;
use iced::{window, Task};
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub enum Outer {
    App(Message),
    Window(Option<window::Id>),
    Frame,
    Captured(window::Screenshot),
}

struct Job {
    name: String,
    dark: bool,
    layout: appearance::Layout,
    size: (f32, f32),
    collapsed: bool,
    route: String,
    extra: Vec<String>,
}

struct Plan {
    dir: PathBuf,
    jobs: Vec<Job>,
    idx: usize,
    frames: u32,
    capturing: bool,
    id: Option<window::Id>,
}

static PLAN: Mutex<Option<Plan>> = Mutex::new(None);

fn routes() -> Vec<(String, Route)> {
    let mut out: Vec<(String, Route)> = NAV_GROUPS
        .iter()
        .flat_map(|(_, items)| items.iter().map(|(r, l, _)| (l.to_string(), *r)))
        .collect();
    out.push(("Settings".into(), Route::Settings));
    out
}

fn load_jobs(dir: PathBuf) -> Plan {
    let text = std::fs::read_to_string(std::env::var("MB_JOBS").expect("MB_JOBS")).expect("jobs file");
    let jobs = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let p: Vec<&str> = l.split('|').collect();
            let (w, h) = p[3].split_once('x').unwrap();
            Job {
                name: p[0].into(),
                dark: p[1] == "dark",
                layout: appearance::Layout::parse(p[2]).unwrap_or_default(),
                size: (w.parse().unwrap(), h.parse().unwrap()),
                collapsed: p[4] == "1",
                route: p[5].into(),
                extra: p[6..].iter().map(|s| s.to_string()).collect(),
            }
        })
        .collect();
    Plan { dir, jobs, idx: 0, frames: 0, capturing: false, id: None }
}

fn apply(app: &mut MemonBooks, job: &Job) {
    appearance::set(appearance::Appearance { layout: job.layout, ..Default::default() });
    app.theme = if job.dark { Theme::Dark } else { Theme::Light };
    app.sidebar_collapsed = job.collapsed;
    app.window_width = job.size.0;
    let route = routes().into_iter().find(|(l, _)| *l == job.route).map(|(_, r)| r);
    if let Some(route) = route {
        app.update(Message::Navigate(route));
    }
    for extra in &job.extra {
        script(app, extra);
    }
}

/// `msg` forms: `setup:N`, `settings:N`, `hrg:G:P`, `report:G:R`, `whtab:N`.
fn script(app: &mut MemonBooks, s: &str) {
    let n = |i: usize| -> usize { s.split(':').nth(i).and_then(|x| x.parse().ok()).unwrap_or(0) };
    match s.split(':').next().unwrap_or("") {
        "setup" => app.update(Message::SetupTab(n(1))),
        "setupx" => {
            use memonbooks::frontend::views::setup::setup_lists_view as sv;
            if let Some(id) = app.setup_first() {
                let m = match s.split(':').nth(1).unwrap_or("") {
                    "open" => Some(sv::Message::Open(id)),
                    "edit" => Some(sv::Message::OpenForm(Some(id))),
                    "add" => Some(sv::Message::OpenForm(None)),
                    "preview" => Some(sv::Message::OpenPreview(id)),
                    "columns" => Some(sv::Message::ToggleColumns),
                    _ => None,
                };
                if let Some(m) = m {
                    app.update(Message::Setup(m));
                }
            }
        }
        "admin" => app.can_manage_users = true,
        "possettings" => app.update(Message::Pos(memonbooks::frontend::views::pos::pos_view::Message::ToggleSettings)),
        // `co:N`: work in company N (the app opens the first company by name, which holds no demo data) and reload the page.
        "co" => {
            app.ctx.company_id = n(1) as i64;
            let route = app.route;
            app.update(Message::Navigate(route));
        }
        "settings" => app.update(Message::SettingsTab(n(1))),
        "hrg" => {
            app.update(Message::HrAdmin(hr_admin_view::Message::Group(n(1))));
            app.update(Message::HrAdmin(hr_admin_view::Message::Page(n(2))));
        }
        "hrx" => {
            use hr_admin_view::Message as H;
            let m = match s.split(':').nth(1).unwrap_or("") {
                "att" => Some(H::AttOpen("Ayesha Khan".into())),
                "attadd" => Some(H::AttAdd(None)),
                "nfsave" => Some(H::NfSave),
                "nfdept" => Some(H::NfDept("Sales".into())),
                _ => None,
            };
            if let Some(m) = m {
                app.update(Message::HrAdmin(m));
            }
        }
        "asearch" => app.update(Message::Search(memonbooks::frontend::views::search::advanced_search_view::Message::Search)),
        "report" => {
            app.update(Message::ReportSelect(n(1), n(2)));
        }
        "whtab" => app.update(Message::Warehouses(memonbooks::frontend::views::inventory::warehouses_view::Message::Tab(n(1)))),
        "wh" => {
            use memonbooks::frontend::views::inventory::warehouses_view as wv;
            if let Some(id) = app.warehouses_first() {
                let m = match s.split(':').nth(1).unwrap_or("") {
                    "open" => Some(wv::Message::Open(id)),
                    "edit" => Some(wv::Message::OpenForm(Some(id))),
                    "preview" => Some(wv::Message::OpenPreview(id)),
                    "rack" => Some(wv::Message::ToggleRackForm),
                    "seg" => Some(wv::Message::Segment(n(2))),
                    "expand" => Some(wv::Message::Toggle(id)),
                    _ => None,
                };
                if let Some(m) = m {
                    app.update(Message::Warehouses(m));
                }
            }
        }
        "lst" => {
            use memonbooks::frontend::views::inventory::lists_view as lv;
            if let Some(id) = app.lists_first() {
                let m = match s.split(':').nth(1).unwrap_or("") {
                    "open" => Some(lv::Message::Open(id)),
                    "edit" => Some(lv::Message::OpenForm(Some(id))),
                    "add" => Some(lv::Message::OpenForm(None)),
                    "preview" => Some(lv::Message::OpenPreview(id)),
                    "pick" => Some(lv::Message::Pick(id)),
                    _ => None,
                };
                if let Some(m) = m {
                    app.update(Message::Lists(m));
                }
            }
        }
        "itm" => {
            use memonbooks::frontend::views::inventory::items_view as iv;
            if let Some(id) = app.items_first() {
                let m = match s.split(':').nth(1).unwrap_or("") {
                    "open" => Some(iv::Message::Open(id)),
                    "tab" => {
                        app.update(Message::Items(iv::Message::Open(id)));
                        Some(iv::Message::DrawerTab(1))
                    }
                    "edit" => Some(iv::Message::OpenForm(Some(id))),
                    "add" => Some(iv::Message::OpenForm(None)),
                    "preview" => Some(iv::Message::OpenPreview(id)),
                    "cols" => Some(iv::Message::ToggleColumns),
                    _ => None,
                };
                if let Some(m) = m {
                    app.update(Message::Items(m));
                }
            }
        }
        "doc" => {
            use memonbooks::frontend::views::workflows::workflow_view as dv;
            let send = |app: &mut MemonBooks, m: dv::Message| app.update(Message::Workflow(m));
            match s.split(':').nth(1).unwrap_or("") {
                "open" => send(app, dv::Message::Open(n(2))),
                "tab" => {
                    send(app, dv::Message::Open(n(2)));
                    send(app, dv::Message::DrawerTab(1));
                }
                "edit" => send(app, dv::Message::Edit(n(2))),
                "new" => send(app, dv::Message::New),
                "datepick" => {
                    send(app, dv::Message::New);
                    send(app, dv::Message::DatePicker("Date".into()));
                }
                "preview" => send(app, dv::Message::OpenPreview(n(2))),
                "ptab" => {
                    send(app, dv::Message::OpenPreview(n(2)));
                    send(app, dv::Message::PreviewTab(n(3)));
                }
                "tpl" => send(app, dv::Message::OpenTemplates),
                "entries" => send(app, dv::Message::PreviewEntries),
                "emp" => send(app, dv::Message::OpenEmpForm),
                "profile" => {
                    send(app, dv::Message::Edit(n(2)));
                    send(app, dv::Message::ProfileTab(n(3)));
                }
                "incr" => {
                    send(app, dv::Message::Edit(n(2)));
                    send(app, dv::Message::ProfileTab(3));
                    send(app, dv::Message::OpenIncrement);
                }
                "savetpl" => send(app, dv::Message::OpenSaveTemplate),
                "cols" => send(app, dv::Message::ToggleColumns),
                _ => {}
            }
        }
        "dashentry" => {
            let id = app.dashboard_first_entry();
            if let Some(id) = id {
                app.update(Message::Dashboard(memonbooks::frontend::views::dashboard::dashboard_view::Message::OpenEntry(id)));
            }
        }
        // The entry dialog itself (the real click opens the document's drawer when a document made the entry).
        "dashdlg" => app.dashboard.open = app.dashboard_first_entry(),
        "cust" => {
            use memonbooks::frontend::views::accounting::maintain::{customers_view as cv, maintain_view as mv};
            let send = |app: &mut MemonBooks, m: cv::Message| app.update(Message::Maintain(mv::Message::Customers(m)));
            let id = app.maintain_first_customer();
            if let Some(id) = id {
                match s.split(':').nth(1).unwrap_or("") {
                    "open" => send(app, cv::Message::Open(id)),
                    "tab" => {
                        send(app, cv::Message::Open(id));
                        send(app, cv::Message::NextDrawerTab);
                    }
                    "edit" => send(app, cv::Message::OpenForm(Some(id))),
                    "preview" => send(app, cv::Message::OpenPreview(id)),
                    "ptab" => {
                        send(app, cv::Message::OpenPreview(id));
                        send(app, cv::Message::PreviewTab(n(2)));
                    }
                    _ => {}
                }
            }
            if s.split(':').nth(1) == Some("add") {
                send(app, cv::Message::OpenForm(None));
            }
        }
        "coa" => {
            use memonbooks::frontend::views::accounting::maintain::{chart_of_accounts_view as cv, maintain_view as mv};
            let send = |app: &mut MemonBooks, m: cv::Message| app.update(Message::Maintain(mv::Message::ChartOfAccounts(m)));
            if let Some(id) = app.maintain_first_coa() {
                match s.split(':').nth(1).unwrap_or("") {
                    "open" => send(app, cv::Message::Open(id)),
                    "edit" => send(app, cv::Message::OpenForm(Some(id))),
                    "preview" => send(app, cv::Message::OpenPreview(id)),
                    _ => {}
                }
            }
        }
        "bank" => {
            use memonbooks::frontend::views::accounting::maintain::{bank_accounts_view as bv, maintain_view as mv};
            let send = |app: &mut MemonBooks, m: bv::Message| app.update(Message::Maintain(mv::Message::BankAccounts(m)));
            if let Some(id) = app.maintain_first_bank() {
                match s.split(':').nth(1).unwrap_or("") {
                    "open" => send(app, bv::Message::Open(id)),
                    "edit" => send(app, bv::Message::OpenForm(Some(id))),
                    "preview" => send(app, bv::Message::OpenPreview(id)),
                    _ => {}
                }
            }
        }
        "vend" => {
            use memonbooks::frontend::views::accounting::maintain::{maintain_view as mv, vendors_view as vv};
            let send = |app: &mut MemonBooks, m: vv::Message| app.update(Message::Maintain(mv::Message::Vendors(m)));
            if let Some(id) = app.maintain_first_vendor() {
                match s.split(':').nth(1).unwrap_or("") {
                    "open" => send(app, vv::Message::Open(id)),
                    "edit" => send(app, vv::Message::OpenForm(Some(id))),
                    "preview" => send(app, vv::Message::OpenPreview(id)),
                    _ => {}
                }
            }
        }
        "comp" => {
            use memonbooks::frontend::views::settings::companies_view as cv;
            let id = app.ctx.company_id;
            match s.split(':').nth(1).unwrap_or("") {
                "open" => app.update(Message::Companies(cv::Message::Open(id))),
                "edit" => app.update(Message::Companies(cv::Message::Edit(id))),
                "add" => app.update(Message::Companies(cv::Message::Add)),
                _ => {}
            }
        }
        "hradd" => app.update(Message::HrAdmin(hr_admin_view::Message::List(
            memonbooks::frontend::views::setup::master_list_view::Message::Add,
        ))),
        "hredit" => app.update(Message::HrAdmin(hr_admin_view::Message::List(
            memonbooks::frontend::views::setup::master_list_view::Message::Edit(0),
        ))),
        "sysadd" => app.update(Message::SystemSettings(
            memonbooks::frontend::views::settings::system_settings_view::Message::List(
                memonbooks::frontend::views::setup::master_list_view::Message::Add,
            ),
        )),
        "tpllogo" => app.update(Message::SystemSettings(
            memonbooks::frontend::views::settings::system_settings_view::Message::Templates(
                memonbooks::frontend::views::settings::templates_view::Message::LogoFile(s.split_once(':').map(|x| x.1).unwrap_or("").into()),
            ),
        )),
        "tplsub" => app.update(Message::SystemSettings(
            memonbooks::frontend::views::settings::system_settings_view::Message::Templates(
                memonbooks::frontend::views::settings::templates_view::Message::Sub(n(1)),
            ),
        )),
        "disc" => app.update(Message::SystemSettings(
            memonbooks::frontend::views::settings::system_settings_view::Message::AddDisclosure,
        )),
        "syssave" => app.update(Message::SystemSettings(
            memonbooks::frontend::views::settings::system_settings_view::Message::SaveGroup(0),
        )),
        "usr" => {
            use memonbooks::frontend::views::settings::users_view as uv;
            let m = match s.split(':').nth(1).unwrap_or("") {
                "add" => Some(uv::Message::AddUser),
                "guide" => Some(uv::Message::ToggleGuide),
                _ => None,
            };
            if let Some(m) = m {
                app.update(Message::Users(m));
            }
        }
        "confirm" => app.update(Message::Workflow(
            memonbooks::frontend::views::workflows::workflow_view::Message::Delete(0),
        )),
        "dlg" => match s.split(':').nth(1).unwrap_or("") {
            "logout" => app.update(Message::Logout),
            "unpost" => app.update(Message::Workflow(memonbooks::frontend::views::workflows::workflow_view::Message::Unpost)),
            "reverse" => app.update(Message::Workflow(memonbooks::frontend::views::workflows::workflow_view::Message::Reverse)),
            _ => {}
        },
        "toast" => app.toast = Some((s.split_once(':').map(|x| x.1).unwrap_or("Saved").to_string(), std::time::Instant::now())),
        "palette" => app.update(Message::OpenPalette),
        "notif" => app.update(Message::ToggleNotifications),
        "user" => app.update(Message::ToggleUserMenu),
        "mobilenav" => app.update(Message::ToggleMobileNav),
        _ => {}
    }
}

fn start(app: &mut MemonBooks) -> Task<Outer> {
    let mut guard = PLAN.lock().unwrap();
    let plan = guard.as_mut().unwrap();
    let job = &plan.jobs[plan.idx];
    apply(app, job);
    plan.frames = 0;
    plan.capturing = false;
    match plan.id {
        Some(id) => window::resize(id, iced::Size::new(job.size.0, job.size.1)),
        None => Task::none(),
    }
}

fn update(app: &mut MemonBooks, msg: Outer) -> Task<Outer> {
    match msg {
        Outer::App(m) => {
            app.update(m);
            Task::none()
        }
        Outer::Window(id) => {
            PLAN.lock().unwrap().as_mut().unwrap().id = id;
            start(app)
        }
        Outer::Frame => {
            let mut guard = PLAN.lock().unwrap();
            let Some(plan) = guard.as_mut() else { return Task::none() };
            plan.frames += 1;
            if plan.frames == 3 {
                if let Some(id) = plan.id {
                    let job = &plan.jobs[plan.idx];
                    return window::resize(id, iced::Size::new(job.size.0, job.size.1));
                }
            }
            if plan.frames >= 14 && !plan.capturing {
                plan.capturing = true;
                if let Some(id) = plan.id {
                    return window::screenshot(id).map(Outer::Captured);
                }
            }
            Task::none()
        }
        Outer::Captured(shot) => {
            let next = {
                let mut guard = PLAN.lock().unwrap();
                let plan = guard.as_mut().unwrap();
                let name = plan.jobs[plan.idx].name.clone();
                let path = plan.dir.join(format!("{name}.png"));
                let file = std::fs::File::create(&path).unwrap();
                let mut enc = png::Encoder::new(std::io::BufWriter::new(file), shot.size.width, shot.size.height);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header().unwrap().write_image_data(&shot.bytes).unwrap();
                plan.idx += 1;
                plan.idx < plan.jobs.len()
            };
            if next {
                start(app)
            } else {
                iced::exit()
            }
        }
    }
}

fn view(s: &MemonBooks) -> Element<'_, Outer> {
    s.view().map(Outer::App)
}

pub fn run(app: MemonBooks) -> iced::Result {
    let dir = PathBuf::from(std::env::var("MB_SHOT").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    *PLAN.lock().unwrap() = Some(load_jobs(dir));
    let first = PLAN.lock().unwrap().as_ref().unwrap().jobs[0].size;
    let cell = std::cell::RefCell::new(Some(app));
    let app_fonts = iced::application("shot", update, view);
    fonts::EMBEDDED
        .into_iter()
        .fold(app_fonts, |a, b| a.font(b))
        .default_font(fonts::DEFAULT)
        .theme(|s: &MemonBooks| s.theme.iced())
        .subscription(|s: &MemonBooks| {
            iced::Subscription::batch([
                s.subscription().map(Outer::App),
                iced::window::frames().map(|_| Outer::Frame),
            ])
        })
        .window(iced::window::Settings {
            size: iced::Size::new(first.0, first.1),
            resizable: true,
            ..Default::default()
        })
        .run_with(move || {
            (
                cell.borrow_mut().take().unwrap(),
                window::get_oldest().map(Outer::Window),
            )
        })
}
