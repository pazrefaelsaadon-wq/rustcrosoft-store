//! The second look of the store, picked in Settings: laid out like the Microsoft Store app of
//! Windows 11, with its rail, search box, tiled banner, covers and cards. The lists and
//! buttons are shared with the other look and change shape through `T::ms`.

use crate::look::GAP;
use crate::*;

const RAIL: f32 = 72.0;
const BAR: f32 = 52.0;
const MARGIN: f32 = 28.0;

const GAME_BANNERS: &[&str] = &["Valve.Steam", "Mojang.MinecraftLauncher", "EpicGames.EpicGamesLauncher", "GOG.Galaxy"];

/// The colors of Windows 11 apps, with Windows' own blue.
pub fn theme(light: bool) -> T {
    let c = Color32::from_rgb;
    if light {
        T {
            ms: true,
            bar: c(243, 243, 243),
            layer: c(249, 249, 249),
            card: Color32::WHITE,
            card_hover: c(246, 246, 246),
            stroke: c(229, 229, 229),
            divider: c(224, 224, 224),
            text: c(27, 27, 27),
            weak: c(93, 93, 93),
            faint: c(110, 110, 110),
            accent: c(0, 103, 192),
            on_accent: Color32::WHITE,
            link: c(0, 95, 184),
            soft: c(251, 251, 251),
        }
    } else {
        T {
            ms: true,
            bar: c(32, 32, 32),
            layer: c(39, 39, 39),
            card: c(50, 50, 50),
            card_hover: c(57, 57, 57),
            stroke: c(29, 29, 29),
            divider: c(66, 66, 66),
            text: Color32::WHITE,
            weak: c(207, 207, 207),
            faint: c(168, 168, 168),
            accent: c(76, 194, 255),
            on_accent: Color32::BLACK,
            link: c(96, 205, 255),
            soft: c(61, 61, 61),
        }
    }
}

fn frame(bottom: i8) -> egui::Frame {
    egui::Frame::new().inner_margin(Margin { left: MARGIN as i8, right: MARGIN as i8, top: 0, bottom })
}

impl App {
    /// The whole window in this look: bar on top, rail at the left, the page in the rest.
    pub(crate) fn draw_ms(&mut self, ui: &mut Ui, full: Rect, actions: &mut Vec<Action>) {
        let t = self.t;
        let area = Rect::from_min_max(full.min + vec2(RAIL, BAR), full.max);
        let p = ui.painter();
        p.rect_filled(full.with_max_y(area.top()), CornerRadius::ZERO, t.bar);
        p.rect_filled(Rect::from_min_max(pos2(full.left(), area.top()), pos2(area.left(), full.bottom())), CornerRadius::ZERO, t.bar);
        p.rect_filled(Rect::from_min_size(area.min, vec2(10.0, 10.0)), CornerRadius::ZERO, t.bar);
        p.rect_filled(area, CornerRadius { nw: 8, ne: 0, sw: 0, se: 0 }, t.layer);

        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.set_clip_rect(area);
            let out = egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(("ms", page_key(&self.page))).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                match self.page.clone() {
                    Page::Home => self.ms_home(ui, actions),
                    Page::Detail(a) => self.ms_detail(ui, &a, actions),
                    page => {
                        frame(40).show(ui, |ui| {
                            ui.add_space(if page == Page::Apps { 14.0 } else { 26.0 });
                            match page {
                                Page::Apps if self.category == Some(Category::Games) => self.ms_games(ui, actions),
                                Page::Apps => {
                                    self.banner(ui, "Apps", FEATURED, actions);
                                    ui.add_space(14.0);
                                    self.apps(ui, actions)
                                }
                                Page::Library => self.library(ui, actions),
                                Page::Updates => self.updates_page(ui, actions),
                                Page::Search => self.search_page(ui, actions),
                                _ => self.settings(ui, actions),
                            }
                        });
                    }
                }
            });
            self.scrolled.set(out.state.offset.y);
        });
        self.ms_bar(ui, full.with_max_y(area.top()), actions);
        self.ms_rail(ui, Rect::from_min_max(pos2(full.left(), area.top()), pos2(area.left(), full.bottom())), actions);
    }

    /// Back arrow, logo and name, search in the middle, update button and settings.
    fn ms_bar(&mut self, ui: &mut Ui, full: Rect, actions: &mut Vec<Action>) {
        let t = self.t;
        let cy = full.center().y;
        let mut x = full.left() + 16.0;
        if !self.history.is_empty() && self.page != Page::Home {
            let r = Rect::from_center_size(pos2(full.left() + 26.0, cy), vec2(36.0, 32.0));
            if flat_btn(ui, r, "back", icon::BACK, "Back", t.text, &t) {
                actions.push(Action::Back);
            }
            x = r.right() + 8.0;
        }
        self.logo(ui, Rect::from_center_size(pos2(x + 11.0, cy), vec2(22.0, 22.0)));
        ui.painter().text(pos2(x + 34.0, cy), Align2::LEFT_CENTER, "Rustcrosoft Store", reg(12.5), t.text);

        // Settings sits where the Microsoft Store has the account picture.
        let gear = Rect::from_center_size(pos2(full.right() - 32.0, cy), vec2(34.0, 34.0));
        let on = self.page == Page::Settings;
        if flat_btn(ui, gear, "settings", icon::SETTINGS, "Settings", if on { t.link } else { t.text }, &t) {
            actions.push(Action::Go(Page::Settings));
        }
        let left = self.self_update_btn(ui, gear.left() - 8.0, cy, actions);

        let w = (full.width() * 0.47).clamp(220.0, 560.0);
        let mut box_ = Rect::from_center_size(pos2(full.center().x, cy), vec2(w, 34.0));
        box_.min.x = box_.min.x.max(x + 158.0);
        box_.max.x = box_.max.x.min(left - 8.0);
        let id = egui::Id::new("search");
        let focus = ui.ctx().memory(|m| m.has_focus(id));
        let p = ui.painter();
        p.rect(box_, CornerRadius::same(4), t.soft, Stroke::new(1.0_f32, t.divider), StrokeKind::Inside);
        // The line under a text box turns blue and thicker while typing.
        let (h, color) = if focus { (2.0, t.link) } else { (1.0, t.faint) };
        p.rect_filled(Rect::from_min_max(pos2(box_.left() + 2.0, box_.bottom() - h), pos2(box_.right() - 2.0, box_.bottom())), CornerRadius::same(1), color);
        p.text(pos2(box_.right() - 18.0, cy), Align2::CENTER_CENTER, icon::SEARCH, reg(13.0), t.weak);
        let room = (box_.width() - 48.0).max(1.0);
        let edit = egui::TextEdit::singleline(&mut self.query)
            .id(id)
            .hint_text(egui::RichText::new("Search apps, games and more").color(t.faint))
            .frame(egui::Frame::NONE)
            .font(reg(14.0))
            .text_color(t.text)
            .desired_width(room);
        let resp = ui.put(Rect::from_min_size(pos2(box_.left() + 12.0, cy - 10.0), vec2(room, 20.0)), edit);
        if resp.changed() {
            self.on_query_changed();
        }
        if resp.lost_focus() {
            self.search_open = false;
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.search_now();
            }
        }
    }

    /// The rail: places to browse on top, your own apps at the bottom.
    fn ms_rail(&self, ui: &Ui, full: Rect, actions: &mut Vec<Action>) {
        let games = self.page == Page::Apps && self.category == Some(Category::Games);
        let top = [
            (if self.page == Page::Home { icon::HOME_FULL } else { icon::HOME }, "Home", self.page == Page::Home),
            (icon::TILES, "Apps", self.page == Page::Apps && !games),
            (icon::GAMES, "Gaming", games),
        ];
        let step = vec2(0.0, 62.0);
        let first = Rect::from_min_size(full.min + vec2(4.0, 2.0), vec2(RAIL - 8.0, 58.0));
        for (i, (glyph, label, on)) in top.into_iter().enumerate() {
            if self.rail_item(ui, first.translate(step * i as f32), glyph, label, on, 0) {
                match i {
                    0 => actions.push(Action::Go(Page::Home)),
                    _ => {
                        actions.push(if i == 2 { Action::SetCategory(Some(Category::Games)) } else { Action::StoreTab });
                        actions.push(Action::Go(Page::Apps));
                    }
                }
            }
        }
        let last = first.translate(vec2(0.0, full.height() - 66.0));
        if self.rail_item(ui, last.translate(-step), icon::CLOUD, "Downloads", self.page == Page::Updates, self.updates.len()) {
            actions.push(Action::Go(Page::Updates));
        }
        if self.rail_item(ui, last, icon::LIBRARY, "Library", self.page == Page::Library, 0) {
            actions.push(Action::Go(Page::Library));
        }
    }

    /// Icon over a small label. The page you're on shows just a blue icon on a card, with a
    /// line at its left.
    fn rail_item(&self, ui: &Ui, r: Rect, glyph: &str, label: &str, on: bool, badge: usize) -> bool {
        let t = self.t;
        let resp = ui.interact(r, ui.id().with(("rail", label)), Sense::click());
        let p = ui.painter();
        if on || resp.hovered() {
            p.rect_filled(r, CornerRadius::same(5), if on { t.card } else { mix(t.bar, t.text, 0.05) });
        }
        let y = r.top() + if on { 29.0 } else { 22.0 };
        p.text(pos2(r.center().x, y), Align2::CENTER_CENTER, glyph, reg(20.0), if on { t.link } else { t.weak });
        if on {
            let line = Rect::from_center_size(pos2(r.left() + 1.5, r.center().y), vec2(3.0, 22.0));
            p.rect_filled(line, CornerRadius::same(2), t.link);
        } else {
            p.text(pos2(r.center().x, r.top() + 45.0), Align2::CENTER_CENTER, label, reg(11.0), t.weak);
        }
        if badge > 0 {
            let text = if badge > 99 { "99+".into() } else { badge.to_string() };
            let b = Rect::from_center_size(pos2(r.center().x + 14.0, y - 8.0), vec2(11.0 + 6.0 * text.len() as f32, 16.0));
            p.rect_filled(b, CornerRadius::same(8), t.accent);
            p.text(b.center(), Align2::CENTER_CENTER, text, semi(10.0), t.on_accent);
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    // ---------- home, apps and gaming ----------

    fn ms_home(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        frame(40).show(ui, |ui| {
            ui.add_space(14.0);
            self.banner(ui, "Home", FEATURED, actions);
            for cat in Category::ALL {
                let apps: Vec<_> = CATALOG.iter().filter(|a| a.category == cat).collect();
                match cat {
                    Category::Games => self.shelf(ui, cat.title(), cat, &apps, Shelf::Covers, actions),
                    Category::Create | Category::Developer => self.shelf(ui, cat.title(), cat, &apps, Shelf::Cards, actions),
                    _ => self.shelf(ui, cat.title(), cat, &apps, Shelf::Rows, actions),
                }
            }
        });
    }

    fn ms_games(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        self.banner(ui, "Gaming", GAME_BANNERS, actions);
        let games: Vec<_> = CATALOG.iter().filter(|a| a.category == Category::Games).collect();
        ui.add_space(20.0);
        self.section_header(ui, "Games and launchers", false);
        ui.add_space(8.0);
        let (w, n) = (ui.available_width(), games.len());
        let per = (((w + GAP) / (150.0 + GAP)) as usize).max(2);
        let size = Shelf::Covers.size(w, per);
        let (area, _) = ui.allocate_exact_size(vec2(w, n.div_ceil(per) as f32 * (size.y + GAP)), Sense::hover());
        for (i, a) in games.into_iter().enumerate() {
            let min = area.min + vec2((i % per) as f32 * (size.x + GAP), (i / per) as f32 * (size.y + GAP));
            self.tall_cover(ui, Rect::from_min_size(min, size), a, actions);
        }
    }

    /// The banner: one large picture that turns, and three smaller ones at its right.
    fn banner(&self, ui: &mut Ui, title: &str, ids: &'static [&'static str], actions: &mut Vec<Action>) {
        const H: f32 = 296.0;
        let w = ui.available_width();
        let (area, _) = ui.allocate_exact_size(vec2(w, H + 22.0), Sense::hover());
        self.stage_hover.set(ui.rect_contains_pointer(area));
        if !ui.is_rect_visible(area) {
            return;
        }
        let area = area.with_max_y(area.top() + H);
        let app = |i: i64| catalog::find(ids[(self.featured + i).rem_euclid(ids.len() as i64) as usize]);
        let side = w > 720.0;
        let big = if side { area.with_max_x(area.left() + (w * 0.6).round()) } else { area };
        if let Some(a) = app(0) {
            self.panel(ui, big, a, true, actions);
        }
        ui.painter().text(big.min + vec2(28.0, 24.0), Align2::LEFT_TOP, title, semi(20.0), Color32::WHITE);
        if side {
            let right = area.with_min_x(big.right() + GAP);
            let upper = right.with_max_y(right.top() + (H - GAP) * 0.66);
            let half = (right.width() - GAP) / 2.0;
            let lower = Rect::from_min_size(pos2(right.left(), upper.bottom() + GAP), vec2(half, right.bottom() - upper.bottom() - GAP));
            for (i, r) in [upper, lower, lower.translate(vec2(half + GAP, 0.0))].into_iter().enumerate() {
                if let Some(a) = app(i as i64 + 1) {
                    self.panel(ui, r, a, false, actions);
                }
            }
        }
        // The dots under the large one.
        let n = ids.len() as i64;
        for i in 0..n {
            let c = pos2(big.center().x + (i as f32 - (n - 1) as f32 / 2.0) * 13.0, area.bottom() + 14.0);
            let hit = ui.interact(Rect::from_center_size(c, vec2(13.0, 16.0)), ui.id().with(("ms dot", i)), Sense::click());
            let on = i == self.featured.rem_euclid(n);
            let color = if on || hit.hovered() { self.t.text } else { self.t.faint };
            ui.painter().circle_filled(c, if on { 3.0 } else { 2.0 }, color);
            if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                actions.push(Action::Featured(self.featured - self.featured.rem_euclid(n) + i));
            }
        }
    }

    /// One picture of the banner: the app's color and logo, its name, and for the large one
    /// a line about it and a button.
    fn panel(&self, ui: &Ui, r: Rect, a: &'static CatalogApp, big: bool, actions: &mut Vec<Action>) {
        let resp = ui.interact(r, ui.id().with(("panel", a.id)), Sense::click());
        self.art(ui.painter(), r, 8.0, self.color_of(a.id));
        let white = Color32::WHITE;
        let (px, x) = (r.height().min(200.0), r.left() + if big { 28.0 } else { 16.0 });
        if big {
            let at = pos2(r.right() - r.width() * 0.24, r.center().y);
            let size = (r.width() * 0.29).min(168.0);
            self.bare(ui, Rect::from_center_size(at, vec2(size, size)), a.name, a.id, icons::LARGE);
            let tw = r.width() * 0.54;
            text_at(ui, pos2(x, r.top() + 122.0), a.name, semi(27.0), white, tw, 1);
            text_at(ui, pos2(x, r.top() + 162.0), a.blurb, reg(14.0), Color32::from_white_alpha(215), tw, 2);
            let b = Rect::from_min_size(pos2(x, r.top() + 212.0), vec2(128.0, 34.0));
            ui.painter().rect(b, CornerRadius::same(4), Color32::from_black_alpha(if resp.hovered() { 90 } else { 60 }), Stroke::new(1.0_f32, Color32::from_white_alpha(50)), StrokeKind::Inside);
            ui.painter().text(b.center(), Align2::CENTER_CENTER, format!("{}   See details", icon::CHEVRON), reg(13.5), white);
        } else {
            let wide = r.height() > 130.0;
            let size = if wide { px * 0.5 } else { r.height() * 0.46 };
            let at = if wide { pos2(r.right() - size * 0.5 - 28.0, r.center().y) } else { pos2(r.right() - size * 0.5 - 14.0, r.top() + size * 0.5 + 12.0) };
            self.bare(ui, Rect::from_center_size(at, vec2(size, size)), a.name, a.id, icons::COVER);
            let y = r.bottom() - if wide { 54.0 } else { 30.0 };
            text_at(ui, pos2(x, y), a.name, semi(if wide { 18.0 } else { 13.0 }), white, r.width() - 32.0, 1);
            if wide {
                text_at(ui, pos2(x, y + 25.0), a.blurb, reg(12.5), Color32::from_white_alpha(205), r.width() - 32.0, 1);
            }
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.push(Action::Open(AppRef::from_catalog(a)));
        }
    }

    /// A titled row of apps with arrows that turn to the next ones.
    fn shelf(&self, ui: &mut Ui, title: &str, cat: Category, apps: &[&CatalogApp], kind: Shelf, actions: &mut Vec<Action>) {
        let t = self.t;
        ui.add_space(20.0);
        let w = ui.available_width();
        let (head, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
        let g = ui.painter().layout_no_wrap(title.into(), semi(17.0), t.text);
        let link = Rect::from_min_size(head.min, vec2(g.size().x + 26.0, 30.0));
        ui.painter().galley(pos2(head.left(), head.center().y - g.size().y / 2.0), g, t.text);
        ui.painter().text(pos2(link.right() - 6.0, head.center().y + 1.0), Align2::RIGHT_CENTER, icon::CHEVRON, reg(11.0), t.link);
        let resp = ui.interact(link, ui.id().with(("shelf", title)), Sense::click());
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.push(Action::SetCategory(Some(cat)));
            actions.push(Action::Go(Page::Apps));
        }

        let per = kind.per_row(w);
        let shown = per * kind.rows();
        let id = ui.id().with(("shelf at", title));
        // Stays in range when the window grows.
        let last = apps.len().saturating_sub(shown).div_ceil(kind.rows()) * kind.rows();
        let mut from = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0).min(last);
        for (i, (glyph, can)) in [(icon::LEFT, from > 0), (icon::RIGHT, from < last)].into_iter().enumerate() {
            let r = Rect::from_center_size(pos2(head.right() - 42.0 + i as f32 * 30.0, head.center().y), vec2(24.0, 24.0));
            let resp = ui.interact(r, id.with(i), if can { Sense::click() } else { Sense::hover() });
            if can {
                let fill = if resp.hovered() { t.card_hover } else { t.card };
                ui.painter().circle(r.center(), 12.0, fill, Stroke::new(1.0_f32, t.divider));
            }
            ui.painter().text(r.center(), Align2::CENTER_CENTER, glyph, reg(8.0), if can { t.text } else { t.divider });
            if can && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                from = if i == 0 { from.saturating_sub(shown) } else { (from + shown).min(last) };
                ui.data_mut(|d| d.insert_temp(id, from));
            }
        }
        ui.add_space(4.0);
        let apps = &apps[from..(from + shown).min(apps.len())];
        if let Shelf::Rows = kind {
            return self.small_cards(ui, apps, kind.rows(), actions);
        }
        let size = kind.size(w, per);
        let (row, _) = ui.allocate_exact_size(vec2(w, size.y), Sense::hover());
        if !ui.is_rect_visible(row) {
            return;
        }
        for (i, a) in apps.iter().enumerate() {
            let r = Rect::from_min_size(row.min + vec2(i as f32 * (size.x + GAP), 0.0), size);
            match kind {
                Shelf::Covers => self.tall_cover(ui, r, a, actions),
                _ => self.top_card(ui, r, a, actions),
            }
        }
    }

    /// A tall game cover: logo in the app's color, name and button at the bottom.
    fn tall_cover(&self, ui: &Ui, r: Rect, a: &CatalogApp, actions: &mut Vec<Action>) {
        if !ui.is_rect_visible(r) {
            return;
        }
        let resp = ui.interact(r, ui.id().with(("tall", a.id)), Sense::click());
        self.art(ui.painter(), r, 8.0, self.color_of(a.id));
        let size = r.width() * 0.54;
        self.bare(ui, Rect::from_center_size(pos2(r.center().x, r.top() + r.height() * 0.36), vec2(size, size)), a.name, a.id, icons::COVER);
        let foot = r.with_min_y(r.bottom() - 76.0);
        ui.painter().rect_filled(foot, CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 }, Color32::from_black_alpha(95));
        text_at(ui, pos2(r.left() + 12.0, foot.top() + 10.0), a.name, semi(13.5), Color32::WHITE, r.width() - 24.0, 1);
        let t = T { weak: Color32::WHITE, divider: Color32::from_white_alpha(70), ..theme(false) };
        let at = Rect::from_min_max(pos2(r.left() + 12.0, foot.top() + 36.0), pos2(r.right() - 10.0, r.bottom() - 10.0));
        let used = self.end_btn(ui, at, a, &t, actions);
        if !used && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.push(Action::Open(AppRef::from_catalog(a)));
        }
    }

    /// A card with the logo on a tint of its color, and the name below.
    fn top_card(&self, ui: &Ui, r: Rect, a: &CatalogApp, actions: &mut Vec<Action>) {
        let t = self.t;
        let resp = ui.interact(r, ui.id().with(("top", a.id)), Sense::click());
        let fill = if self.pointing(ui, r) { t.card_hover } else { t.card };
        ui.painter().rect_filled(r, CornerRadius::same(6), fill);
        let head = r.with_max_y(r.top() + 104.0);
        let tint = mix(self.color_of(a.id), t.card, if self.light { 0.76 } else { 0.55 });
        ui.painter().rect_filled(head, CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, tint);
        ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0_f32, t.stroke), StrokeKind::Inside);
        self.bare(ui, Rect::from_center_size(head.center(), vec2(64.0, 64.0)), a.name, a.id, icons::COVER);
        let x = r.left() + 12.0;
        text_at(ui, pos2(x, head.bottom() + 10.0), a.name, semi(13.5), t.text, r.width() - 24.0, 1);
        text_at(ui, pos2(x, head.bottom() + 30.0), a.blurb, reg(12.0), t.faint, r.width() - 24.0, 1);
        let at = Rect::from_min_max(pos2(x, r.bottom() - 38.0), pos2(r.right() - 10.0, r.bottom() - 10.0));
        let used = self.end_btn(ui, at, a, &t, actions);
        if !used && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.push(Action::Open(AppRef::from_catalog(a)));
        }
    }

    /// The small button at the right end of `at`, or the download filling it.
    fn end_btn(&self, ui: &Ui, at: Rect, a: &CatalogApp, t: &T, actions: &mut Vec<Action>) -> bool {
        if self.busy.contains_key(&a.id.to_lowercase()) {
            return self.busy_ui(ui, at, a.id, t, actions);
        }
        let (label, act) = self.main_action(&AppRef::from_catalog(a));
        if act.is_none() {
            ui.painter().text(at.right_center(), Align2::RIGHT_CENTER, label, reg(12.0), t.weak);
            return false;
        }
        let w = if label == "Update" { 68.0 } else { 54.0 };
        let hit = btn(ui, at.with_min_x(at.right() - w), ("end", a.id), label, Kind::Standard, t);
        if hit {
            actions.extend(act);
        }
        hit
    }

    // ---------- an app's own page ----------

    fn ms_detail(&self, ui: &mut Ui, a: &AppRef, actions: &mut Vec<Action>) {
        const H: f32 = 306.0;
        let t = self.t;
        let info = self.details.get(&a.id.to_lowercase());
        let get = |k: &str| -> Option<String> {
            let Some(Ok(v)) = info else { return None };
            v.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, b)| b.clone()).filter(|s| !s.is_empty())
        };
        let cat = catalog::find(&a.id);
        let publisher = get("Publisher").unwrap_or_else(|| a.publisher.clone());
        let (top, _) = ui.allocate_exact_size(vec2(ui.available_width(), H), Sense::hover());
        // The app's color, strongest at the top right, runs out before the cards start.
        let c = self.color_of(&a.id);
        let k = if self.light { 0.42 } else { 0.62 };
        self.glow(ui.painter(), top, 0.0, pos2(top.right() - top.width() * 0.2, top.top() - 10.0), vec2(top.width() * 0.95, H), c.gamma_multiply(k));

        let w = (top.width() - 2.0 * MARGIN).min(900.0);
        let x = top.center().x - w / 2.0;
        let logo = Rect::from_min_size(pos2(x, top.top() + 52.0), vec2(88.0, 88.0));
        ui.painter().rect(logo, CornerRadius::same(8), t.card, Stroke::new(1.0_f32, t.stroke), StrokeKind::Inside);
        self.bare(ui, logo.shrink(10.0), &a.name, &a.id, icons::COVER);
        let (tx, tw) = (logo.right() + 22.0, w - 110.0);
        let mut y = logo.top() - 2.0;
        y += text_at(ui, pos2(tx, y), &a.name, semi(27.0), t.text, tw, 1) + 2.0;
        y += text_at(ui, pos2(tx, y), &publisher, reg(14.0), t.link, tw, 1) + 4.0;
        let kind = match (cat, a.source.eq_ignore_ascii_case("msstore")) {
            (Some(c), _) => c.category.short(),
            (None, true) => "Microsoft Store",
            _ => "App",
        };
        let kind = get("Version").filter(|v| v != "Unknown").map_or_else(|| kind.to_string(), |v| format!("{kind}   ·   {v}"));
        text_at(ui, pos2(tx, y), &kind, reg(12.5), t.weak, tw, 1);
        let blurb = match cat {
            Some(c) => c.blurb.to_string(),
            None => get("Short Description").or_else(|| get("Description")).unwrap_or_default().lines().next().unwrap_or("").to_string(),
        };
        text_at(ui, pos2(x, logo.bottom() + 20.0), &blurb, reg(14.0), t.text, w * 0.7, 2);

        let mut bx = x;
        let mut place = |w: f32| {
            let r = Rect::from_min_size(pos2(bx, top.top() + 220.0), vec2(w, 40.0));
            bx += w + 8.0;
            r
        };
        let st = self.state_for(&a.id);
        if let BtnState::Busy(_) = st {
            self.busy_ui(ui, place(330.0), &a.id, &t, actions);
        } else {
            let (label, act) = self.main_action(a);
            let label = if label == "Get" { "Install" } else { label };
            let kind = if act.is_some() { Kind::Accent } else { Kind::Disabled };
            if btn(ui, place(200.0), "ms go", label, kind, &t) {
                actions.extend(act);
            }
            if matches!(st, BtnState::Installed | BtnState::Update) && btn(ui, place(104.0), "ms un", "Uninstall", Kind::Standard, &t) {
                actions.push(Action::AskUninstall(a.package()));
            }
        }
        if let Some(home) = get("Homepage") {
            if btn(ui, place(96.0), "ms web", "Website", Kind::Standard, &t) {
                sys::open_url(&home);
            }
        }
        // Paid apps and purchases happen in the Microsoft Store itself.
        if a.source.eq_ignore_ascii_case("msstore") && btn(ui, place(180.0), "ms store", "Open in Microsoft Store", Kind::Standard, &t) {
            sys::open_store(&a.id);
        }
        ui.horizontal(|ui| {
            ui.add_space(x - top.left());
            ui.vertical(|ui| {
                ui.set_width(w);
                self.about(ui, a, info);
                ui.add_space(40.0);
            });
        });
    }
}

/// How a shelf shows its apps.
#[derive(Clone, Copy)]
enum Shelf {
    /// Two rows of wide cards.
    Rows,
    /// Tall game covers.
    Covers,
    /// Cards with the logo on top.
    Cards,
}

impl Shelf {
    fn rows(self) -> usize {
        if let Shelf::Rows = self { 2 } else { 1 }
    }
    fn per_row(self, w: f32) -> usize {
        match self {
            Shelf::Rows => look::card_layout(w, true).1,
            Shelf::Covers => (((w + GAP) / (132.0 + GAP)) as usize).max(3),
            Shelf::Cards => (((w + GAP) / (158.0 + GAP)) as usize).max(3),
        }
    }
    fn size(self, w: f32, per: usize) -> egui::Vec2 {
        let cw = (w - GAP * (per - 1) as f32) / per as f32;
        vec2(cw, if let Shelf::Covers = self { (cw * 1.72).round() } else { 200.0 })
    }
}

/// A button that only shows its icon until pointed at.
pub fn flat_btn(ui: &Ui, r: Rect, salt: &str, glyph: &str, tip: &str, color: Color32, t: &T) -> bool {
    let resp = ui.interact(r, ui.id().with(("flat", salt)), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(4), mix(t.bar, t.text, 0.07));
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, glyph, reg(14.5), color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
}
