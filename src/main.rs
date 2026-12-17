// Rustcrosoft Store: a tiny, fast app store for Windows.
// A native window drawn on the CPU (no GPU driver to load), on top of winget.
#![windows_subsystem = "windows"]

mod catalog;
mod icons;
mod jobs;
mod shots;
mod store;
mod sys;
mod term;
mod update;
mod web;
mod winget;

use catalog::{CatalogApp, Category, CATALOG, FEATURED};
use egui::text::{LayoutJob, TextWrapping};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Margin, Pos2, Rect, Sense,
    Stroke, StrokeKind, TextFormat, Ui,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use sys::icon;
use jobs::{Job, Outcome, Stage};
use winget::{Package, Verb};

const CARD_W: f32 = 170.0;
const CARD_H: f32 = 196.0;
const GAP: f32 = 12.0;
const ROW_H: f32 = 64.0;

// ---------- theme ----------

/// Colors in the style of Windows 11 apps, with the user's own accent color.
#[derive(Clone, Copy)]
pub struct T {
    window: Color32,
    layer: Color32,
    card: Color32,
    card_hover: Color32,
    stroke: Color32,
    divider: Color32,
    text: Color32,
    weak: Color32,
    faint: Color32,
    accent: Color32,
    on_accent: Color32,
    link: Color32,
}

fn theme(light: bool) -> T {
    let (accent, on_accent, link) = sys::accent(light);
    if light {
        T {
            window: Color32::from_rgb(243, 243, 243),
            layer: Color32::from_rgb(249, 249, 249),
            card: Color32::from_rgb(255, 255, 255),
            card_hover: Color32::from_rgb(246, 246, 246),
            stroke: Color32::from_rgb(229, 229, 229),
            divider: Color32::from_rgb(234, 234, 234),
            text: Color32::from_rgb(27, 27, 27),
            weak: Color32::from_rgb(96, 96, 96),
            faint: Color32::from_rgb(140, 140, 140),
            accent,
            on_accent,
            link,
        }
    } else {
        T {
            window: Color32::from_rgb(32, 32, 32),
            layer: Color32::from_rgb(39, 39, 39),
            card: Color32::from_rgb(45, 45, 45),
            card_hover: Color32::from_rgb(52, 52, 52),
            stroke: Color32::from_rgb(56, 56, 56),
            divider: Color32::from_rgb(50, 50, 50),
            text: Color32::from_rgb(255, 255, 255),
            weak: Color32::from_rgb(206, 206, 206),
            faint: Color32::from_rgb(150, 150, 150),
            accent,
            on_accent,
            link,
        }
    }
}

fn apply_theme(ctx: &egui::Context, light: bool) {
    let t = theme(light);
    let which = if light { egui::Theme::Light } else { egui::Theme::Dark };
    let mut v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = t.window;
    v.window_fill = t.card;
    v.window_stroke = Stroke::new(1.0_f32, t.stroke);
    v.extreme_bg_color = t.card;
    v.faint_bg_color = t.card_hover;
    v.selection.bg_fill = t.link.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0_f32, t.link);
    v.hyperlink_color = t.link;
    v.window_corner_radius = CornerRadius::same(8);
    v.override_text_color = None;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(5);
        w.expansion = 0.0;
    }
    v.widgets.inactive.weak_bg_fill = t.card;
    v.widgets.inactive.bg_fill = t.card;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.stroke);
    v.widgets.hovered.weak_bg_fill = t.card_hover;
    v.widgets.hovered.bg_fill = t.card_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, t.stroke);
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, t.link);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.divider);
    ctx.set_theme(which);
    ctx.set_visuals_of(which, v);
    ctx.style_mut_of(which, |s| {
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(12.0, 5.0);
        s.spacing.interact_size.y = 32.0;
    });
}

fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(sys::SEMIBOLD.into()))
}

fn reg(size: f32) -> FontId {
    FontId::proportional(size)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn tile_color(id: &str) -> Color32 {
    const COLORS: [Color32; 8] = [
        Color32::from_rgb(0, 120, 212),
        Color32::from_rgb(135, 100, 184),
        Color32::from_rgb(0, 140, 170),
        Color32::from_rgb(196, 49, 75),
        Color32::from_rgb(16, 124, 16),
        Color32::from_rgb(78, 82, 206),
        Color32::from_rgb(194, 57, 179),
        Color32::from_rgb(202, 80, 16),
    ];
    let h = id.to_lowercase().bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    COLORS[(h % COLORS.len() as u32) as usize]
}

/// A rounded colored square with the app's first letter. Stands in for app logos,
/// which winget does not provide.
fn tile(ui: &Ui, rect: Rect, name: &str, id: &str) {
    let r = (rect.width() * 0.22) as u8;
    let c = tile_color(id);
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(r), c);
    let letter = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".into());
    p.text(rect.center(), Align2::CENTER_CENTER, letter, semi(rect.height() * 0.44), Color32::WHITE);
}

/// Paints text cut to `rows` lines with "…"; returns its height.
fn text_at(ui: &Ui, pos: Pos2, text: &str, font: FontId, color: Color32, max_w: f32, rows: usize) -> f32 {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
    job.wrap = TextWrapping {
        max_width: max_w,
        max_rows: rows,
        break_anywhere: rows == 1,
        overflow_character: Some('…'),
    };
    let g = ui.painter().layout_job(job);
    let h = g.size().y;
    ui.painter().galley(pos, g, color);
    h
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Accent,
    Standard,
    Disabled,
}

/// A button painted at a fixed spot. It does not take part in layout, so it can sit
/// on top of cards and rows without pushing anything around.
fn btn(ui: &Ui, rect: Rect, salt: impl std::hash::Hash, label: &str, kind: Kind, t: &T) -> bool {
    let sense = if kind == Kind::Disabled { Sense::hover() } else { Sense::click() };
    let r = ui.interact(rect, ui.id().with(("btn", salt)), sense);
    let down = r.is_pointer_button_down_on();
    let (fill, stroke, color, font) = match kind {
        Kind::Accent => {
            let f = if down {
                mix(t.accent, t.layer, 0.25)
            } else if r.hovered() {
                mix(t.accent, t.layer, 0.12)
            } else {
                t.accent
            };
            (f, Stroke::NONE, t.on_accent, semi(13.5))
        }
        Kind::Standard => {
            let f = if down { t.layer } else if r.hovered() { t.card_hover } else { t.card };
            (f, Stroke::new(1.0_f32, t.stroke), if down { t.weak } else { t.text }, reg(13.5))
        }
        Kind::Disabled => (t.card, Stroke::new(1.0_f32, t.divider), t.faint, reg(13.5)),
    };
    let p = ui.painter();
    p.rect(rect, CornerRadius::same(5), fill, stroke, StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, label, font, color);
    if kind != Kind::Disabled {
        r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    } else {
        false
    }
}

fn spinner_at(ui: &Ui, center: Pos2, size: f32, color: Color32) {
    egui::Spinner::new()
        .size(size)
        .color(color)
        .paint_at(ui, Rect::from_center_size(center, vec2(size, size)));
}

// ---------- state ----------

#[derive(Clone, Debug, PartialEq)]
pub struct AppRef {
    id: String,
    name: String,
    publisher: String,
    source: String,
}

impl AppRef {
    fn from_catalog(a: &CatalogApp) -> Self {
        Self { id: a.id.into(), name: a.name.into(), publisher: a.publisher.into(), source: "winget".into() }
    }
    fn from_package(p: &Package) -> Self {
        let publisher = catalog::find(&p.id).map(|a| a.publisher.to_string()).unwrap_or_default();
        Self { id: p.id.clone(), name: p.name.clone(), publisher, source: p.source.clone() }
    }
    fn package(&self) -> Package {
        Package { id: self.id.clone(), name: self.name.clone(), source: self.source.clone(), ..Default::default() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Home,
    Apps,
    Library,
    Updates,
    Search,
    Detail(AppRef),
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
enum BtnState {
    Install,
    Update,
    Installed,
    Busy(Verb),
}

enum Msg {
    Search { gen: u64, store: bool, result: Result<Vec<Package>, String> },
    Installed(Result<Vec<Package>, String>),
    Updates(Result<Vec<Package>, String>),
    Details { id: String, result: Result<Vec<(String, String)>, String> },
    ActionDone { id: String, name: String, verb: Verb, outcome: Outcome },
    /// The full catalog; `more` is true when a fresher copy is still on its way.
    All { result: Result<winget::Catalog, String>, more: bool },
    /// Microsoft Store apps found so far; done once every search has finished.
    Store { list: Vec<Package>, done: bool },
    /// An icon fetched by a worker (None: the app has no usable icon).
    Icon { id: String, img: Option<egui::ColorImage> },
    /// Whether a newer Rustcrosoft Store is out.
    SelfCheck(Result<Option<update::Release>, String>),
    /// The new setup failed to download or start.
    SelfUpdateFailed(String),
}

/// The state of Rustcrosoft Store's own update button.
#[derive(Clone, PartialEq)]
enum SelfUpdate {
    Checking,
    UpToDate,
    Available(update::Release),
    Installing,
}

/// Icons waiting to be fetched, and those being fetched now. Shared with the workers.
#[derive(Default)]
struct IconJobs {
    queue: Vec<String>,
    working: HashSet<String>,
    /// Not on disk: these have to be downloaded.
    missing: HashSet<String>,
}

enum Action {
    Go(Page),
    Open(AppRef),
    Back,
    Run(Verb, Package),
    AskUninstall(Package),
    UpdateAll,
    /// Pause or resume a download, by app id.
    Pause(String),
    Cancel(String),
    RefreshInstalled,
    RefreshUpdates,
    /// Light, dark, or (None) whatever Windows uses.
    SetTheme(Option<bool>),
    CheckSelf,
    ClearLogos,
    SetCategory(Option<Category>),
    StoreTab,
    Featured(usize),
    UpdateSelf,
}

pub struct App {
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,

    pub page: Page,
    history: Vec<Page>,
    pub light: bool,
    /// The theme picked in Settings (None: same as Windows).
    theme_choice: Option<bool>,
    t: T,

    pub query: String,
    search_due: Option<Instant>,
    searched_for: String,
    search_gen: u64,
    pub search_pending: u8,
    results: Vec<Package>,
    store_results: Vec<Package>,
    search_error: Option<String>,

    installed: Vec<Package>,
    installed_ids: HashSet<String>,
    updates: Vec<Package>,
    update_ids: HashSet<String>,
    pub loading_installed: bool,
    pub loading_updates: bool,

    details: HashMap<String, Result<Vec<(String, String)>, String>>,
    details_loading: HashSet<String>,

    /// Installs, updates and uninstalls going on now, by lowercase app id.
    busy: HashMap<String, Arc<Job>>,
    status: String,
    status_ok: bool,
    status_at: Option<Instant>,
    confirm_uninstall: Option<Package>,

    filter: String,
    pub category: Option<Category>,
    featured: usize,

    /// Every app in the winget catalog, for browsing and instant search.
    all: winget::Catalog,
    /// The "All apps" filter text and the apps it matches.
    all_shown: std::cell::RefCell<(String, Vec<u32>)>,
    pub all_loading: bool,
    all_filter: String,
    /// Indexes into ll of real apps (no runtimes, drivers, SDKs...), for browsing.
    browse: Vec<u32>,
    /// Microsoft Store apps, gathered by searching (the Store can't be listed in full).
    store: Vec<Package>,
    pub store_loading: bool,
    /// The Apps page shows the Microsoft Store list (the default).
    pub store_tab: bool,
    /// Decoded icon textures, made the first time each icon is shown.
    /// Loaded icons (None: the app has none), and the frame each was last drawn in.
    icon_cache: std::cell::RefCell<HashMap<String, (Option<egui::TextureHandle>, u64)>>,
    /// Icons shown this frame that aren't loaded yet; handed to the workers after drawing.
    icon_want: std::cell::RefCell<Vec<String>>,
    icon_jobs: Arc<(Mutex<IconJobs>, std::sync::Condvar)>,

    self_update: SelfUpdate,
    self_progress: Arc<Mutex<f32>>,
    self_checked: Instant,
    self_check_failed: bool,

    /// Distance the page still has to glide, and when it last moved.
    scroll_left: f32,
    scroll_at: Option<Instant>,

    was_focused: bool,
    trim_due: Option<Instant>,
}

impl App {
    pub fn new(ctx: egui::Context) -> Self {
        sys::install_fonts(&ctx);
        let theme_choice = load_theme();
        let light = theme_choice.unwrap_or_else(sys::windows_prefers_light);
        apply_theme(&ctx, light);

        let (tx, rx) = channel();
        jobs::clean_leftovers();
        icons::clean_old();
        // Show what we knew last time immediately, then refresh in the background.
        let (installed, updates) = winget::load_cache();
        let featured = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() / 60)
            .unwrap_or(0) as usize)
            % FEATURED.len();

        let mut app = Self {
            ctx,
            tx,
            rx,
            page: Page::Home,
            history: Vec::new(),
            light,
            theme_choice,
            self_check_failed: false,
            t: theme(light),
            query: String::new(),
            search_due: None,
            searched_for: String::new(),
            search_gen: 0,
            search_pending: 0,
            results: Vec::new(),
            store_results: Vec::new(),
            search_error: None,
            installed: Vec::new(),
            installed_ids: HashSet::new(),
            updates: Vec::new(),
            update_ids: HashSet::new(),
            loading_installed: false,
            loading_updates: false,
            details: HashMap::new(),
            details_loading: HashSet::new(),
            busy: HashMap::new(),
            status: String::new(),
            status_ok: true,
            status_at: None,
            confirm_uninstall: None,
            filter: String::new(),
            category: None,
            featured,
            all: Default::default(),
            all_shown: Default::default(),
            all_loading: false,
            all_filter: String::new(),
            browse: Vec::new(),
            store: Vec::new(),
            store_loading: false,
            store_tab: true,
            icon_cache: Default::default(),
            icon_want: Default::default(),
            icon_jobs: Default::default(),
            self_update: SelfUpdate::UpToDate,
            self_progress: Default::default(),
            self_checked: Instant::now(),
            scroll_left: 0.0,
            scroll_at: None,
            was_focused: true,
            trim_due: None,
        };
        app.set_installed(installed);
        app.set_updates(updates);
        app.refresh_installed();
        app.refresh_updates();
        app.load_all();
        app.load_store();
        app.start_icon_workers();
        app.check_self_update();
        app
    }

    /// Three threads that fetch the icons of apps on screen, top to bottom.
    /// One thread loads saved icons from disk; two download the missing ones, a screenful
    /// at a time. Kept apart so a slow download never holds up a saved icon.
    fn start_icon_workers(&self) {
        for lane in 0..3 {
            let (shared, tx, ctx) = (self.icon_jobs.clone(), self.tx.clone(), self.ctx.clone());
            let disk = lane == 0;
            let work = move || loop {
                let (jobs, wake) = &*shared;
                let ids: Vec<String> = {
                    let mut j = jobs.lock().unwrap();
                    loop {
                        let IconJobs { queue, working, missing } = &mut *j;
                        let max = if disk { 1 } else { 12 };
                        let mut ids = Vec::new();
                        queue.retain(|id| {
                            let take = ids.len() < max && missing.contains(id) != disk;
                            if take {
                                ids.push(id.clone());
                            }
                            !take
                        });
                        if !ids.is_empty() {
                            working.extend(ids.iter().cloned());
                            break ids;
                        }
                        j = wake.wait(j).unwrap();
                    }
                };
                let send = |id: &str, img| {
                    let _ = tx.send(Msg::Icon { id: id.into(), img });
                    let mut j = jobs.lock().unwrap();
                    j.working.remove(id);
                    j.missing.remove(id);
                    drop(j);
                    ctx.request_repaint();
                };
                if !disk {
                    icons::fetch(&ids, &mut |id, img| send(id, img));
                    continue;
                }
                let id = &ids[0];
                if let Some(img) = icons::saved(id) {
                    send(id, img);
                } else {
                    let mut j = jobs.lock().unwrap();
                    j.working.remove(id);
                    j.missing.insert(id.clone());
                    j.queue.push(id.clone());
                    drop(j);
                    wake.notify_all();
                }
            };
            let _ = thread::Builder::new().stack_size(512 << 10).spawn(work);
        }
    }

    /// Asks for icons of apps that are about to scroll into view.
    fn load_ahead<'a>(&self, ids: impl Iterator<Item = &'a str>) {
        let cache = self.icon_cache.borrow();
        let new = |id: &&str| !cache.contains_key(&id.to_lowercase()) && icons::bytes_for(id).is_none();
        self.icon_want.borrow_mut().extend(ids.filter(new).map(String::from));
    }

    /// Hands the icons this frame wanted to the workers. Icons that scrolled away
    /// before their turn are dropped, so only what's on screen gets fetched.
    fn sync_icon_queue(&self) {
        let want = std::mem::take(&mut *self.icon_want.borrow_mut());
        let (jobs, wake) = &*self.icon_jobs;
        let mut j = jobs.lock().unwrap();
        let mut seen = HashSet::new();
        j.queue = want.into_iter().filter(|id| !j.working.contains(id) && seen.insert(id.clone())).collect();
        if !j.queue.is_empty() {
            wake.notify_all();
        }
    }

    pub fn icons_busy(&self) -> bool {
        let j = self.icon_jobs.0.lock().unwrap();
        !j.queue.is_empty() || !j.working.is_empty()
    }

    fn check_self_update(&mut self) {
        if update::repo().is_empty() || self.self_update == SelfUpdate::Installing {
            return;
        }
        self.self_checked = Instant::now();
        if !matches!(self.self_update, SelfUpdate::Available(_)) {
            self.self_update = SelfUpdate::Checking;
        }
        self.spawn(|| Msg::SelfCheck(update::check()));
    }

    /// Loads the full catalog: the saved copy first (instant), then a fresh one from
    /// winget if the saved one is more than a day old.
    fn load_all(&mut self) {
        self.all_loading = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let mut fresh = false;
            if let Some((list, is_fresh)) = winget::load_catalog_cache() {
                fresh = is_fresh;
                let _ = tx.send(Msg::All { result: Ok(list), more: !is_fresh });
                ctx.request_repaint();
            }
            if !fresh {
                let result = winget::list_all();
                if let Ok(list) = &result {
                    winget::save_catalog_cache(list);
                }
                let _ = tx.send(Msg::All { result, more: false });
                ctx.request_repaint();
            }
        });
    }

    /// Loads the Microsoft Store list: the saved copy first, then fresh searches if
    /// that copy is more than a week old (sent in batches, so the list fills in live).
    fn load_store(&mut self) {
        self.store_loading = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let mut fresh = false;
            if let Some((list, is_fresh)) = winget::load_store_cache() {
                fresh = is_fresh;
                let _ = tx.send(Msg::Store { list, done: is_fresh });
                ctx.request_repaint();
            }
            if !fresh {
                let found = Mutex::new(Vec::<Package>::new());
                winget::list_store(&|batch| {
                    found.lock().unwrap().extend(batch.iter().cloned());
                    let _ = tx.send(Msg::Store { list: batch, done: false });
                    ctx.request_repaint();
                });
                let mut all = found.into_inner().unwrap();
                let mut seen = HashSet::new();
                all.retain(|p| seen.insert(p.id.clone()));
                if all.len() >= 20 {
                    winget::save_store_cache(&all);
                }
                let _ = tx.send(Msg::Store { list: Vec::new(), done: true });
                ctx.request_repaint();
            }
        });
    }

    fn logo(&self, ui: &Ui, rect: Rect) {
        let tex = self
            .icon_cache
            .borrow_mut()
            .entry("__logo__".into())
            .or_insert_with(|| {
                let img = icons::decode(sys::LOGO_PNG);
                // u64::MAX: never counts as unused.
                (img.map(|img| ui.ctx().load_texture("logo", img, egui::TextureOptions::LINEAR)), u64::MAX)
            })
            .0
            .clone();
        if let Some(t) = tex {
            ui.painter().image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
    }

    /// Draws the app's icon: built in, or fetched (a letter tile until it arrives,
    /// and for apps that have no icon).
    fn icon(&self, ui: &Ui, rect: Rect, name: &str, id: &str) {
        let key = id.to_lowercase();
        let now = ui.ctx().cumulative_pass_nr();
        let known = self.icon_cache.borrow_mut().get_mut(&key).map(|v| {
            v.1 = now;
            v.0.clone()
        });
        let tex = match known {
            Some(t) => t,
            None => match icons::bytes_for(id).and_then(icons::decode) {
                Some(img) => {
                    let t = ui.ctx().load_texture(format!("icon-{key}"), img, egui::TextureOptions::LINEAR);
                    self.icon_cache.borrow_mut().insert(key, (Some(t.clone()), now));
                    Some(t)
                }
                None => {
                    if !id.is_empty() && !id.contains('\\') {
                        self.icon_want.borrow_mut().push(id.to_string());
                    }
                    None
                }
            },
        };
        match tex {
            Some(t) => {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().image(t.id(), rect, uv, Color32::WHITE);
            }
            None => tile(ui, rect, name, id),
        }
    }

    pub fn set_light(&mut self, light: bool) {
        self.light = light;
        self.t = theme(light);
        apply_theme(&self.ctx, light);
    }

    fn spawn(&self, job: impl FnOnce() -> Msg + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    fn refresh_installed(&mut self) {
        if !self.loading_installed {
            self.loading_installed = true;
            self.spawn(|| Msg::Installed(winget::list_installed()));
        }
    }

    fn refresh_updates(&mut self) {
        if !self.loading_updates {
            self.loading_updates = true;
            self.spawn(|| Msg::Updates(winget::list_updates()));
        }
    }

    fn set_installed(&mut self, mut list: Vec<Package>) {
        // winget can list the same app twice (e.g. once per architecture).
        let mut seen = HashSet::new();
        list.retain(|p| seen.insert((p.id.to_lowercase(), p.name.clone())));
        self.installed_ids = list.iter().map(|p| p.id.to_lowercase()).collect();
        self.installed = list;
    }

    fn set_updates(&mut self, list: Vec<Package>) {
        self.update_ids = list.iter().map(|p| p.id.to_lowercase()).collect();
        self.updates = list;
    }

    /// Called on every keystroke: filters the local catalog instantly, and schedules the
    /// slower Microsoft Store search for when typing pauses.
    fn on_query_changed(&mut self) {
        let q = self.query.trim().to_string();
        self.search_gen += 1; // results still on their way are now out of date
        self.search_pending = 0;
        self.store_results.clear();
        if q.chars().count() < 2 {
            self.search_due = None;
            if q.is_empty() && self.page == Page::Search {
                self.back();
            }
            return;
        }
        self.searched_for = q.clone();
        if !self.all.is_empty() {
            self.results = winget::search_local(&self.all, &q, 300);
        }
        if self.page != Page::Search {
            self.go(Page::Search);
        }
        self.search_due = Some(Instant::now() + Duration::from_millis(450));
        self.ctx.request_repaint_after(Duration::from_millis(460));
    }

    /// Runs the network part of a search (and a winget search if the catalog isn't loaded yet).
    pub fn search_now(&mut self) {
        let q = self.query.trim().to_string();
        self.search_due = None;
        if q.is_empty() {
            return;
        }
        self.search_gen += 1;
        self.searched_for = q.clone();
        self.store_results.clear();
        self.search_error = None;
        if self.page != Page::Search {
            self.go(Page::Search);
        }
        let gen = self.search_gen;
        if self.all.is_empty() {
            self.results.clear();
            self.search_pending = 2;
            let q1 = q.clone();
            self.spawn(move || Msg::Search { gen, store: false, result: winget::search(&q1, "winget") });
        } else {
            self.results = winget::search_local(&self.all, &q, 300);
            self.search_pending = 1;
        }
        // The Microsoft Store catalog can only be searched over the network.
        self.spawn(move || Msg::Search { gen, store: true, result: winget::search(&q, "msstore") });
    }

    pub fn go(&mut self, page: Page) {
        if page == self.page {
            return;
        }
        if let Page::Detail(a) = &page {
            self.load_details(a);
        }
        let old = std::mem::replace(&mut self.page, page);
        self.history.push(old);
        if self.history.len() > 30 {
            self.history.remove(0);
        }
    }

    pub fn details_loading_any(&self) -> bool {
        !self.details_loading.is_empty()
    }

    fn back(&mut self) {
        self.page = self.history.pop().unwrap_or(Page::Home);
    }

    fn load_details(&mut self, a: &AppRef) {
        let key = a.id.to_lowercase();
        if self.details.contains_key(&key) || !self.details_loading.insert(key) {
            return;
        }
        let (id, source) = (a.id.clone(), a.source.clone());
        self.spawn(move || Msg::Details { result: winget::details(&id, &source), id });
    }

    fn set_status(&mut self, text: String, ok: bool) {
        self.status = text;
        self.status_ok = ok;
        self.status_at = Some(Instant::now());
    }

    fn start(&mut self, verb: Verb, pkg: Package) {
        let key = pkg.id.to_lowercase();
        if self.busy.contains_key(&key) {
            return;
        }
        let job = Arc::new(Job::new(verb));
        self.busy.insert(key, job.clone());
        self.set_status(format!("{} {}…", verb.doing(), pkg.name), true);
        let ctx = self.ctx.clone();
        self.spawn(move || {
            let outcome = job.run(&pkg, &|| ctx.request_repaint());
            Msg::ActionDone { id: pkg.id, name: pkg.name, verb, outcome }
        });
    }

    /// Turns each notch of the mouse wheel into a short glide. Returns while the page
    /// still moves, so the next frame is asked for.
    fn smooth_scroll(&mut self, ctx: &egui::Context) {
        const NOTCH: f32 = 100.0;
        /// Seconds for the remaining distance to shrink to about a third.
        const GLIDE: f32 = 0.075;
        let now = Instant::now();
        let added: f32 = ctx.input(|i| {
            if i.modifiers.any() {
                return 0.0; // Ctrl zooms, Shift scrolls sideways: leave those to egui
            }
            i.events
                .iter()
                .map(|e| match e {
                    egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta, .. } => delta.y * NOTCH,
                    egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } => delta.y,
                    _ => 0.0,
                })
                .sum()
        });
        if added != 0.0 {
            // Turning the wheel the other way stops the glide at once.
            if added * self.scroll_left < 0.0 {
                self.scroll_left = 0.0;
            }
            self.scroll_left += added;
        }
        if self.scroll_left == 0.0 {
            self.scroll_at = None;
            return;
        }
        let dt = self.scroll_at.map_or(1.0 / 60.0, |at| (now - at).as_secs_f32().min(0.05));
        self.scroll_at = Some(now);
        let mut step = self.scroll_left * (1.0 - (-dt / GLIDE).exp());
        if self.scroll_left.abs() < 0.5 {
            step = self.scroll_left;
        }
        self.scroll_left -= step;
        ctx.input_mut(|i| i.smooth_scroll_delta = vec2(i.smooth_scroll_delta.x, step));
        ctx.request_repaint();
    }

    fn state_for(&self, id: &str) -> BtnState {
        let key = id.to_lowercase();
        if let Some(job) = self.busy.get(&key) {
            return BtnState::Busy(job.verb);
        }
        if self.update_ids.contains(&key) {
            BtnState::Update
        } else if self.installed_ids.contains(&key) {
            BtnState::Installed
        } else {
            BtnState::Install
        }
    }

    pub fn handle_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Search { gen, store, result } => {
                    if gen != self.search_gen {
                        continue; // an older search
                    }
                    self.search_pending = self.search_pending.saturating_sub(1);
                    match result {
                        Ok(r) if store => self.store_results = r,
                        Ok(r) => self.results = r,
                        Err(e) if !store => self.search_error = Some(e),
                        Err(_) => {}
                    }
                }
                Msg::Installed(r) => {
                    self.loading_installed = false;
                    match r {
                        Ok(list) => {
                            self.set_installed(list);
                            winget::save_cache(&self.installed, &self.updates);
                        }
                        Err(e) => self.set_status(e, false),
                    }
                    self.trim_soon();
                }
                Msg::Updates(r) => {
                    self.loading_updates = false;
                    match r {
                        Ok(list) => {
                            self.set_updates(list);
                            winget::save_cache(&self.installed, &self.updates);
                        }
                        Err(e) => self.set_status(e, false),
                    }
                    self.trim_soon();
                }
                Msg::All { result, more } => {
                    self.all_loading = more;
                    match result {
                        Ok(list) => {
                            self.all = list;
                            self.all_shown.take();
                            self.browse = (0..self.all.len() as u32)
                                .filter(|&i| {
                                    let e = self.all.get(i as usize);
                                    !winget::is_system(e.name, e.id)
                                })
                                .collect();
                            if self.page == Page::Search && !self.searched_for.is_empty() {
                                self.results = winget::search_local(&self.all, &self.searched_for, 300);
                            }
                        }
                        Err(e) if self.all.is_empty() => self.set_status(e, false),
                        Err(_) => {}
                    }
                    self.trim_soon();
                }
                Msg::Store { list, done } => {
                    // Merge, keeping each app once, sorted by name.
                    let mut ids: HashSet<String> = self.store.iter().map(|p| p.id.clone()).collect();
                    let before = self.store.len();
                    self.store.extend(list.into_iter().filter(|p| ids.insert(p.id.clone())));
                    if self.store.len() != before {
                        self.store.sort_by_key(|p| p.name.to_lowercase());
                    }
                    self.store_loading = !done;
                    if done {
                        self.trim_soon();
                    }
                }
                Msg::Icon { id, img } => {
                    let now = self.ctx.cumulative_pass_nr();
                    let mut cache = self.icon_cache.borrow_mut();
                    // Keep the icons seen last; others come back from disk in an instant.
                    if cache.len() >= 160 {
                        let mut seen: Vec<u64> = cache.values().map(|v| v.1).collect();
                        seen.sort_unstable();
                        let old = seen[seen.len() / 2].min(now.saturating_sub(3));
                        cache.retain(|_, v| v.1 > old);
                    }
                    let tex = img.map(|img| {
                        self.ctx.load_texture(format!("icon-{}", id.to_lowercase()), img, egui::TextureOptions::LINEAR)
                    });
                    cache.insert(id.to_lowercase(), (tex, now));
                }
                Msg::SelfCheck(r) => {
                    self.self_check_failed = r.is_err();
                    if self.self_update != SelfUpdate::Installing {
                        self.self_update = match r {
                            Ok(Some(rel)) => SelfUpdate::Available(rel),
                            _ => SelfUpdate::UpToDate,
                        };
                    }
                }
                Msg::SelfUpdateFailed(e) => {
                    self.set_status(format!("{}  {e}", icon::WARNING), false);
                    self.self_update = SelfUpdate::UpToDate;
                    self.check_self_update();
                }
                Msg::Details { id, result } => {
                    let key = id.to_lowercase();
                    self.details_loading.remove(&key);
                    self.details.insert(key, result);
                }
                Msg::ActionDone { id, name, verb, outcome } => {
                    let key = id.to_lowercase();
                    self.busy.remove(&key);
                    match outcome {
                        Outcome::Done => {
                            let word = match verb {
                                Verb::Install => {
                                    self.installed_ids.insert(key);
                                    "installed"
                                }
                                Verb::Uninstall => {
                                    self.installed_ids.remove(&key);
                                    self.update_ids.remove(&key);
                                    self.installed.retain(|p| !p.id.eq_ignore_ascii_case(&id));
                                    "removed"
                                }
                                Verb::Upgrade => {
                                    self.update_ids.remove(&key);
                                    "updated"
                                }
                            };
                            self.set_status(format!("{}  {name} {word}", icon::CHECK), true);
                        }
                        Outcome::Cancelled => self.set_status(format!("{name} cancelled"), true),
                        Outcome::Failed(text) => {
                            let t = if text.is_empty() { "Something went wrong.".into() } else { text };
                            self.set_status(format!("{}  {name}: {t}", icon::WARNING), false);
                        }
                    }
                    // With more still to do, the lists are read once at the end.
                    if self.busy.is_empty() {
                        self.refresh_installed();
                        self.refresh_updates();
                    }
                }
            }
        }
    }

    fn trim_soon(&mut self) {
        self.trim_due = Some(Instant::now() + Duration::from_millis(1500));
        self.ctx.request_repaint_after(Duration::from_millis(1600));
    }

    fn apply(&mut self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Go(p) => self.go(p),
                Action::Open(a) => self.go(Page::Detail(a)),
                Action::Back => self.back(),
                Action::Run(v, p) => self.start(v, p),
                Action::AskUninstall(p) => self.confirm_uninstall = Some(p),
                Action::UpdateAll => {
                    for p in self.updates.clone() {
                        if self.state_for(&p.id) == BtnState::Update {
                            self.start(Verb::Upgrade, p);
                        }
                    }
                }
                Action::Pause(id) => {
                    if let Some(job) = self.busy.get(&id.to_lowercase()) {
                        job.toggle_pause();
                    }
                }
                Action::Cancel(id) => {
                    if let Some(job) = self.busy.get(&id.to_lowercase()) {
                        job.cancel();
                    }
                }
                Action::RefreshInstalled => self.refresh_installed(),
                Action::RefreshUpdates => self.refresh_updates(),
                Action::SetTheme(choice) => {
                    self.theme_choice = choice;
                    save_theme(choice);
                    self.set_light(choice.unwrap_or_else(sys::windows_prefers_light));
                }
                Action::CheckSelf => self.check_self_update(),
                Action::ClearLogos => {
                    icons::clear_saved();
                    self.icon_cache.borrow_mut().clear();
                    self.set_status(format!("{}  Saved logos cleared", icon::CHECK), true);
                }
                Action::SetCategory(c) => {
                    self.category = c;
                    self.store_tab = false;
                }
                Action::StoreTab => {
                    self.category = None;
                    self.store_tab = true;
                }
                Action::Featured(i) => self.featured = i,
                Action::UpdateSelf => {
                    if let SelfUpdate::Available(rel) = self.self_update.clone() {
                        self.self_update = SelfUpdate::Installing;
                        self.set_status(format!("Downloading Rustcrosoft Store {}…", rel.version), true);
                        *self.self_progress.lock().unwrap() = 0.0;
                        let (prog, ctx) = (self.self_progress.clone(), self.ctx.clone());
                        self.spawn(move || match update::install(&rel, &|f| {
                            *prog.lock().unwrap() = f;
                            ctx.request_repaint();
                        }) {
                            // The setup is running; close so it can replace this exe.
                            Ok(()) => {
                                jobs::finish();
                                std::process::exit(0)
                            }
                            Err(e) => Msg::SelfUpdateFailed(e),
                        });
                    }
                }
            }
        }
    }

    // ---------- the whole window ----------

    pub fn draw(&mut self, ui: &mut Ui) {
        self.handle_messages();
        let ctx = ui.ctx().clone();
        self.smooth_scroll(&ctx);
        let now = Instant::now();

        // Search as you type, after a short pause.
        if let Some(due) = self.search_due {
            if now >= due {
                self.search_now();
            } else {
                ctx.request_repaint_after(due - now);
            }
        }
        // Status messages fade out after a while.
        if let Some(at) = self.status_at {
            let left = Duration::from_secs(8).saturating_sub(now - at);
            if left.is_zero() && self.busy.is_empty() {
                self.status.clear();
                self.status_at = None;
            } else if !left.is_zero() {
                ctx.request_repaint_after(left);
            }
        }

        // Give unused memory back to Windows when the window goes to the background.
        let focused = ctx.input(|i| i.focused);
        if self.was_focused && !focused {
            sys::trim_memory();
        }
        // Coming back to the app after a few hours: look for a new version again.
        if !self.was_focused && focused && self.self_checked.elapsed() > Duration::from_secs(3 * 3600) {
            self.check_self_update();
        }
        self.was_focused = focused;
        if self.trim_due.is_some_and(|t| now >= t) {
            self.trim_due = None;
            sys::trim_memory();
        }

        let mut actions = Vec::new();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && matches!(self.page, Page::Detail(_)) {
            actions.push(Action::Back);
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F)) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("search")));
        }

        let t = self.t;
        // Only the spot behind the content's rounded corner needs a background;
        // painting the whole window here would cost a full extra pass per frame.
        let corner = Rect::from_min_size(ui.max_rect().min + vec2(76.0, 56.0), vec2(12.0, 12.0));
        ui.painter().rect_filled(corner, CornerRadius::ZERO, t.window);

        egui::Panel::top("titlebar")
            .exact_size(56.0)
            .frame(egui::Frame::new().fill(t.window).inner_margin(Margin::symmetric(16, 0)))
            .show_inside(ui, |ui| self.title_bar(ui, &mut actions));

        egui::Panel::left("rail")
            .exact_size(76.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(t.window).inner_margin(Margin { left: 6, right: 6, top: 2, bottom: 10 }))
            .show_inside(ui, |ui| self.rail(ui, &mut actions));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(t.layer)
                    .stroke(Stroke::new(1.0_f32, t.divider))
                    .corner_radius(CornerRadius { nw: 8, ne: 0, sw: 0, se: 0 })
                    .inner_margin(Margin { left: 36, right: 22, top: 26, bottom: 0 }),
            )
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(page_key(&self.page))
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width() - 14.0);
                        match self.page.clone() {
                            Page::Home => self.home(ui, &mut actions),
                            Page::Apps => self.apps(ui, &mut actions),
                            Page::Library => self.library(ui, &mut actions),
                            Page::Updates => self.updates_page(ui, &mut actions),
                            Page::Search => self.search_page(ui, &mut actions),
                            Page::Detail(a) => self.detail(ui, &a, &mut actions),
                            Page::Settings => self.settings(ui, &mut actions),
                        }
                        ui.add_space(32.0);
                    });
            });

        self.uninstall_dialog(&ctx, &mut actions);
        self.apply(actions);
        self.sync_icon_queue();
    }

    fn title_bar(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let t = self.t;
        let full = ui.max_rect();
        let cy = full.center().y;

        // Back arrow, logo and name on the left.
        let mut x = full.left();
        let can_back = !self.history.is_empty() && self.page != Page::Home;
        let back = Rect::from_center_size(pos2(x + 16.0, cy), vec2(32.0, 32.0));
        let r = ui.interact(back, ui.id().with("back"), if can_back { Sense::click() } else { Sense::hover() });
        if can_back && r.hovered() {
            ui.painter().rect_filled(back, CornerRadius::same(5), t.card_hover);
        }
        ui.painter().text(back.center(), Align2::CENTER_CENTER, icon::BACK, reg(13.0), if can_back { t.text } else { t.faint });
        if can_back && r.clicked() {
            actions.push(Action::Back);
        }
        x += 44.0;
        let logo = Rect::from_center_size(pos2(x + 10.0, cy), vec2(20.0, 20.0));
        self.logo(ui, logo);
        ui.painter().text(pos2(x + 30.0, cy), Align2::LEFT_CENTER, "Rustcrosoft Store", reg(12.5), t.weak);

        // Search in the middle.
        let w = (full.width() - 560.0).clamp(260.0, 560.0);
        let search = Rect::from_center_size(pos2(full.center().x, cy), vec2(w, 34.0));
        let edit = egui::TextEdit::singleline(&mut self.query)
            .id(egui::Id::new("search"))
            .hint_text(egui::RichText::new("Search apps, games and more").color(t.faint))
            .margin(Margin { left: 12, right: 34, top: 8, bottom: 8 })
            .font(reg(14.0))
            .text_color(t.text)
            .desired_width(w);
        let resp = ui.put(search, edit);
        ui.painter().text(
            pos2(search.right() - 18.0, cy),
            Align2::CENTER_CENTER,
            icon::SEARCH,
            reg(13.0),
            t.weak,
        );
        if resp.changed() {
            self.on_query_changed();
        }
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.search_now();
        }

        // Rustcrosoft Store's own update button, far right: accent when a new version
        // is out, grey when there's nothing to update.
        let ub = Rect::from_min_max(pos2(full.right() - 148.0, cy - 16.0), pos2(full.right(), cy + 16.0));
        let (label, kind) = match &self.self_update {
            SelfUpdate::Available(r) => (format!("{}  Update to {}", icon::UPDATES, r.version), Kind::Accent),
            SelfUpdate::Checking => ("Checking…".to_string(), Kind::Disabled),
            SelfUpdate::Installing => {
                let f = *self.self_progress.lock().unwrap();
                (format!("Downloading {}%", (f * 100.0).round() as u32), Kind::Disabled)
            }
            SelfUpdate::UpToDate => (format!("{}  Up to date", icon::CHECK), Kind::Disabled),
        };
        if btn(ui, ub, "self-update", &label, kind, &t) {
            actions.push(Action::UpdateSelf);
        }
        if self.self_update == SelfUpdate::Installing {
            // Progress bar along the bottom of the button.
            let f = *self.self_progress.lock().unwrap();
            let bar = Rect::from_min_max(pos2(ub.left() + 6.0, ub.bottom() - 5.0), pos2(ub.right() - 6.0, ub.bottom() - 2.0));
            ui.painter().rect_filled(bar, CornerRadius::same(2), t.divider);
            ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * f), CornerRadius::same(2), t.link);
        }
        let hover = ui.interact(ub, ui.id().with("self-update-tip"), Sense::hover());
        hover.on_hover_text(match &self.self_update {
            SelfUpdate::Available(r) => format!("Rustcrosoft Store {} is out (you have {})", r.version, update::CURRENT),
            _ => format!("Rustcrosoft Store {}", update::CURRENT),
        });
        let full = Rect::from_min_max(full.min, pos2(ub.left() - 14.0, full.bottom()));

        // Status on the right.
        let working = !self.busy.is_empty() || self.loading_installed || self.loading_updates;
        let text = if !self.status.is_empty() {
            self.status.clone()
        } else if self.loading_installed || self.loading_updates {
            "Checking your apps…".into()
        } else {
            String::new()
        };
        if !text.is_empty() {
            let max_w = (full.right() - search.right() - 60.0).max(40.0);
            let color = if self.status_ok { t.weak } else { Color32::from_rgb(255, 120, 110) };
            let mut job = LayoutJob::single_section(text, TextFormat::simple(reg(12.5), color));
            job.wrap = TextWrapping { max_width: max_w, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
            let g = ui.painter().layout_job(job);
            let pos = pos2(full.right() - g.size().x, cy - g.size().y / 2.0);
            if working {
                spinner_at(ui, pos2(pos.x - 14.0, cy), 13.0, t.link);
            }
            ui.painter().galley(pos, g, color);
        }
    }

    fn rail(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let t = self.t;
        let on = |pg: &Page| std::mem::discriminant(pg) == std::mem::discriminant(&self.page);
        let items: [(&str, &str, Page, usize); 4] = [
            (icon::HOME, "Home", Page::Home, 0),
            (icon::APPS, "Apps", Page::Apps, 0),
            (icon::LIBRARY, "Library", Page::Library, 0),
            (icon::UPDATES, "Updates", Page::Updates, self.updates.len()),
        ];
        for (ic, label, page, badge) in items {
            if rail_item(ui, &t, ic, label, on(&page), badge) {
                actions.push(Action::Go(page));
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            if rail_item(ui, &t, icon::SETTINGS, "Settings", on(&Page::Settings), 0) {
                actions.push(Action::Go(Page::Settings));
            }
        });
    }

    // ---------- pages ----------

    fn settings(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let t = self.t;
        ui.label(egui::RichText::new("Settings").font(semi(28.0)).color(t.text));
        ui.add_space(20.0);

        // Each setting is a card: icon, title and explanation, with its buttons at the right.
        let card = |ui: &mut Ui, glyph: &str, title: &str, sub: &str, right_w: f32| -> Rect {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::hover());
            ui.painter().rect(r, CornerRadius::same(8), t.card, Stroke::new(1.0_f32, t.stroke), StrokeKind::Inside);
            ui.painter().text(pos2(r.left() + 32.0, r.center().y), Align2::CENTER_CENTER, glyph, reg(18.0), t.text);
            let w = (r.width() - 64.0 - right_w - 36.0).max(80.0);
            text_at(ui, pos2(r.left() + 64.0, r.center().y - 20.0), title, semi(14.5), t.text, w, 1);
            text_at(ui, pos2(r.left() + 64.0, r.center().y + 2.0), sub, reg(12.5), t.faint, w, 1);
            ui.add_space(6.0);
            Rect::from_min_max(pos2(r.right() - 20.0 - right_w, r.center().y - 16.0), pos2(r.right() - 20.0, r.center().y + 16.0))
        };
        let heading = |ui: &mut Ui, text: &str| {
            ui.label(egui::RichText::new(text).font(semi(15.0)).color(t.text));
            ui.add_space(6.0);
        };

        heading(ui, "About");
        let version = format!("Version {}", update::CURRENT);
        let (sub, label, kind, act) = match &self.self_update {
            SelfUpdate::Available(r) => {
                (format!("{version}  ·  {} is out", r.version), format!("Update to {}", r.version), Kind::Accent, Action::UpdateSelf)
            }
            SelfUpdate::Checking => (version, "Checking…".into(), Kind::Disabled, Action::CheckSelf),
            SelfUpdate::Installing => (format!("{version}  ·  updating"), "Downloading…".into(), Kind::Disabled, Action::CheckSelf),
            SelfUpdate::UpToDate if self.self_check_failed => {
                (format!("{version}  ·  couldn't check for updates"), "Try again".into(), Kind::Standard, Action::CheckSelf)
            }
            SelfUpdate::UpToDate => {
                (format!("{version}  ·  up to date"), "Check for updates".into(), Kind::Standard, Action::CheckSelf)
            }
        };
        let at = card(ui, icon::INFO, "Rustcrosoft Store", &sub, 150.0);
        if btn(ui, at, "set-update", &label, kind, &t) {
            actions.push(act);
        }
        let at = card(ui, icon::LINK, "Website and source code", "Release notes, downloads and the code on GitHub", 150.0);
        if btn(ui, at, "set-github", "Open GitHub", Kind::Standard, &t) {
            sys::open_url(&format!("https://github.com/{}", update::repo()));
        }

        ui.add_space(20.0);
        heading(ui, "Appearance");
        let at = card(ui, icon::THEME, "Theme", "Windows colors, or always light or dark", 270.0);
        for (i, (label, choice)) in [("Windows", None), ("Light", Some(true)), ("Dark", Some(false))].into_iter().enumerate() {
            let b = Rect::from_min_size(pos2(at.left() + i as f32 * 92.0, at.top()), vec2(86.0, 32.0));
            let kind = if self.theme_choice == choice { Kind::Accent } else { Kind::Standard };
            if btn(ui, b, ("set-theme", i), label, kind, &t) {
                actions.push(Action::SetTheme(choice));
            }
        }

        ui.add_space(20.0);
        heading(ui, "Storage");
        let at = card(ui, icon::DELETE, "Saved logos", "Kept on this PC so they load instantly. They download again when needed", 150.0);
        if btn(ui, at, "set-logos", "Clear", Kind::Standard, &t) {
            actions.push(Action::ClearLogos);
        }
    }

    fn home(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        self.hero(ui, actions);
        ui.add_space(30.0);
        let per_row = (((ui.available_width() + GAP) / (CARD_W + GAP)).floor() as usize).max(1);
        for cat in Category::ALL {
            if self.section_header(ui, cat.title(), true) {
                actions.push(Action::SetCategory(Some(cat)));
                actions.push(Action::Go(Page::Apps));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for a in CATALOG.iter().filter(|a| a.category == cat).take(per_row) {
                    self.card(ui, a, actions);
                }
            });
            ui.add_space(30.0);
        }
    }

    /// Section title with an optional "See all" link; returns true when the link is clicked.
    fn section_header(&self, ui: &mut Ui, title: &str, see_all: bool) -> bool {
        let t = self.t;
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, title, semi(20.0), t.text);
        if !see_all {
            return false;
        }
        let label = format!("See all  {}", icon::CHEVRON);
        let g = ui.painter().layout_no_wrap(label.clone(), reg(13.0), t.link);
        let r = Rect::from_min_size(pos2(rect.right() - g.size().x - 12.0, rect.center().y - 14.0), vec2(g.size().x + 12.0, 28.0));
        let resp = ui.interact(r, ui.id().with(("seeall", title)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(5), t.card_hover);
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, reg(13.0), t.link);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    fn hero(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let t = self.t;
        let Some(app) = catalog::find(FEATURED[self.featured % FEATURED.len()]) else { return };
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 290.0), Sense::click());
        let base = tile_color(app.id);
        // Solid deep color: gradients band visibly on the CPU renderer.
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(10), mix(base, Color32::from_rgb(8, 10, 22), 0.55));
        // A soft glow behind the big tile.
        let clip = ui.painter().with_clip_rect(rect.shrink(1.0));
        let glow_c = pos2(rect.right() - 190.0, rect.center().y);
        for (r, alpha) in [(170.0, 10u8), (125.0, 12), (90.0, 14)] {
            clip.circle_filled(glow_c, r, Color32::from_rgba_unmultiplied(255, 255, 255, alpha));
        }
        if w > 700.0 {
            let tr = Rect::from_center_size(glow_c, vec2(132.0, 132.0));
            self.icon(ui, tr, app.name, app.id);
        }

        let x = rect.left() + 40.0;
        let text_w = (w - 420.0).max(240.0);
        let white = Color32::WHITE;
        let soft = Color32::from_white_alpha(205);
        let chip = Rect::from_min_size(pos2(x, rect.top() + 36.0), vec2(78.0, 22.0));
        p.rect_filled(chip, CornerRadius::same(11), Color32::from_white_alpha(34));
        p.text(chip.center(), Align2::CENTER_CENTER, "Featured", reg(11.5), white);
        text_at(ui, pos2(x, rect.top() + 70.0), app.name, semi(40.0), white, text_w, 1);
        text_at(ui, pos2(x, rect.top() + 126.0), app.blurb, reg(17.0), soft, text_w, 2);
        text_at(ui, pos2(x, rect.top() + 154.0), app.publisher, reg(13.0), Color32::from_white_alpha(150), text_w, 1);

        let b1 = Rect::from_min_size(pos2(x, rect.bottom() - 74.0), vec2(124.0, 36.0));
        let b2 = b1.translate(vec2(134.0, 0.0));
        let mut used = false;
        match self.state_for(app.id) {
            BtnState::Install | BtnState::Update => {
                let label = if self.state_for(app.id) == BtnState::Update { "Update" } else { "Install" };
                if hero_btn(ui, b1, ("hero-install", app.id), label, true) {
                    let v = if label == "Update" { Verb::Upgrade } else { Verb::Install };
                    actions.push(Action::Run(v, AppRef::from_catalog(app).package()));
                    used = true;
                }
            }
            BtnState::Installed => {
                hero_btn(ui, b1, ("hero-inst", app.id), &format!("{}  Installed", icon::CHECK), false);
            }
            BtnState::Busy(_) => {
                let area = Rect::from_min_size(b1.min, vec2(258.0, 36.0));
                // The banner is dark in both themes.
                let dark = T { weak: white, link: white, divider: Color32::from_white_alpha(60), ..theme(false) };
                used |= self.busy_ui(ui, area, app.id, &dark, actions);
            }
        }
        if !self.busy.contains_key(&app.id.to_lowercase()) && hero_btn(ui, b2, ("hero-more", app.id), "Details", false) {
            actions.push(Action::Open(AppRef::from_catalog(app)));
            used = true;
        }
        if !used && resp.clicked() {
            actions.push(Action::Open(AppRef::from_catalog(app)));
        }

        // Dots to switch the featured app.
        let n = FEATURED.len();
        for i in 0..n {
            let c = pos2(rect.right() - 28.0 - (n - 1 - i) as f32 * 16.0, rect.bottom() - 24.0);
            let hit = ui.interact(Rect::from_center_size(c, vec2(14.0, 14.0)), ui.id().with(("dot", i)), Sense::click());
            let on = i == self.featured % n;
            let col = if on { white } else { Color32::from_white_alpha(if hit.hovered() { 160 } else { 90 }) };
            ui.painter().circle_filled(c, if on { 4.0 } else { 3.5 }, col);
            if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                actions.push(Action::Featured(i));
            }
        }
        let _ = t;
    }

    fn apps(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let t = self.t;
        ui.label(egui::RichText::new("Apps").font(semi(28.0)).color(t.text));
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if chip(ui, &t, "Microsoft Store", self.store_tab) {
                actions.push(Action::StoreTab);
            }
            if chip(ui, &t, "All apps", self.category.is_none() && !self.store_tab) {
                actions.push(Action::SetCategory(None));
            }
            for c in Category::ALL {
                if chip(ui, &t, c.short(), self.category == Some(c)) {
                    actions.push(Action::SetCategory(Some(c)));
                }
            }
        });
        ui.add_space(20.0);

        if let Some(cat) = self.category {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                for a in CATALOG.iter().filter(|a| a.category == cat) {
                    self.card(ui, a, actions);
                }
            });
            return;
        }

        if self.store_tab {
            self.store_list(ui, actions);
            return;
        }

        // Every app in the winget catalog, minus runtimes, drivers, SDKs and the like.
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.all_filter)
                    .hint_text(egui::RichText::new("Filter all apps").color(t.faint))
                    .desired_width(300.0)
                    .margin(Margin::symmetric(12, 7)),
            );
            ui.add_space(6.0);
            let n = self.browse.len();
            let text = if n > 0 { format!("{} apps", group_digits(n)) } else { String::new() };
            ui.label(egui::RichText::new(text).size(13.5).color(t.faint));
        });
        ui.add_space(14.0);
        if self.all.is_empty() {
            if self.all_loading {
                loading(ui, &t, "Loading the app catalog…");
            } else {
                note(ui, &t, "Could not load the app catalog.");
            }
            return;
        }
        let f = self.all_filter.trim().to_lowercase();
        let mut filtered = self.all_shown.borrow_mut();
        if filtered.0 != f {
            let mut key = String::new();
            let shown = self.browse.iter().copied().filter(|&i| self.all.matches(i as usize, &f, &mut key)).collect();
            *filtered = (f.clone(), shown);
        }
        let shown = &filtered.1;
        let n = if f.is_empty() { self.browse.len() } else { shown.len() };
        if n == 0 {
            note(ui, &t, "No apps match that filter.");
            return;
        }
        let at = |i: usize| self.all.get((if f.is_empty() { self.browse[i] } else { shown[i] }) as usize);
        let next = list_box(ui, &t, n, |ui, i| {
            let e = at(i);
            let sub = if e.version.is_empty() { e.id.to_string() } else { format!("{}   ·   {}", e.version, e.id) };
            let (resp, right) = self.row(ui, i, e.name, e.id, &sub);
            let b = Rect::from_min_size(pos2(right.right() - 108.0, right.center().y - 16.0), vec2(108.0, 32.0));
            if !self.row_buttons(ui, b, &e.package(), actions) && resp.clicked() {
                actions.push(Action::Open(AppRef::from_package(&e.package())));
            }
        });
        self.load_ahead(next.map(|i| at(i).id));
    }

    /// Microsoft Store apps.
    fn store_list(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let t = self.t;
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.all_filter)
                    .hint_text(egui::RichText::new("Filter Store apps").color(t.faint))
                    .desired_width(300.0)
                    .margin(Margin::symmetric(12, 7)),
            );
            ui.add_space(6.0);
            let n = self.store.len();
            if n > 0 {
                ui.label(egui::RichText::new(format!("{} apps", group_digits(n))).size(13.5).color(t.faint));
            }
            if self.store_loading {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                spinner_at(ui, r.center(), 14.0, t.link);
                ui.label(egui::RichText::new("Finding more…").size(13.5).color(t.faint));
            }
        });
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(
                "Microsoft lets the Store be searched but not listed in full: use the search box at the top to find any Store app.",
            )
            .size(12.5)
            .color(t.faint),
        );
        ui.add_space(14.0);
        if self.store.is_empty() {
            if self.store_loading {
                loading(ui, &t, "Finding Microsoft Store apps…");
            } else {
                note(ui, &t, "Could not reach the Microsoft Store.");
            }
            return;
        }
        let f = self.all_filter.trim().to_lowercase();
        let shown: Vec<usize> = (0..self.store.len())
            .filter(|&i| f.is_empty() || self.store[i].name.to_lowercase().contains(&f))
            .collect();
        if shown.is_empty() {
            note(ui, &t, "No apps match that filter.");
            return;
        }
        let next = list_box(ui, &t, shown.len(), |ui, i| {
            let p = &self.store[shown[i]];
            let (resp, right) = self.row(ui, i, &p.name, &p.id, "Microsoft Store");
            let b = Rect::from_min_size(pos2(right.right() - 108.0, right.center().y - 16.0), vec2(108.0, 32.0));
            if !self.row_buttons(ui, b, p, actions) && resp.clicked() {
                actions.push(Action::Open(AppRef::from_package(p)));
            }
        });
        self.load_ahead(next.map(|i| self.store[shown[i]].id.as_str()));
    }

    fn library(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let t = self.t;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Library").font(semi(28.0)).color(t.text));
            ui.add_space(6.0);
            ui.label(egui::RichText::new(format!("{} apps", self.installed.len())).size(14.0).color(t.faint));
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text(egui::RichText::new("Filter your apps").color(t.faint))
                    .desired_width(300.0)
                    .margin(Margin::symmetric(12, 7)),
            );
            let (r, _) = ui.allocate_exact_size(vec2(110.0, 32.0), Sense::hover());
            let kind = if self.loading_installed { Kind::Disabled } else { Kind::Standard };
            if btn(ui, r, "refresh-lib", &format!("{}  Refresh", icon::REFRESH), kind, &t) {
                actions.push(Action::RefreshInstalled);
            }
        });
        ui.add_space(16.0);
        if self.installed.is_empty() {
            if self.loading_installed {
                loading(ui, &t, "Reading your installed apps…");
            } else {
                note(ui, &t, "No apps found.");
            }
            return;
        }
        let f = self.filter.to_lowercase();
        let shown: Vec<&Package> = self
            .installed
            .iter()
            .filter(|x| f.is_empty() || x.name.to_lowercase().contains(&f) || x.id.to_lowercase().contains(&f))
            .collect();
        list_box(ui, &t, shown.len(), |ui, i| {
            let pkg = shown[i];
            // Apps winget did not install have ids like ARP\... or MSIX\...: not worth showing.
            let raw_id = pkg.id.starts_with("ARP\\") || pkg.id.starts_with("MSIX\\");
            let sub = match (pkg.version.is_empty(), raw_id) {
                (true, true) => "Installed outside winget".to_string(),
                (false, true) => pkg.version.clone(),
                (true, false) => pkg.id.clone(),
                (false, false) => format!("{}   ·   {}", pkg.version, pkg.id),
            };
            let (resp, right) = self.row(ui, i, &pkg.name, &pkg.id, &sub);
            let b1 = Rect::from_min_size(pos2(right.right() - 108.0, right.center().y - 16.0), vec2(108.0, 32.0));
            if !self.row_buttons(ui, b1, pkg, actions) && resp.clicked() {
                actions.push(Action::Open(AppRef::from_package(pkg)));
            }
        });
    }

    fn updates_page(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let t = self.t;
        let w = ui.available_width();
        let (head, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
        ui.painter().text(head.left_center(), Align2::LEFT_CENTER, "Updates", semi(28.0), t.text);
        let b_all = Rect::from_min_size(pos2(head.right() - 120.0, head.center().y - 16.0), vec2(120.0, 32.0));
        let b_chk = b_all.translate(vec2(-158.0, 0.0)).with_max_x(b_all.left() - 8.0);
        if !self.updates.is_empty() {
            let going: Vec<&Package> = self
                .updates
                .iter()
                .filter(|p| self.busy.get(&p.id.to_lowercase()).is_some_and(|j| j.can_cancel()))
                .collect();
            if self.updates.iter().any(|p| self.state_for(&p.id) == BtnState::Update) {
                if btn(ui, b_all, "all", "Update all", Kind::Accent, &t) {
                    actions.push(Action::UpdateAll);
                }
            } else if !going.is_empty() && btn(ui, b_all, "none", "Cancel all", Kind::Standard, &t) {
                actions.extend(going.iter().map(|p| Action::Cancel(p.id.clone())));
            }
        }
        let kind = if self.loading_updates { Kind::Disabled } else { Kind::Standard };
        if btn(ui, b_chk, "check", &format!("{}  Check for updates", icon::REFRESH), kind, &t) {
            actions.push(Action::RefreshUpdates);
        }
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(if self.updates.is_empty() {
                String::new()
            } else {
                format!("{} apps have a newer version", self.updates.len())
            })
            .size(13.5)
            .color(t.faint),
        );
        ui.add_space(14.0);
        if self.updates.is_empty() {
            if self.loading_updates {
                loading(ui, &t, "Checking for updates…");
            } else {
                note(ui, &t, &format!("{}   You're up to date.", icon::CHECK));
            }
            return;
        }
        list_box(ui, &t, self.updates.len(), |ui, i| {
            let pkg = &self.updates[i];
            let sub = format!("{}   {}   {}", pkg.version, icon::ARROW, pkg.available);
            let (resp, right) = self.row(ui, i, &pkg.name, &pkg.id, &sub);
            let b = Rect::from_min_size(pos2(right.right() - 108.0, right.center().y - 16.0), vec2(108.0, 32.0));
            if !self.row_buttons(ui, b, pkg, actions) && resp.clicked() {
                actions.push(Action::Open(AppRef::from_package(pkg)));
            }
        });
    }

    fn search_page(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let t = self.t;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("Results for \u{201C}{}\u{201D}", self.searched_for))
                    .font(semi(26.0))
                    .color(t.text),
            );
        });
        ui.add_space(16.0);
        if let Some(e) = &self.search_error {
            note(ui, &t, e);
        }
        let none = self.results.is_empty() && self.store_results.is_empty();
        if none && self.search_pending > 0 {
            loading(ui, &t, "Searching…");
            return;
        }
        if none {
            note(ui, &t, "No apps found. Try another name.");
            return;
        }
        let groups = [("Apps", &self.results, false), ("Microsoft Store catalog", &self.store_results, true)];
        for (title, list, store) in groups {
            if list.is_empty() {
                if store && self.search_pending > 0 {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        spinner_at(ui, r.center(), 14.0, t.link);
                        ui.label(egui::RichText::new("Searching the Microsoft Store catalog…").size(13.0).color(t.faint));
                    });
                }
                continue;
            }
            self.section_header(ui, title, false);
            ui.add_space(10.0);
            list_box(ui, &t, list.len(), |ui, i| {
                let pkg = &list[i];
                let mut sub = pkg.id.clone();
                if !pkg.version.is_empty() && pkg.version != "Unknown" {
                    sub = format!("{}   ·   {}", pkg.version, pkg.id);
                }
                let (resp, right) = self.row(ui, i, &pkg.name, &pkg.id, &sub);
                let b = Rect::from_min_size(pos2(right.right() - 108.0, right.center().y - 16.0), vec2(108.0, 32.0));
                if !self.row_buttons(ui, b, pkg, actions) && resp.clicked() {
                    actions.push(Action::Open(AppRef::from_package(pkg)));
                }
            });
            ui.add_space(26.0);
        }
    }

    fn detail(&self, ui: &mut Ui, a: &AppRef, actions: &mut Vec<Action>) {
        let t = self.t;
        let key = a.id.to_lowercase();
        let info = self.details.get(&key);
        let get = |k: &str| -> Option<String> {
            match info {
                Some(Ok(v)) => v
                    .iter()
                    .find(|(a, _)| a.eq_ignore_ascii_case(k))
                    .map(|(_, b)| b.clone())
                    .filter(|s| !s.is_empty()),
                _ => None,
            }
        };
        let cat = catalog::find(&a.id);
        let publisher = get("Publisher").unwrap_or_else(|| a.publisher.clone());
        let wide = ui.available_width() > 820.0;

        let left = |ui: &mut Ui, actions: &mut Vec<Action>| {
            card_frame(&t).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let (tr, _) = ui.allocate_exact_size(vec2(112.0, 112.0), Sense::hover());
                self.icon(ui, tr, &a.name, &a.id);
                ui.add_space(14.0);
                ui.add(egui::Label::new(egui::RichText::new(&a.name).font(semi(26.0)).color(t.text)).wrap());
                if !publisher.is_empty() {
                    ui.label(egui::RichText::new(&publisher).size(14.0).color(t.link));
                }
                if let Some(c) = cat {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(format!("{}  ·  {}", c.category.short(), c.blurb)).size(13.0).color(t.faint));
                }
                ui.add_space(18.0);
                let w = ui.available_width();
                let (r, _) = ui.allocate_exact_size(vec2(w, 38.0), Sense::hover());
                let t = &t;
                match self.state_for(&a.id) {
                    BtnState::Install => {
                        if btn(ui, r, "d-in", "Install", Kind::Accent, t) {
                            actions.push(Action::Run(Verb::Install, a.package()));
                        }
                    }
                    BtnState::Update => {
                        if btn(ui, r, "d-up", "Update", Kind::Accent, t) {
                            actions.push(Action::Run(Verb::Upgrade, a.package()));
                        }
                    }
                    BtnState::Installed => {
                        btn(ui, r, "d-ok", &format!("{}  Installed", icon::CHECK), Kind::Disabled, t);
                    }
                    BtnState::Busy(_) => {
                        self.busy_ui(ui, r, &a.id, t, actions);
                    }
                }
                let t = *t;
                let st = self.state_for(&a.id);
                if matches!(st, BtnState::Installed | BtnState::Update) {
                    ui.add_space(4.0);
                    let (r, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
                    if btn(ui, r, "d-un", &format!("{}  Uninstall", icon::DELETE), Kind::Standard, &t) {
                        actions.push(Action::AskUninstall(a.package()));
                    }
                }
                if let Some(home) = get("Homepage") {
                    ui.add_space(4.0);
                    let (r, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
                    if btn(ui, r, "d-web", &format!("{}  Website", icon::LINK), Kind::Standard, &t) {
                        sys::open_url(&home);
                    }
                }
                // Paid apps and purchases happen in the Microsoft Store itself.
                if a.source.eq_ignore_ascii_case("msstore") {
                    ui.add_space(4.0);
                    let (r, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
                    if btn(ui, r, "d-store", &format!("{}  Open in Microsoft Store", icon::LINK), Kind::Standard, &t) {
                        sys::open_store(&a.id);
                    }
                }
            });
        };

        let right = |ui: &mut Ui| match info {
            None => loading(ui, &t, "Loading details…"),
            Some(Err(e)) => {
                card_frame(&t).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new(e).size(14.0).color(t.weak));
                });
            }
            Some(Ok(_)) => {
                if let Some(desc) = get("Description").or_else(|| get("Short Description")) {
                    card_frame(&t).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(egui::RichText::new("Description").font(semi(17.0)).color(t.text));
                        ui.add_space(8.0);
                        ui.add(egui::Label::new(egui::RichText::new(desc).size(14.0).color(t.weak)).wrap());
                    });
                    ui.add_space(12.0);
                }
                card_frame(&t).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new("Additional information").font(semi(17.0)).color(t.text));
                    ui.add_space(10.0);
                    egui::Grid::new("facts").num_columns(2).spacing(vec2(36.0, 10.0)).show(ui, |ui| {
                        let mut fact = |k: &str, v: String| {
                            ui.label(egui::RichText::new(k).size(13.5).color(t.faint));
                            ui.add(egui::Label::new(egui::RichText::new(v).size(13.5).color(t.text)).wrap());
                            ui.end_row();
                        };
                        for k in ["Version", "Publisher", "Author", "License", "Homepage", "Release Date"] {
                            if let Some(v) = get(k) {
                                fact(k, v);
                            }
                        }
                        fact("Package ID", a.id.clone());
                        let src = if a.source == "msstore" { "Microsoft Store catalog" } else { "winget" };
                        fact("Source", src.into());
                    });
                });
            }
        };

        if wide {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(300.0);
                    left(ui, actions);
                });
                ui.add_space(14.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    right(ui);
                });
            });
        } else {
            left(ui, actions);
            ui.add_space(12.0);
            right(ui);
        }
    }

    // ---------- pieces ----------

    /// A store card: tile, name, publisher, short text; click to open the app's page.
    fn card(&self, ui: &mut Ui, a: &CatalogApp, actions: &mut Vec<Action>) {
        let t = self.t;
        let (rect, resp) = ui.allocate_exact_size(vec2(CARD_W, CARD_H), Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let fill = if resp.is_pointer_button_down_on() {
            t.layer
        } else if resp.hovered() {
            t.card_hover
        } else {
            t.card
        };
        ui.painter().rect(rect, CornerRadius::same(8), fill, Stroke::new(1.0_f32, t.stroke), StrokeKind::Inside);
        let inner = rect.shrink(16.0);
        let tr = Rect::from_min_size(inner.min, vec2(64.0, 64.0));
        self.icon(ui, tr, a.name, a.id);
        let w = inner.width();
        let mut y = tr.bottom() + 16.0;
        y += text_at(ui, pos2(inner.min.x, y), a.name, semi(14.5), t.text, w, 1) + 2.0;
        text_at(ui, pos2(inner.min.x, y), a.blurb, reg(12.5), t.faint, w, 2);
        // Bottom line: what state the app is in.
        let by = inner.bottom() - 8.0;
        match self.state_for(a.id) {
            BtnState::Installed => {
                ui.painter().text(pos2(inner.min.x, by), Align2::LEFT_CENTER, format!("{}  Installed", icon::CHECK), reg(12.0), t.weak);
            }
            BtnState::Update => {
                ui.painter().text(pos2(inner.min.x, by), Align2::LEFT_CENTER, "Update available", reg(12.0), t.link);
            }
            BtnState::Busy(_) => {
                let area = Rect::from_min_max(pos2(inner.min.x, by - 14.0), pos2(inner.max.x, by + 14.0));
                if self.busy_ui(ui, area, a.id, &t, actions) {
                    return;
                }
            }
            BtnState::Install => {
                ui.painter().text(pos2(inner.min.x, by), Align2::LEFT_CENTER, a.category.short(), reg(12.0), t.faint);
            }
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.push(Action::Open(AppRef::from_catalog(a)));
        }
    }

    /// One list row: tile, name and a sub line. Returns the row's response and its inner
    /// rect, so the caller can put buttons on the right.
    fn row(&self, ui: &mut Ui, i: usize, name: &str, id: &str, sub: &str) -> (egui::Response, Rect) {
        let t = self.t;
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
        if ui.is_rect_visible(rect) {
            if resp.hovered() {
                ui.painter().rect_filled(rect.shrink(3.0), CornerRadius::same(5), t.card_hover);
            }
            if i > 0 {
                ui.painter().hline(rect.x_range().shrink(16.0), rect.top(), Stroke::new(1.0_f32, t.divider));
            }
            let inner = rect.shrink2(vec2(16.0, 0.0));
            let tr = Rect::from_center_size(pos2(inner.left() + 20.0, inner.center().y), vec2(40.0, 40.0));
            self.icon(ui, tr, name, id);
            let tx = tr.right() + 14.0;
            let tw = (inner.right() - tx - 250.0).max(80.0);
            text_at(ui, pos2(tx, inner.center().y - 19.0), name, semi(14.5), t.text, tw, 1);
            text_at(ui, pos2(tx, inner.center().y + 2.0), sub, reg(12.5), t.faint, tw, 1);
        }
        (resp.on_hover_cursor(egui::CursorIcon::PointingHand), rect.shrink2(vec2(16.0, 0.0)))
    }

    /// Install / Update / Installed / busy, depending on the app's state.
    /// The buttons at the right end of a list row. `b` is where a single button goes.
    /// Returns true if one was clicked.
    fn row_buttons(&self, ui: &Ui, b: Rect, pkg: &Package, actions: &mut Vec<Action>) -> bool {
        let t = self.t;
        let id = &pkg.id;
        let uninstall = |at: Rect| btn(ui, at, ("x", id), "Uninstall", Kind::Standard, &t);
        let act = match self.state_for(id) {
            BtnState::Busy(_) => {
                let wide = b.with_min_x(b.right() - 224.0);
                return self.busy_ui(ui, wide, id, &t, actions);
            }
            BtnState::Install => {
                btn(ui, b, ("i", id), "Install", Kind::Accent, &t).then(|| Action::Run(Verb::Install, pkg.clone()))
            }
            BtnState::Installed => uninstall(b).then(|| Action::AskUninstall(pkg.clone())),
            BtnState::Update => {
                if btn(ui, b.translate(vec2(-116.0, 0.0)), ("u", id), "Update", Kind::Accent, &t) {
                    Some(Action::Run(Verb::Upgrade, pkg.clone()))
                } else {
                    uninstall(b).then(|| Action::AskUninstall(pkg.clone()))
                }
            }
        };
        let hit = act.is_some();
        actions.extend(act);
        hit
    }

    /// An install in progress: what it's doing, a progress bar, and pause and cancel
    /// buttons while they can be used. Returns true if one was clicked.
    fn busy_ui(&self, ui: &Ui, rect: Rect, id: &str, t: &T, actions: &mut Vec<Action>) -> bool {
        let Some(job) = self.busy.get(&id.to_lowercase()) else { return false };
        let mut right = rect.right();
        let mut hit = false;
        let side = rect.height().min(30.0);
        if job.can_cancel() {
            let r = Rect::from_center_size(pos2(right - side / 2.0, rect.center().y), vec2(side, side));
            if icon_btn(ui, r, ("cancel", id), icon::CANCEL, "Cancel", t) {
                actions.push(Action::Cancel(id.into()));
                hit = true;
            }
            right = r.left() - 2.0;
        }
        if job.can_cancel() && (job.can_pause() || job.paused()) {
            let r = Rect::from_center_size(pos2(right - side / 2.0, rect.center().y), vec2(side, side));
            let (glyph, tip) = if job.paused() { (icon::PLAY, "Resume") } else { (icon::PAUSE, "Pause") };
            if icon_btn(ui, r, ("pause", id), glyph, tip, t) {
                actions.push(Action::Pause(id.into()));
                hit = true;
            }
            right = r.left() - 2.0;
        }
        let area = rect.with_max_x(right - 6.0);
        let (text, fraction) = busy_text(job);
        let Some(f) = fraction else {
            spinner_at(ui, pos2(area.left() + 8.0, area.center().y), 14.0, t.link);
            text_at(ui, pos2(area.left() + 24.0, area.center().y - 9.0), &text, reg(13.0), t.weak, area.width() - 24.0, 1);
            return hit;
        };
        // On a narrow card there's only room for the percentage.
        let text = if area.width() < 120.0 { text.split("  ·  ").next().unwrap_or("").to_string() } else { text };
        text_at(ui, pos2(area.left(), area.center().y - 14.0), &text, reg(12.0), t.weak, area.width(), 1);
        let track = Rect::from_min_size(pos2(area.left(), area.center().y + 6.0), vec2(area.width(), 4.0));
        ui.painter().rect_filled(track, CornerRadius::same(2), t.divider);
        if f > 0.0 {
            let bar = track.with_max_x(track.left() + (track.width() * f).max(4.0));
            let color = if job.paused() { t.faint } else { t.link };
            ui.painter().rect_filled(bar, CornerRadius::same(2), color);
        }
        hit
    }

    fn uninstall_dialog(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let Some(pkg) = self.confirm_uninstall.clone() else { return };
        let t = self.t;
        let mut close = false;
        let r = egui::Modal::new(egui::Id::new("uninstall"))
            .frame(egui::Frame::new().fill(t.card).stroke(Stroke::new(1.0_f32, t.stroke)).corner_radius(8).inner_margin(Margin::same(24)))
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(egui::RichText::new("Uninstall this app?").font(semi(20.0)).color(t.text));
                ui.add_space(8.0);
                ui.add(egui::Label::new(egui::RichText::new(format!("{} and its data in its install folder will be removed from this PC.", pkg.name)).size(14.0).color(t.weak)).wrap());
                ui.add_space(22.0);
                let (row, _) = ui.allocate_exact_size(vec2(360.0, 34.0), Sense::hover());
                let half = (row.width() - 8.0) / 2.0;
                let b1 = Rect::from_min_size(row.min, vec2(half, 34.0));
                let b2 = b1.translate(vec2(half + 8.0, 0.0));
                if btn(ui, b1, "m-un", "Uninstall", Kind::Accent, &t) {
                    actions.push(Action::Run(Verb::Uninstall, pkg.clone()));
                    close = true;
                }
                if btn(ui, b2, "m-cancel", "Cancel", Kind::Standard, &t) {
                    close = true;
                }
            });
        if close || r.should_close() {
            self.confirm_uninstall = None;
        }
    }
}

fn settings_file() -> Option<std::path::PathBuf> {
    winget::data_dir().map(|d| d.join("settings.txt"))
}

/// The saved theme: "theme=light", "theme=dark", or anything else for the Windows one.
fn load_theme() -> Option<bool> {
    let text = std::fs::read_to_string(settings_file()?).ok()?;
    match text.lines().find_map(|l| l.strip_prefix("theme="))?.trim() {
        "light" => Some(true),
        "dark" => Some(false),
        _ => None,
    }
}

fn save_theme(choice: Option<bool>) {
    let Some(file) = settings_file() else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let word = match choice {
        Some(true) => "light",
        Some(false) => "dark",
        None => "windows",
    };
    let _ = std::fs::write(file, format!("theme={word}\n"));
}

fn page_key(p: &Page) -> &'static str {
    match p {
        Page::Home => "home",
        Page::Apps => "apps",
        Page::Library => "library",
        Page::Updates => "updates",
        Page::Search => "search",
        Page::Detail(_) => "detail",
        Page::Settings => "settings",
    }
}

fn group_digits(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn busy_word(v: Verb) -> &'static str {
    match v {
        Verb::Install => "Installing…",
        Verb::Uninstall => "Removing…",
        Verb::Upgrade => "Updating…",
    }
}

/// What a job is doing, and how far its download is (None: no way to tell).
fn busy_text(job: &Job) -> (String, Option<f32>) {
    if job.cancelled() {
        return ("Cancelling…".into(), None);
    }
    match job.stage() {
        Stage::Waiting => ("Waiting…".into(), None),
        Stage::Preparing => ("Starting…".into(), None),
        Stage::Installing => (busy_word(job.verb).into(), None),
        Stage::Store(f) if job.paused() => (format!("Paused at {}%", (f * 100.0) as u32), Some(f)),
        Stage::Store(f) if f == 0.0 => ("Starting download…".into(), Some(f)),
        Stage::Winget(f) | Stage::Store(f) => (format!("Downloading {}%", (f * 100.0) as u32), Some(f)),
        Stage::Downloading { done, total } => {
            let mb = |b: u64| format!("{:.1}", b as f64 / 1e6);
            match total {
                Some(n) => {
                    let f = (done as f64 / n as f64).clamp(0.0, 1.0) as f32;
                    let pct = (f * 100.0) as u32;
                    let text = if job.paused() {
                        format!("Paused at {pct}%")
                    } else {
                        format!("{pct}%  ·  {} of {} MB", mb(done), mb(n))
                    };
                    (text, Some(f))
                }
                None if job.paused() => ("Paused".into(), Some(0.0)),
                None => (format!("{} MB", mb(done)), None),
            }
        }
    }
}

/// A small square button with just an icon.
fn icon_btn(ui: &Ui, rect: Rect, salt: impl std::hash::Hash, glyph: &str, tip: &str, t: &T) -> bool {
    let r = ui.interact(rect, ui.id().with(("icon", salt)), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(5), t.divider);
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, reg(13.0), t.weak);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
}

/// White-on-color button used on the hero banner.
fn hero_btn(ui: &Ui, rect: Rect, salt: impl std::hash::Hash, label: &str, primary: bool) -> bool {
    let r = ui.interact(rect, ui.id().with(salt), Sense::click());
    let (fill, text) = if primary {
        (if r.hovered() { Color32::from_white_alpha(230) } else { Color32::WHITE }, Color32::from_rgb(20, 20, 20))
    } else {
        (Color32::from_white_alpha(if r.hovered() { 60 } else { 38 }), Color32::WHITE)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, semi(13.5), text);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Navigation item in the compact rail: icon on top, small label below.
fn rail_item(ui: &mut Ui, t: &T, ic: &str, label: &str, selected: bool, badge: usize) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
    ui.add_space(2.0);
    let bg = if selected {
        Some(t.card)
    } else if resp.hovered() {
        Some(mix(t.window, t.card_hover, 0.7))
    } else {
        None
    };
    if let Some(bg) = bg {
        ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
    }
    if selected {
        let pill = Rect::from_center_size(pos2(rect.left() + 2.0, rect.center().y), vec2(3.0, 16.0));
        ui.painter().rect_filled(pill, CornerRadius::same(2), t.link);
    }
    let icon_c = pos2(rect.center().x, rect.top() + 21.0);
    let color = if selected { t.text } else { t.weak };
    ui.painter().text(icon_c, Align2::CENTER_CENTER, ic, reg(18.0), if selected { t.link } else { color });
    ui.painter().text(pos2(rect.center().x, rect.top() + 43.0), Align2::CENTER_CENTER, label, if selected { semi(11.0) } else { reg(11.0) }, color);
    if badge > 0 {
        let txt = if badge > 99 { "99+".to_string() } else { badge.to_string() };
        let bw = (10.0 + 6.5 * txt.len() as f32).max(18.0);
        let b = Rect::from_center_size(pos2(icon_c.x + 13.0, icon_c.y - 8.0), vec2(bw, 16.0));
        ui.painter().rect_filled(b, CornerRadius::same(8), t.accent);
        ui.painter().text(b.center(), Align2::CENTER_CENTER, txt, semi(10.0), t.on_accent);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn chip(ui: &mut Ui, t: &T, label: &str, on: bool) -> bool {
    let text = egui::RichText::new(label).size(13.0).color(if on { t.on_accent } else { t.text });
    let b = egui::Button::new(text)
        .fill(if on { t.accent } else { t.card })
        .stroke(Stroke::new(1.0_f32, if on { t.accent } else { t.stroke }))
        .corner_radius(16)
        .min_size(vec2(0.0, 32.0));
    ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn card_frame(t: &T) -> egui::Frame {
    egui::Frame::new()
        .fill(t.card)
        .stroke(Stroke::new(1.0_f32, t.stroke))
        .corner_radius(8)
        .inner_margin(Margin::same(22))
}

/// A rounded box holding rows separated by thin lines, like Windows 11 settings lists.
/// Only the rows on screen are drawn, so a list of 17,000 apps costs the same as 10.
/// Returns the rows just below the screen, whose icons are worth loading next.
fn list_box(ui: &mut Ui, t: &T, n: usize, mut row: impl FnMut(&mut Ui, usize)) -> std::ops::Range<usize> {
    if n == 0 {
        return 0..0;
    }
    let top = ui.cursor().top();
    let total = n as f32 * ROW_H;
    let full = Rect::from_min_size(pos2(ui.max_rect().left(), top), vec2(ui.max_rect().width(), total));
    let clip = ui.clip_rect();
    // Only the part on screen: the whole catalog would be a million pixels tall.
    let shown = full.intersect(clip.expand2(vec2(0.0, 40.0)));
    if shown.is_positive() {
        ui.painter().rect(shown, CornerRadius::same(8), t.card, Stroke::new(1.0_f32, t.stroke), StrokeKind::Inside);
    }
    let first = (((clip.top() - top) / ROW_H).floor().max(0.0) as usize).min(n);
    let last = ((((clip.bottom() - top) / ROW_H).ceil().max(0.0) as usize) + 1).clamp(first, n);
    let old = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    if first > 0 {
        ui.add_space(first as f32 * ROW_H);
    }
    for i in first..last {
        row(ui, i);
    }
    if last < n {
        ui.add_space((n - last) as f32 * ROW_H);
    }
    ui.spacing_mut().item_spacing.y = old;
    last..(last + 12).min(n)
}

fn loading(ui: &mut Ui, t: &T, text: &str) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
        spinner_at(ui, r.center(), 22.0, t.link);
        ui.add_space(8.0);
        ui.label(egui::RichText::new(text).size(14.0).color(t.faint));
    });
}

fn note(ui: &mut Ui, t: &T, text: &str) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| ui.label(egui::RichText::new(text).size(15.0).color(t.weak)));
}

// ---------- start ----------

struct Window(App, Instant);

impl egui_software_backend::App for Window {
    fn ui(&mut self, ui: &mut Ui, _backend: &mut egui_software_backend::SoftwareBackend) {
        // Keep in step with the screen: even motion when gliding, and no more frames than
        // can be seen while something spins.
        if self.1.elapsed() < Duration::from_millis(30) {
            sys::wait_for_screen();
        }
        self.1 = Instant::now();
        self.0.draw(ui);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--bench") {
        let out = args.get(i + 1).cloned().unwrap_or_else(|| "bench.txt".into());
        let _ = std::fs::write(out, shots::bench());
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--screenshots") {
        let dir = args.get(i + 1).cloned().unwrap_or_else(|| "screenshots".into());
        shots::run(&dir);
        return;
    }

    let viewport = egui::ViewportBuilder::default()
        .with_title("Rustcrosoft Store")
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([800.0, 520.0])
        .with_icon(Arc::new(sys::app_icon()));
    let settings = egui_software_backend::SoftwareBackendAppConfiguration::new()
        .viewport_builder(viewport)
        // Draw straight to the window: faster when scrolling, and no extra copies in memory.
        .caching(false);
    let result = egui_software_backend::run_app_with_software_backend(settings, |ctx| Window(App::new(ctx), Instant::now()));
    if let (Err(e), Some(dir)) = (&result, winget::data_dir()) {
        // Leave a trace of why the window closed.
        let _ = std::fs::write(dir.join("error.txt"), format!("{e}\n{e:?}\n"));
    }
    // The window is gone. Stop downloads, but let a setup that's running finish.
    jobs::finish();
}
