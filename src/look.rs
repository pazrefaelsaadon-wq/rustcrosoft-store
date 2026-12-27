//! The look of the store: the big app at the top of Home, covers, small cards, the app page,
//! and the menu floating at the bottom. Glows are worked out while drawing instead of being stored as pictures,
//! so the colorful parts cost no memory.

use crate::*;
use egui::epaint::{RectShape, Shadow};
use egui::Painter;

pub const HEAD_H: f32 = 78.0;
const POSTER_H: f32 = 336.0;
const MENU_H: f32 = 54.0;
/// How long each featured app stays before the next one slides in.
const STAGE_TIME: Duration = Duration::from_secs(9);
const NIGHT: Color32 = Color32::from_rgb(10, 12, 26);

const PICKS: &[&str] = &[
    "Discord.Discord",
    "Mojang.MinecraftLauncher",
    "Mozilla.Firefox",
    "Telegram.TelegramDesktop",
    "BlenderFoundation.Blender",
    "Obsidian.Obsidian",
    "Spotify.Spotify",
    "KDE.Krita",
    "VideoLAN.VLC",
    "Brave.Brave",
    "ShareX.ShareX",
    "Bitwarden.Bitwarden",
];

/// One or two words on what an app is, for under its cover.
fn kind_of(a: &CatalogApp) -> &'static str {
    match a.id {
        "Discord.Discord" | "Telegram.TelegramDesktop" | "SlackTechnologies.Slack" => "Chat",
        "Mozilla.Firefox" | "Google.Chrome" | "Brave.Brave" | "Opera.OperaGX" => "Browser",
        "Mojang.MinecraftLauncher" => "Game",
        "BlenderFoundation.Blender" => "3D creation",
        "Obsidian.Obsidian" | "Notion.Notion" => "Notes",
        "Spotify.Spotify" => "Music",
        "VideoLAN.VLC" => "Video player",
        "KDE.Krita" | "GIMP.GIMP.3" => "Art",
        "ShareX.ShareX" => "Screenshots",
        "Bitwarden.Bitwarden" => "Passwords",
        "Microsoft.VisualStudioCode" | "Notepad++.Notepad++" => "Code editor",
        _ if a.category == Category::Games => "Games",
        _ => a.category.short(),
    }
}

/// The whole-window margin at each side.
fn side(w: f32) -> f32 {
    if w < 960.0 { 22.0 } else { 36.0 }
}

/// The colors used on top of artwork, which is dark in both themes.
fn on_art() -> T {
    T {
        weak: Color32::WHITE,
        link: Color32::WHITE,
        faint: Color32::from_white_alpha(170),
        divider: Color32::from_white_alpha(60),
        ..theme(false, false)
    }
}

fn pill_w(label: &str) -> f32 {
    match label {
        "Get" => 58.0,
        "Open" => 64.0,
        _ => 78.0,
    }
}

impl App {
    // ---------- colors and artwork ----------

    /// A soft round glow with its middle at `center`, reaching `radius`, cut to `rect`.
    pub(crate) fn glow(&self, p: &Painter, rect: Rect, corner: f32, center: Pos2, radius: egui::Vec2, color: Color32) {
        p.add(self.glow_shape(rect, corner, center, radius, color));
    }

    fn glow_shape(&self, rect: Rect, corner: f32, center: Pos2, radius: egui::Vec2, color: Color32) -> egui::Shape {
        let tex = self.glow_tex.get_or_init(|| {
            // One pixel: the drawing engine makes glows itself (vendor/.../raster/glow.rs).
            let img = egui::ColorImage::filled([1, 1], Color32::WHITE);
            self.ctx.load_texture("glow", img, egui::TextureOptions::LINEAR)
        });
        let reach = Rect::from_center_size(center, radius * 2.0);
        // A plain glow is cut to its reach, so nothing is drawn where it can't be seen.
        let rect = if corner == 0.0 { rect.intersect(reach) } else { rect };
        if !rect.is_positive() {
            return egui::Shape::Noop;
        }
        let uv = Rect::from_min_max(
            ((rect.min - reach.min) / reach.size()).to_pos2(),
            ((rect.max - reach.min) / reach.size()).to_pos2(),
        );
        if corner == 0.0 {
            return egui::Shape::image(tex.id(), rect, uv, color);
        }
        RectShape::filled(rect, CornerRadius::same(corner as u8), color).with_texture(tex.id(), uv).into()
    }

    /// A colorful panel: deep shade of `c`, with a glow of `c` from one corner.
    pub(crate) fn art(&self, p: &Painter, rect: Rect, corner: f32, c: Color32) {
        p.rect_filled(rect, CornerRadius::same(corner as u8), mix(c, NIGHT, 0.62));
        self.glow(p, rect, corner, rect.min + rect.size() * 0.1, rect.size() * 1.25, c);
    }

    /// The main color of an app's logo.
    pub(crate) fn color_of(&self, id: &str) -> Color32 {
        let c = Color32::from_rgb;
        match id {
            "Valve.Steam" => return c(38, 112, 176),
            "Discord.Discord" => return c(88, 101, 242),
            "Mojang.MinecraftLauncher" => return c(80, 158, 60),
            "Mozilla.Firefox" => return c(112, 76, 224),
            "Telegram.TelegramDesktop" => return c(41, 163, 224),
            "BlenderFoundation.Blender" => return c(54, 84, 140),
            "Obsidian.Obsidian" => return c(86, 60, 128),
            _ => {}
        }
        let cache = self.icon_cache.borrow();
        let key = id.to_lowercase();
        cache
            .get(&key)
            .or_else(|| cache.get(&format!("{}:{key}", icons::LARGE)))
            .or_else(|| cache.get(&format!("{}:{key}", icons::COVER)))
            .filter(|l| l.tex.is_some())
            .map_or_else(|| tile_color(id), |l| l.color)
    }

    /// The app's logo as a neat rounded tile. Logos that fill their square are shown as they
    /// are; others sit on a tile in their own color.
    pub(crate) fn tile(&self, ui: &Ui, rect: Rect, name: &str, id: &str, px: usize) {
        let r = self.t.corner((rect.width() * 0.24) as u8, 4);
        let Some(l) = self.logo_of(ui, id, px) else { return letter_tile(ui, rect, r, name, id) };
        let Some(tex) = &l.tex else { return letter_tile(ui, rect, r, name, id) };
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let sharp = sharp_size(ui, tex);
        if l.full && sharp >= rect.width() * 0.8 {
            ui.painter().add(RectShape::filled(rect, r, Color32::WHITE).with_texture(tex.id(), uv));
            return;
        }
        let bright = l.color.r() as u32 + l.color.g() as u32 + l.color.b() as u32 > 600;
        let back = match (l.dark, self.t.ms) {
            // The Microsoft Store puts logos on a plain pale or dark square.
            (dark, true) if self.light && (dark || !bright) => Color32::from_rgb(243, 243, 243),
            (false, true) if !self.light => Color32::from_rgb(38, 38, 38),
            (true, _) => Color32::from_rgb(240, 242, 248),
            _ => mix(l.color, NIGHT, 0.74),
        };
        ui.painter().rect_filled(rect, r, back);
        let size = (rect.width() * 0.72).min(sharp.max(rect.width() * 0.4));
        ui.painter().image(tex.id(), Rect::from_center_size(rect.center(), vec2(size, size)), uv, Color32::WHITE);
    }

    /// The app's logo on its own, as on covers and at the top of Home.
    pub(crate) fn bare(&self, ui: &Ui, rect: Rect, name: &str, id: &str, px: usize) {
        let smaller = |by: f32| Rect::from_center_size(rect.center(), rect.size() * by);
        match self.logo_of(ui, id, px) {
            Some(Logo { tex: Some(tex), dark, full, .. }) => {
                // Enlarging a small logo would only show its pixels.
                let fits = (sharp_size(ui, &tex) / rect.width()).min(1.0);
                if fits < 0.55 {
                    return self.tile(ui, smaller(0.72), name, id, px);
                }
                if dark {
                    return self.tile(ui, rect, name, id, px);
                }
                let rect = smaller(fits);
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                let r = if full { rect.width() * 0.2 } else { 0.0 };
                ui.painter().add(RectShape::filled(rect, CornerRadius::same(r as u8), Color32::WHITE).with_texture(tex.id(), uv));
            }
            _ => self.tile(ui, rect, name, id, px),
        }
    }

    /// The window's background, with a glow in the color of the app being shown.
    /// Made after the page, when it's known how far that has scrolled, so both move as one.
    pub(crate) fn backdrop(&self, ui: &Ui, full: Rect) -> Vec<egui::Shape> {
        let mut shapes = vec![egui::Shape::rect_filled(full, CornerRadius::ZERO, self.t.layer)];
        let c = match &self.page {
            Page::Home => {
                let pos = self.stage_at(ui.ctx());
                let i = pos.floor();
                let at = |i: f32| self.color_of(featured_id(i as i64));
                mix(at(i), at(i + 1.0), pos - i)
            }
            Page::Detail(a) => self.color_of(&a.id),
            _ => return shapes,
        };
        // The light behind the logo, moving up and fading as the page scrolls.
        let gone = self.scrolled.get();
        let fade = (1.0 - gone / 420.0).clamp(0.0, 1.0);
        if fade == 0.0 {
            return shapes;
        }
        let (near, far) = if self.light { (0.55, 0.22) } else { (0.82, 0.26) };
        let w = full.width();
        let wide = pos2(full.left() + w * 0.35, full.top() - 40.0 - gone);
        shapes.push(self.glow_shape(full, 0.0, wide, vec2(w * 0.9, 480.0), c.gamma_multiply(far * fade)));
        let spot = logo_spot(full, gone);
        shapes.push(self.glow_shape(full, 0.0, spot, vec2((w * 0.44).min(760.0), 370.0), c.gamma_multiply(near * fade)));
        shapes
    }

    // ---------- top menu ----------

    pub(crate) fn header(&mut self, ui: &mut Ui, full: Rect, actions: &mut Vec<Action>) {
        let t = self.t;
        let m = side(full.width());
        let cy = full.center().y;
        // The page scrolls away under the top bar and fades out there.
        let veil = (self.scrolled.get() / 50.0).clamp(0.0, 1.0);
        if veil > 0.0 {
            let (solid, clear) = (t.layer.gamma_multiply(veil), Color32::TRANSPARENT);
            let mut mesh = egui::Mesh::default();
            for (y, color) in [(0.0, solid), (HEAD_H * 0.72, solid), (HEAD_H + 22.0, clear)] {
                mesh.colored_vertex(pos2(full.left(), full.top() + y), color);
                mesh.colored_vertex(pos2(full.right(), full.top() + y), color);
            }
            for i in [0, 2] {
                mesh.add_triangle(i, i + 1, i + 2);
                mesh.add_triangle(i + 2, i + 1, i + 3);
            }
            ui.painter().add(mesh);
        }
        // Clicks between its buttons don't reach what's behind.
        ui.interact(full, ui.id().with("top bar"), Sense::click());
        let logo = Rect::from_center_size(pos2(full.left() + m + 16.0, cy), vec2(32.0, 32.0));
        self.logo(ui, logo);

        ui.painter().text(pos2(logo.right() + 12.0, cy), Align2::LEFT_CENTER, "Rustcrosoft Store", semi(14.5), t.text);
        let x = logo.right() + 160.0;
        let mut right = full.right() - m;
        let round = |right: f32| Rect::from_min_size(pos2(right - 42.0, cy - 21.0), vec2(42.0, 42.0));

        // Search: a round button that opens into a box.
        let id = egui::Id::new("search");
        let focus = ui.ctx().memory(|m| m.has_focus(id));
        let open = focus || self.search_open || !self.query.is_empty();
        let grow = ui.ctx().animate_bool_with_time(id.with("open"), open, 0.16);
        if !open && grow == 0.0 {
            if round_btn(ui, round(right), "search", icon::SEARCH, "Search (Ctrl+F)", &t, false) {
                self.search_open = true;
                ui.ctx().memory_mut(|m| m.request_focus(id));
            }
            right -= 50.0;
        } else {
            let w = 42.0 + ((right - x - 180.0).clamp(160.0, 340.0) - 42.0) * grow;
            let box_ = Rect::from_min_max(pos2(right - w, cy - 21.0), pos2(right, cy + 21.0));
            let line = if focus { t.link } else { t.text.gamma_multiply(0.1) };
            let fill = t.text.gamma_multiply(0.12);
            ui.painter().rect(box_, CornerRadius::same(21), fill, Stroke::new(1.0_f32, line), StrokeKind::Inside);
            ui.painter().text(pos2(box_.left() + 21.0, cy), Align2::CENTER_CENTER, icon::SEARCH, reg(14.0), t.text);
            let hint = match self.browse.len() {
                0 => "Search".to_string(),
                n => format!("Search {} apps", group_digits(n)),
            };
            let room = (w - 58.0).max(1.0);
            let edit = egui::TextEdit::singleline(&mut self.query)
                .id(id)
                .hint_text(egui::RichText::new(hint).color(t.faint))
                .frame(egui::Frame::NONE)
                .font(reg(14.0))
                .text_color(t.text)
                .desired_width(room);
            let inner = Rect::from_min_size(pos2(box_.left() + 40.0, cy - 10.0), vec2(room, 20.0));
            let resp = ui.put(inner, edit);
            if resp.changed() {
                self.on_query_changed();
            }
            if resp.lost_focus() {
                self.search_open = false;
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.search_now();
                }
            }
            right = box_.left() - 8.0;
        }

        self.self_update_btn(ui, right, cy, actions);
    }

    /// Rustcrosoft Store's own update button, ending at `right`: a grey circle when there's
    /// nothing to update, a wide one when a new version is out. Returns where it starts.
    pub(crate) fn self_update_btn(&self, ui: &Ui, right: f32, cy: f32, actions: &mut Vec<Action>) -> f32 {
        let t = self.t;
        match &self.self_update {
            SelfUpdate::Available(rel) => {
                let r = Rect::from_min_max(pos2(right - 128.0, cy - 18.0), pos2(right, cy + 18.0));
                if btn(ui, r, "self-update", &format!("Update to {}", rel.version), Kind::Accent, &t) {
                    actions.push(Action::UpdateSelf);
                }
                r.left() - 8.0
            }
            SelfUpdate::Installing => {
                let f = *self.self_progress.lock().unwrap();
                let r = Rect::from_min_max(pos2(right - 128.0, cy - 18.0), pos2(right, cy + 18.0));
                btn(ui, r, "self-update", &format!("Downloading {}%", (f * 100.0).round() as u32), Kind::Disabled, &t);
                let bar = Rect::from_min_max(pos2(r.left() + 16.0, r.bottom() - 6.0), pos2(r.right() - 16.0, r.bottom() - 3.0));
                ui.painter().rect_filled(bar, CornerRadius::same(2), t.divider);
                ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * f), CornerRadius::same(2), t.link);
                r.left() - 8.0
            }
            state => {
                let r = Rect::from_min_size(pos2(right - 42.0, cy - 21.0), vec2(42.0, 42.0));
                let checking = *state == SelfUpdate::Checking;
                let tip = if checking { "Checking for a new version…" } else { "Rustcrosoft Store is up to date" };
                let quiet = T { weak: t.faint, ..t };
                let hit = if t.ms {
                    ms::flat_btn(ui, r.shrink(4.0), "self-update", icon::UPDATES, tip, t.faint, &t)
                } else {
                    round_btn(ui, r, "self-update", icon::UPDATES, tip, &quiet, false)
                };
                if hit && !checking {
                    actions.push(Action::CheckSelf);
                }
                r.left() - 8.0
            }
        }
    }

    /// The menu floating at the bottom of the window.
    pub(crate) fn menu(&self, ctx: &egui::Context, full: Rect, actions: &mut Vec<Action>) {
        let t = self.t;
        let is = |p: &Page| std::mem::discriminant(p) == std::mem::discriminant(&self.page);
        let updates = match self.updates.len() {
            0 => "Updates".to_string(),
            n => format!("Updates {n}"),
        };
        let items = [
            (icon::HOME, "Home".to_string(), Page::Home),
            (icon::APPS, "Apps".into(), Page::Apps),
            (icon::LIBRARY, "Library".into(), Page::Library),
            (icon::UPDATES, updates, Page::Updates),
            (icon::SETTINGS, "Settings".into(), Page::Settings),
        ];
        const PAD: f32 = 18.0;
        let p = ctx.layer_painter(egui::LayerId::background());
        let widths: Vec<f32> = items
            .iter()
            .map(|(_, l, _)| p.layout_no_wrap(l.clone(), semi(14.0), t.text).size().x + 26.0 + PAD * 2.0)
            .collect();
        let w = widths.iter().sum::<f32>() + 4.0 * (items.len() - 1) as f32 + 16.0;
        let bar = Rect::from_min_size(pos2(full.center().x - w / 2.0, full.bottom() - 14.0 - MENU_H), vec2(w, MENU_H));
        // Just as big as the bar: whatever it covers gets no clicks and no scrolling.
        let area = egui::Area::new(egui::Id::new("menu")).order(egui::Order::Middle).fixed_pos(bar.min);
        area.constrain(false).show(ctx, |ui| {
            // The bar's shadow lies outside of it.
            ui.set_clip_rect(full);
            // Takes the clicks between the items, so they don't reach the page behind.
            ui.allocate_rect(bar, Sense::click());
            let corner = CornerRadius::same((MENU_H / 2.0) as u8);
            let s = Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if self.light { 40 } else { 110 }) };
            ui.painter().add(s.as_shape(bar, corner));
            let fill = if self.light { t.card } else { Color32::from_rgb(27, 33, 45) };
            ui.painter().rect(bar, corner, fill, Stroke::new(1.0_f32, t.stroke), StrokeKind::Inside);
            let mut x = bar.left() + 8.0;
            for ((glyph, label, page), w) in items.into_iter().zip(widths) {
                let r = Rect::from_min_size(pos2(x, bar.top() + 8.0), vec2(w, MENU_H - 16.0));
                let on = is(&page);
                let resp = ui.interact(r, ui.id().with(glyph), Sense::click());
                let color = if on { t.on_accent } else if resp.hovered() { t.text } else { t.weak };
                if on {
                    ui.painter().rect_filled(r, CornerRadius::same((r.height() / 2.0) as u8), t.accent);
                }
                ui.painter().text(pos2(x + PAD + 8.0, r.center().y), Align2::CENTER_CENTER, glyph, reg(15.0), color);
                let font = if on { semi(14.0) } else { reg(14.0) };
                ui.painter().text(pos2(x + PAD + 26.0, r.center().y), Align2::LEFT_CENTER, label, font, color);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    actions.push(Action::Go(page));
                }
                x += w + 4.0;
            }
        });
    }

    /// What just happened ("Discord installed"), in a small bar at the bottom.
    pub(crate) fn toast(&self, ctx: &egui::Context, full: Rect) {
        if self.status.is_empty() {
            return;
        }
        let t = self.t;
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("toast")));
        let color = if self.status_ok { t.text } else { Color32::from_rgb(232, 84, 96) };
        let mut job = LayoutJob::single_section(self.status.clone(), TextFormat::simple(reg(13.5), color));
        job.wrap = TextWrapping { max_width: full.width() * 0.6, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
        let g = p.layout_job(job);
        let up = if t.ms { 40.0 } else { 104.0 };
        let r = Rect::from_center_size(pos2(full.center().x, full.bottom() - up), g.size() + vec2(40.0, 22.0));
        let corner = t.corner((r.height() / 2.0) as u8, 6);
        p.rect(r, corner, t.card_hover, Stroke::new(1.0_f32, t.stroke), StrokeKind::Inside);
        p.galley(r.center() - g.size() / 2.0, g, color);
    }

    /// Whether the pointer rests on something: not while the page glides by under it, and
    /// not through the top bar.
    pub(crate) fn pointing(&self, ui: &Ui, rect: Rect) -> bool {
        let below = ui.ctx().pointer_latest_pos().is_some_and(|p| self.t.ms || p.y > ui.ctx().content_rect().top() + HEAD_H);
        self.scroll_left == 0.0 && below && ui.rect_contains_pointer(rect)
    }

    // ---------- home ----------

    /// Where the stage is between its apps: 2.5 is halfway from the third to the fourth.
    fn stage_at(&self, ctx: &egui::Context) -> f32 {
        let pos = ctx.animate_value_with_time(egui::Id::new("stage"), self.featured as f32, 0.42);
        let (i, f) = (pos.floor(), pos - pos.floor());
        i + f * f * (3.0 - 2.0 * f)
    }

    /// Slides the next featured app in after a while, unless the pointer is on the stage.
    pub(crate) fn turn_stage(&mut self, focused: bool) {
        if self.stage_still || self.page != Page::Home || !focused || self.stage_hover.get() {
            self.stage_since = Instant::now();
            return;
        }
        let on = self.stage_since.elapsed();
        if on >= STAGE_TIME {
            self.featured += 1;
            self.stage_since = Instant::now();
        }
        self.ctx.request_repaint_after(STAGE_TIME.saturating_sub(on).max(Duration::from_millis(50)));
    }

    /// An app at full size: name and text at the left, its logo in the light at the right.
    /// Returns where its row of buttons starts.
    fn poster(&self, ui: &mut Ui, area: Rect, above: &str, name: &str, sub: &str, id: &str) -> Pos2 {
        let t = self.t;
        let m = side(area.width());
        let x = area.left() + m;
        let size = (area.width() * 0.215).clamp(150.0, 256.0);
        let full = Rect::from_min_size(area.min - vec2(0.0, HEAD_H), area.size());
        let c = logo_spot(full, 0.0);
        let logo = Rect::from_center_size(pos2(c.x, c.y), vec2(size, size));
        self.bare(ui, logo, name, id, icons::LARGE);
        let w = logo.left() - x - 24.0;
        let tint = mix(self.color_of(id), t.text, if self.light { 0.25 } else { 0.55 });
        text_at(ui, pos2(x, area.top() + 70.0), above, semi(14.0), tint, w, 1);
        let font = if name.chars().count() > 18 { 38.0 } else { 56.0 };
        text_at(ui, pos2(x, area.top() + 138.0 - font * 0.66), name, semi(font), t.text, w, 1);
        text_at(ui, pos2(x, area.top() + 189.0), sub, reg(17.0), t.weak, w, 1);
        pos2(x, area.top() + 226.0)
    }

    /// The featured app at the top of Home. They take turns.
    fn stage(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let w = ui.available_width();
        let (area, _) = ui.allocate_exact_size(vec2(w, POSTER_H), Sense::hover());
        self.stage_hover.set(ui.rect_contains_pointer(area));
        if !ui.is_rect_visible(area) {
            return;
        }
        let t = self.t;
        let pos = self.stage_at(ui.ctx());
        for i in pos.floor() as i64..=pos.ceil() as i64 {
            let off = i as f32 - pos;
            // One fades out before the next fades in.
            let shown = (1.0 - off.abs() * 2.0).clamp(0.0, 1.0);
            let Some(app) = catalog::find(featured_id(i)) else { continue };
            if shown == 0.0 {
                continue;
            }
            // A child of its own, so it takes no room from what comes below.
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).id_salt(("poster", i)));
            let ui = &mut child;
            {
                ui.multiply_opacity(shown);
                let at = self.poster(ui, area.translate(vec2(off * 90.0, 0.0)), "Staff pick", app.name, app.blurb, app.id);
                if self.busy.contains_key(&app.id.to_lowercase()) {
                    self.busy_ui(ui, Rect::from_min_size(at, vec2(300.0, 46.0)), app.id, &t, actions);
                    continue;
                }
                let pkg = AppRef::from_catalog(app);
                let (label, act) = self.main_action(&pkg);
                let label = if label == "Get" { "Install" } else { label };
                let b1 = Rect::from_min_size(at, vec2(102.0, 46.0));
                if art_btn(ui, b1, "go", label, act.is_some(), &t) {
                    actions.extend(act);
                }
                if art_btn(ui, b1.translate(vec2(112.0, 0.0)), "more", "Details", false, &t) {
                    actions.push(Action::Open(pkg));
                }
            }
        }
        // Dots to pick one, under the logo.
        let n = FEATURED.len() as i64;
        let now = self.featured.rem_euclid(n);
        let cx = logo_spot(area, 0.0).x;
        let mut x = cx - (n as f32 * 13.0 + 11.0) / 2.0;
        for i in 0..n {
            let on = i == now;
            let dw = if on { 18.0 } else { 6.0 };
            let r = Rect::from_min_size(pos2(x, area.bottom() - 26.0), vec2(dw, 6.0));
            let hit = ui.interact(r.expand(4.0), ui.id().with(("dot", i)), Sense::click());
            let a = if on { 0.9 } else if hit.hovered() { 0.6 } else { 0.28 };
            ui.painter().rect_filled(r, CornerRadius::same(3), t.text.gamma_multiply(a));
            if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                actions.push(Action::Featured(self.featured + i - now));
            }
            x += dw + 7.0;
        }
    }

    /// The one thing to do with an app now, and its button text.
    pub(crate) fn main_action(&self, a: &AppRef) -> (&'static str, Option<Action>) {
        match self.state_for(&a.id) {
            BtnState::Install => ("Get", Some(Action::Run(Verb::Install, a.package()))),
            BtnState::Update => ("Update", Some(Action::Run(Verb::Upgrade, a.package()))),
            BtnState::Installed => match self.openable.get(&a.id.to_lowercase()) {
                Some(app) => ("Open", Some(Action::Launch(app.clone()))),
                None => ("Installed", None),
            },
            BtnState::Busy(_) => ("", None),
        }
    }

    pub(crate) fn home(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        self.stage(ui, actions);
        let m = side(ui.available_width());
        page_frame(m).show(ui, |ui| {
            let list = |ids: &[&str]| ids.iter().filter_map(|id| catalog::find(id)).collect::<Vec<_>>();
            if self.section_header(ui, "Trending now", true) {
                actions.push(Action::SetCategory(Some(Category::Popular)));
                actions.push(Action::Go(Page::Apps));
            }
            ui.add_space(10.0);
            self.covers(ui, &list(PICKS), actions);
            ui.add_space(26.0);
            // Rows of covers and rows of small cards take turns.
            for (i, cat) in Category::ALL.into_iter().enumerate() {
                if self.section_header(ui, cat.title(), true) {
                    actions.push(Action::SetCategory(Some(cat)));
                    actions.push(Action::Go(Page::Apps));
                }
                ui.add_space(10.0);
                let apps: Vec<_> = CATALOG.iter().filter(|a| a.category == cat).collect();
                if i % 2 == 0 {
                    self.small_cards(ui, &apps, 2, actions);
                } else {
                    self.covers(ui, &apps, actions);
                }
                ui.add_space(26.0);
            }
        });
    }

    /// Section title with an optional "See all" link; returns true when the link is clicked.
    pub(crate) fn section_header(&self, ui: &mut Ui, title: &str, see_all: bool) -> bool {
        let t = self.t;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, title, semi(19.0), t.text);
        if !see_all {
            return false;
        }
        let r = Rect::from_min_max(pos2(rect.right() - 60.0, rect.top()), rect.max);
        let resp = ui.interact(r, ui.id().with(("seeall", title)), Sense::click());
        let color = if resp.hovered() { t.text } else { t.faint };
        ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, "See all", reg(13.5), color);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// One row of colorful covers, as many as fit.
    fn covers(&self, ui: &mut Ui, apps: &[&CatalogApp], actions: &mut Vec<Action>) {
        const GAP: f32 = 16.0;
        let w = ui.available_width();
        let n = (((w + GAP) / (165.0 + GAP)) as usize).max(2);
        let cw = (w - GAP * (n - 1) as f32) / n as f32;
        let (row, _) = ui.allocate_exact_size(vec2(w, cw + 50.0), Sense::hover());
        if !ui.is_rect_visible(row) {
            return;
        }
        for (i, a) in apps.iter().take(n).enumerate() {
            let min = pos2(row.left() + i as f32 * (cw + GAP), row.top());
            self.cover(ui, Rect::from_min_size(min, vec2(cw, row.height())), a, actions);
        }
    }

    /// A square cover in the app's color, with its name below. Pointing at it shows the
    /// Get or Open button; downloads show right on it.
    fn cover(&self, ui: &mut Ui, rect: Rect, a: &CatalogApp, actions: &mut Vec<Action>) {
        let t = self.t;
        let resp = ui.interact(rect, ui.id().with(("cover", a.id)), Sense::click());
        let over = self.pointing(ui, rect);
        let grow = ui.ctx().animate_bool_with_time(resp.id, over, 0.12);
        let square = Rect::from_min_size(rect.min, vec2(rect.width(), rect.width()));
        let art = square.expand(grow * 4.0);
        self.art(ui.painter(), art, 20.0, self.color_of(a.id));

        let busy = self.busy.contains_key(&a.id.to_lowercase());
        let lift = if busy { 12.0 } else { grow * 12.0 };
        let size = rect.width() * 0.485 + grow * 4.0;
        self.bare(ui, Rect::from_center_size(art.center() - vec2(0.0, lift), vec2(size, size)), a.name, a.id, icons::COVER);
        let mut used = false;
        if busy {
            // The download, right on the cover.
            let strip = art.with_min_y(art.bottom() - 46.0);
            let corner = CornerRadius { nw: 0, ne: 0, sw: 20, se: 20 };
            ui.painter().rect_filled(strip, corner, Color32::from_black_alpha(150));
            used = self.busy_ui(ui, strip.shrink2(vec2(14.0, 5.0)), a.id, &on_art(), actions);
        } else if over {
            let (label, act) = self.main_action(&AppRef::from_catalog(a));
            let w = pill_w(label) + 10.0;
            let r = Rect::from_center_size(pos2(art.center().x, art.bottom() - 24.0), vec2(w, 32.0));
            if act.is_some() && btn(ui, r, ("pill", a.id), label, Kind::Accent, &on_art()) {
                actions.extend(act);
                used = true;
            }
        }
        text_at(ui, pos2(rect.left(), square.bottom() + 11.0), a.name, semi(14.5), t.text, rect.width(), 1);
        text_at(ui, pos2(rect.left(), square.bottom() + 30.0), kind_of(a), reg(12.5), t.faint, rect.width(), 1);
        if !used && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.push(Action::Open(AppRef::from_catalog(a)));
        }
    }

    /// Small wide cards, two to four per row.
    pub(crate) fn small_cards(&self, ui: &mut Ui, apps: &[&CatalogApp], max_rows: usize, actions: &mut Vec<Action>) {
        let (w, n, h) = card_layout(ui.available_width(), self.t.ms);
        let cw = (w - GAP * (n - 1) as f32) / n as f32;
        // Whole rows only, when the list goes on elsewhere.
        let rows = if apps.len() >= n * max_rows { max_rows } else { apps.len().div_ceil(n) };
        let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * (h + GAP) - GAP), Sense::hover());
        for (i, a) in apps.iter().take(rows * n).enumerate() {
            let min = area.min + vec2((i % n) as f32 * (cw + GAP), (i / n) as f32 * (h + GAP));
            self.small_card(ui, Rect::from_min_size(min, vec2(cw, h)), a.name, a.blurb, a.id, &AppRef::from_catalog(a), actions);
        }
    }

    /// One small card: logo, name, a line below it, and the app's button.
    pub(crate) fn small_card(&self, ui: &Ui, r: Rect, name: &str, sub: &str, id: &str, app: &AppRef, actions: &mut Vec<Action>) {
        if !ui.is_rect_visible(r) {
            return;
        }
        let t = self.t;
        let resp = ui.interact(r, ui.id().with(("small", id)), Sense::click());
        let fill = if self.pointing(ui, r) { t.card_hover } else { t.card };
        let line = if self.light || t.ms { Stroke::new(1.0_f32, t.stroke) } else { Stroke::NONE };
        ui.painter().rect(r, t.corner(16, 6), fill, line, StrokeKind::Inside);
        let size = if t.ms { 52.0 } else { 44.0 };
        let tile = Rect::from_center_size(pos2(r.left() + 14.0 + size / 2.0, r.center().y), vec2(size, size));
        self.tile(ui, tile, name, id, icons::SMALL);
        let x = tile.right() + 13.0;
        let right = r.right() - 14.0;
        let y = r.center().y;
        let mut used = false;
        if self.busy.contains_key(&id.to_lowercase()) {
            text_at(ui, pos2(x, r.top() + 8.0), name, semi(13.5), t.text, right - x, 1);
            let at = Rect::from_min_max(pos2(x, r.top() + 29.0), pos2(right, r.bottom() - 6.0));
            used = self.busy_ui(ui, at, id, &t, actions);
        } else {
            let (label, act) = self.main_action(app);
            let w = pill_w(label);
            let b = Rect::from_min_size(pos2(right - w, y - 15.0), vec2(w, 30.0));
            if act.is_none() {
                ui.painter().text(b.right_center(), Align2::RIGHT_CENTER, label, reg(12.5), t.faint);
            } else if btn(ui, b, ("pill", id), label, Kind::Standard, &t) {
                actions.extend(act);
                used = true;
            }
            let tw = right - x - w - 8.0;
            text_at(ui, pos2(x, y - 20.0), name, semi(14.5), t.text, tw, 1);
            text_at(ui, pos2(x, y + 1.0), sub, reg(12.5), t.faint, tw, 1);
        }
        if !used && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.push(Action::Open(app.clone()));
        }
    }

    // ---------- an app's own page ----------

    pub(crate) fn detail(&self, ui: &mut Ui, a: &AppRef, actions: &mut Vec<Action>) {
        let t = self.t;
        let info = self.details.get(&a.id.to_lowercase());
        let get = |k: &str| -> Option<String> {
            let Some(Ok(v)) = info else { return None };
            v.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, b)| b.clone()).filter(|s| !s.is_empty())
        };
        let cat = catalog::find(&a.id);
        let publisher = get("Publisher").unwrap_or_else(|| a.publisher.clone());

        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), POSTER_H - 24.0), Sense::hover());
        let m = side(area.width());
        let sub = match cat {
            Some(c) => c.blurb.to_string(),
            None => get("Short Description").unwrap_or_default().lines().next().unwrap_or("").to_string(),
        };
        let sub = if sub.is_empty() { publisher.clone() } else { sub };
        let above = if publisher.is_empty() || publisher == sub { String::new() } else { publisher.clone() };
        let at = self.poster(ui, area, &above, &a.name, &sub, &a.id);
        let back = Rect::from_min_size(pos2(area.left() + m, area.top() + 14.0), vec2(42.0, 42.0));
        if round_btn(ui, back, "back", icon::BACK, "Back", &t, false) {
            actions.push(Action::Back);
        }

        // Buttons, left to right.
        let y = at.y;
        let mut bx = at.x;
        let mut place = |w: f32| {
            let r = Rect::from_min_size(pos2(bx, y), vec2(w, 46.0));
            bx += w + 10.0;
            r
        };
        let st = self.state_for(&a.id);
        if let BtnState::Busy(_) = st {
            self.busy_ui(ui, place(300.0), &a.id, &t, actions);
        } else {
            let (label, act) = self.main_action(a);
            let label = if label == "Get" { "Install" } else { label };
            if art_btn(ui, place(112.0), "d-go", label, act.is_some(), &t) {
                actions.extend(act);
            }
            if matches!(st, BtnState::Installed | BtnState::Update) && art_btn(ui, place(104.0), "d-un", "Uninstall", false, &t) {
                actions.push(Action::AskUninstall(a.package()));
            }
        }
        if let Some(home) = get("Homepage") {
            if art_btn(ui, place(96.0), "d-web", "Website", false, &t) {
                sys::open_url(&home);
            }
        }
        // Paid apps and purchases happen in the Microsoft Store itself.
        if a.source.eq_ignore_ascii_case("msstore") && art_btn(ui, place(150.0), "d-store", "Microsoft Store", false, &t) {
            sys::open_store(&a.id);
        }
        page_frame(m).show(ui, |ui| self.about(ui, a, info));
    }

    /// The description and facts under an app's poster.
    pub(crate) fn about(&self, ui: &mut Ui, a: &AppRef, info: Option<&Result<Vec<(String, String)>, String>>) {
        let t = self.t;
        let get = |k: &str| -> Option<String> {
            let Some(Ok(v)) = info else { return None };
            v.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, b)| b.clone()).filter(|s| !s.is_empty())
        };
        if info.is_none() {
            return loading(ui, &t, "Loading details…");
        }
        if let Some(Err(e)) = info {
            card_frame(&t).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new(e).size(14.0).color(t.weak));
            });
            return;
        }
        let title = |ui: &mut Ui, text: &str| {
            ui.label(egui::RichText::new(text).font(semi(17.0)).color(t.text));
            ui.add_space(8.0);
        };
        let about = |ui: &mut Ui| {
            let Some(desc) = get("Description").or_else(|| get("Short Description")) else { return };
            card_frame(&t).show(ui, |ui| {
                ui.set_width(ui.available_width());
                title(ui, "About");
                ui.add(egui::Label::new(egui::RichText::new(desc).size(14.0).color(t.weak)).wrap());
            });
        };
        let facts = |ui: &mut Ui| {
            card_frame(&t).show(ui, |ui| {
                ui.set_width(ui.available_width());
                title(ui, "Information");
                let fact = |ui: &mut Ui, k: &str, v: String| {
                    ui.label(egui::RichText::new(k).size(12.5).color(t.faint));
                    ui.add(egui::Label::new(egui::RichText::new(v).size(13.5).color(t.text)).wrap());
                    ui.add_space(5.0);
                };
                for k in ["Version", "Publisher", "Author", "License", "Homepage", "Release Date"] {
                    if let Some(v) = get(k) {
                        fact(ui, k, v);
                    }
                }
                fact(ui, "Package ID", a.id.clone());
                let src = if a.source == "msstore" { "Microsoft Store catalog" } else { "winget" };
                fact(ui, "Source", src.into());
            });
        };
        let has_about = get("Description").or_else(|| get("Short Description")).is_some();
        if has_about && ui.available_width() > 720.0 {
            let w = ui.available_width();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.vertical(|ui| {
                    ui.set_width(w - 336.0);
                    about(ui);
                });
                ui.vertical(|ui| {
                    ui.set_width(320.0);
                    facts(ui);
                });
            });
        } else {
            about(ui);
            ui.add_space(12.0);
            facts(ui);
        }
    }
}

/// The space around a page's content.
/// Space between small cards.
pub const GAP: f32 = 12.0;

/// For small cards across `w`: the width they take, how many fit in a row, and their height.
pub fn card_layout(w: f32, ms: bool) -> (f32, usize, f32) {
    if ms {
        return (w, (((w + GAP) / (296.0 + GAP)) as usize).max(2), 80.0);
    }
    let n = (((w + GAP) / (330.0 + GAP)) as usize).max(2);
    (w, n, 70.0)
}

pub fn page_frame(m: f32) -> egui::Frame {
    egui::Frame::new().inner_margin(Margin { left: m as i8, right: m as i8, top: 0, bottom: 104 })
}

pub fn margin(w: f32) -> f32 {
    side(w)
}

/// Where the big logo and the light behind it go, for a window at `full`.
fn logo_spot(full: Rect, scrolled: f32) -> Pos2 {
    pos2(full.left() + full.width() * 0.765, full.top() + 220.0 - scrolled)
}

fn featured_id(i: i64) -> &'static str {
    FEATURED[i.rem_euclid(FEATURED.len() as i64) as usize]
}

/// The largest size a picture can be drawn at and still look sharp.
fn sharp_size(ui: &Ui, tex: &egui::TextureHandle) -> f32 {
    tex.size()[0] as f32 / ui.ctx().pixels_per_point() * 1.4
}

/// A rounded colored square with the app's first letter, until its logo arrives and for
/// apps that have none.
fn letter_tile(ui: &Ui, rect: Rect, corner: CornerRadius, name: &str, id: &str) {
    let p = ui.painter();
    p.rect_filled(rect, corner, tile_color(id));
    let letter = name.chars().find(|c| c.is_alphanumeric()).map_or("?".into(), |c| c.to_uppercase().to_string());
    p.text(rect.center(), Align2::CENTER_CENTER, letter, semi(rect.height() * 0.44), Color32::WHITE);
}

/// A button next to a big logo: solid for the main one, see-through for the others.
fn art_btn(ui: &Ui, rect: Rect, salt: impl std::hash::Hash, label: &str, main: bool, t: &T) -> bool {
    let r = ui.interact(rect, ui.id().with(("art", salt)), Sense::click());
    let (fill, text) = if main {
        (if r.hovered() { mix(t.accent, t.layer, 0.14) } else { t.accent }, t.on_accent)
    } else {
        (t.text.gamma_multiply(if r.hovered() { 0.26 } else { 0.16 }), t.text)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(14), fill);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, semi(14.5), text);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn round_btn(ui: &Ui, rect: Rect, salt: &str, glyph: &str, tip: &str, t: &T, on: bool) -> bool {
    let r = ui.interact(rect, ui.id().with(("round", salt)), Sense::click());
    let a = if on { 0.2 } else if r.hovered() { 0.14 } else { 0.08 };
    ui.painter().circle_filled(rect.center(), rect.width() / 2.0, t.text.gamma_multiply(a));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, reg(15.0), if on { t.text } else { t.weak });
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
}
