//! `rustcrosoft-store.exe --screenshots <folder>` draws each page off-screen and saves PNGs.
//! Used to make preview pictures; works because the renderer runs on the CPU.

use crate::{App, AppRef, Page};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::time::{Duration, Instant};

const W: usize = 1180;
const H: usize = 760;

pub fn run(dir: &str) {
    let _ = std::fs::create_dir_all(dir);
    let ctx = egui::Context::default();
    let mut app = App::new(ctx.clone());
    let mut renderer = EguiSoftwareRender::new(ColorFieldOrder::Rgba).with_caching(false);
    let mut buf = vec![[0u8, 0, 0, 255]; W * H];

    // Let the real installed / updates lists arrive.
    wait(&mut app, Duration::from_secs(240), |a| {
        !a.loading_installed && !a.loading_updates && !a.all_loading && !a.store_loading
    });

    let mut shot = |app: &mut App, name: &str| {
        for _ in 0..4 {
            frame(&ctx, app, &mut renderer, &mut buf);
        }
        while app.scroll_left != 0.0 {
            std::thread::sleep(Duration::from_millis(8));
            frame(&ctx, app, &mut renderer, &mut buf);
        }
        // Let the icons of the apps on screen arrive.
        let start = Instant::now();
        while app.icons_busy() && start.elapsed() < Duration::from_secs(40) {
            std::thread::sleep(Duration::from_millis(200));
            frame(&ctx, app, &mut renderer, &mut buf);
        }
        for _ in 0..2 {
            frame(&ctx, app, &mut renderer, &mut buf);
        }
        write_png(&format!("{dir}\\{name}.png"), W, H, &buf);
    };

    app.stage_still = true;
    app.featured = 0;
    app.set_ms(false);
    app.set_light(false);
    shot(&mut app, "1-home-dark");

    app.go(Page::Apps);
    shot(&mut app, "2-apps-store");

    app.store_tab = false;
    app.category = Some(crate::catalog::Category::Games);
    app.go(Page::Apps);
    shot(&mut app, "2-apps-gaming");

    app.category = None;
    shot(&mut app, "2-apps-all");

    // Installs in progress, as they look in a list, on a card and on the banner.
    use crate::{jobs::{Job, Stage}, winget::Verb};
    let paused = Job::still(Verb::Install, Stage::Downloading { done: 48_200_000, total: Some(114_000_000) });
    paused.toggle_pause();
    let ids: Vec<String> = app.all.iter().take(5).map(|e| e.id.to_lowercase()).collect();
    let jobs = [
        Job::still(Verb::Install, Stage::Downloading { done: 63_400_000, total: Some(98_700_000) }),
        paused,
        Job::still(Verb::Install, Stage::Waiting),
        Job::still(Verb::Upgrade, Stage::Installing),
        Job::still(Verb::Install, Stage::Store(0.37)),
    ];
    for (id, job) in ids.iter().zip(jobs) {
        app.busy.insert(id.clone(), std::sync::Arc::new(job));
    }
    shot(&mut app, "2-installing-list");
    for a in crate::catalog::CATALOG {
        let stage = Stage::Downloading { done: 63_400_000, total: Some(98_700_000) };
        app.busy.insert(a.id.to_lowercase(), std::sync::Arc::new(Job::still(Verb::Install, stage)));
    }
    app.go(Page::Home);
    shot(&mut app, "2-installing-home");
    app.busy.clear();

    app.go(Page::Library);
    shot(&mut app, "3-library");

    app.go(Page::Updates);
    shot(&mut app, "4-updates");

    app.query = "discord".into();
    app.search_now();
    wait(&mut app, Duration::from_secs(60), |a| a.search_pending == 0);
    shot(&mut app, "5-search");

    let obs = AppRef {
        id: "OBSProject.OBSStudio".into(),
        name: "OBS Studio".into(),
        publisher: "OBS Project".into(),
        source: "winget".into(),
    };
    app.go(Page::Detail(obs.clone()));
    wait(&mut app, Duration::from_secs(30), |a| !a.details_loading_any());
    shot(&mut app, "6-app-page");

    app.go(Page::Settings);
    shot(&mut app, "8-settings");
    app.query.clear();
    app.go(Page::Home);
    app.set_light(true);
    shot(&mut app, "7-home-light");

    app.set_ms(true);
    shot(&mut app, "m1-home-light");
    app.set_light(false);
    shot(&mut app, "m1-home");
    // The lower half of Home: let the page glide down.
    app.scroll_left = -560.0;
    shot(&mut app, "m1-home-low");
    app.store_tab = true;
    app.category = None;
    app.go(Page::Apps);
    shot(&mut app, "m2-apps");
    app.category = Some(crate::catalog::Category::Games);
    shot(&mut app, "m2-gaming");
    app.go(Page::Library);
    shot(&mut app, "m3-library");
    app.go(Page::Updates);
    shot(&mut app, "m4-downloads");
    app.go(Page::Detail(obs));
    shot(&mut app, "m6-app-page");
    app.set_light(true);
    shot(&mut app, "m6-app-page-light");
    app.go(Page::Settings);
    shot(&mut app, "m8-settings-light");
}

/// `--bench`: scrolls the Home and All apps pages at 150% scaling and prints frame times.
pub fn bench() -> String {
    let (pw, ph, ppp) = (1770usize, 1080usize, 1.5f32);
    let ctx = egui::Context::default();
    let mut app = App::new(ctx.clone());
    wait(&mut app, Duration::from_secs(60), |a| !a.all_loading && !a.loading_installed);
    let mut r = EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(false);
    let mut buf = vec![[0u8, 0, 0, 255]; pw * ph];
    let mut report = String::new();
    let pages = [(false, Page::Home), (false, Page::Apps), (true, Page::Home), (true, Page::Apps)];
    for (ms, page) in pages {
        app.set_ms(ms);
        app.go(page.clone());
        let (mut ui_ms, mut px_ms) = (Vec::new(), Vec::new());
        let (mut before, mut moved) = (Vec::new(), 0);
        for f in 0..130 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(pw as f32 / ppp, ph as f32 / ppp))),
                focused: true,
                ..Default::default()
            };
            input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
            input.events.push(egui::Event::PointerMoved(egui::pos2(600.0, 400.0)));
            // A notch of the wheel every 8 frames: down, then back up.
            if f >= 10 && f % 8 == 0 {
                let dy = if f < 70 { -1.0 } else { 1.0 };
                input.events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, dy),
                    phase: egui::TouchPhase::Move,
                    modifiers: Default::default(),
                });
            }
            let t0 = Instant::now();
            let out = ctx.run_ui(input, |ui| app.draw(ui));
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            let t1 = Instant::now();
            let mut target = BufferMutRef::new(&mut buf, pw, ph);
            target.data.fill([0; 4]);
            r.render(&mut target, &prims, &out.textures_delta, out.pixels_per_point);
            let t2 = Instant::now();
            moved += (f >= 10 && before != buf) as usize;
            before.clone_from(&buf);
            // Like the real window, about 60 frames a second.
            std::thread::sleep(Duration::from_millis(16).saturating_sub(t2 - t0));
            if f >= 10 {
                ui_ms.push((t1 - t0).as_secs_f64() * 1000.0);
                px_ms.push((t2 - t1).as_secs_f64() * 1000.0);
            }
        }
        let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let max = |v: &[f64]| v.iter().cloned().fold(0.0, f64::max);
        report.push_str(&format!(
            "{:?}: {moved} of 120 frames moved, layout {:.1} ms avg / {:.1} max, pixels {:.1} ms avg / {:.1} max\n",
            crate::page_key(&page),
            avg(&ui_ms),
            max(&ui_ms),
            avg(&px_ms),
            max(&px_ms)
        ));
    }
    report
}

fn wait(app: &mut App, max: Duration, done: impl Fn(&App) -> bool) {
    let start = Instant::now();
    loop {
        app.handle_messages();
        if done(app) || start.elapsed() > max {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn frame(ctx: &egui::Context, app: &mut App, r: &mut EguiSoftwareRender, buf: &mut [[u8; 4]]) {
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(W as f32, H as f32))),
        focused: true,
        ..Default::default()
    };
    if app.scroll_left != 0.0 {
        // Only what's under the pointer scrolls.
        input.events.push(egui::Event::PointerMoved(egui::pos2(600.0, 400.0)));
    }
    let out = ctx.run_ui(input, |ui| app.draw(ui));
    let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
    for px in buf.iter_mut() {
        *px = [0, 0, 0, 255];
    }
    let mut target = BufferMutRef::new(buf, W, H);
    r.render(&mut target, &prims, &out.textures_delta, out.pixels_per_point);
}

// ---------- minimal PNG writer (uncompressed deflate) ----------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn write_png(path: &str, w: usize, h: usize, px: &[[u8; 4]]) {
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for y in 0..h {
        raw.push(0);
        for p in &px[y * w..(y + 1) * w] {
            raw.extend_from_slice(&[p[0], p[1], p[2], 255]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, c) in chunks.iter().enumerate() {
        z.push((i + 1 == chunks.len()) as u8);
        let len = c.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        png.extend_from_slice(&body);
        png.extend_from_slice(&crc32(&body).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    let _ = std::fs::write(path, png);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, Event, PointerButton, Pos2};

    /// Runs frames like the real window, with these events in the first one.
    fn play(ctx: &egui::Context, app: &mut App, time: &mut f64, events: Vec<Event>, frames: usize) {
        let mut events = Some(events);
        for _ in 0..frames {
            *time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(W as f32, H as f32))),
                focused: true,
                time: Some(*time),
                events: events.take().unwrap_or_default(),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| app.draw(ui));
        }
    }

    /// Clicks through the store the way a person would. Reads this PC's real app lists.
    #[test]
    #[ignore]
    fn live_clicks() {
        let ctx = egui::Context::default();
        let mut app = App::new(ctx.clone());
        app.set_ms(false);
        app.stage_still = true;
        app.featured = 0;
        wait(&mut app, Duration::from_secs(60), |a| !a.all_loading);
        let mut time = 0.0;
        play(&ctx, &mut app, &mut time, vec![], 4);
        let mut click = |app: &mut App, x: f32, y: f32| {
            let at = pos2(x, y);
            let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            play(&ctx, app, &mut time, vec![Event::PointerMoved(at)], 3);
            play(&ctx, app, &mut time, vec![press(true)], 1);
            play(&ctx, app, &mut time, vec![press(false)], 12);
        };
        // The menu at the bottom: Apps, Library, Updates, Settings, Home.
        for (x, page) in [(460.0, Page::Apps), (565.0, Page::Library), (688.0, Page::Updates), (815.0, Page::Settings), (360.0, Page::Home)] {
            click(&mut app, x, H as f32 - 41.0);
            assert_eq!(app.page, page);
        }
        // The dots switch the big app.
        click(&mut app, 898.0, 391.0);
        assert!(app.featured > 0, "dot");
        // A cover opens the app's page, and the arrow goes back.
        click(&mut app, 690.0, 520.0);
        assert!(matches!(&app.page, Page::Detail(a) if a.id == "Telegram.TelegramDesktop"), "{:?}", app.page);
        click(&mut app, 57.0, 113.0);
        assert_eq!(app.page, Page::Home);
        // The round search button opens a box that's ready for typing.
        click(&mut app, 1123.0, 39.0);
        play(&ctx, &mut app, &mut time, vec![Event::Text("krita".into())], 3);
        assert_eq!(app.query, "krita");
        assert_eq!(app.page, Page::Search);
    }

    /// The same in the Microsoft Store look, and switching between the two in Settings.
    #[test]
    #[ignore]
    fn live_ms_clicks() {
        let before = crate::setting("look").unwrap_or_else(|| "rustcrosoft".into());
        let ctx = egui::Context::default();
        let mut app = App::new(ctx.clone());
        app.set_ms(true);
        app.stage_still = true;
        app.featured = 0;
        wait(&mut app, Duration::from_secs(60), |a| !a.all_loading);
        let mut time = 0.0;
        play(&ctx, &mut app, &mut time, vec![], 4);
        let mut click = |app: &mut App, x: f32, y: f32| {
            let at = pos2(x, y);
            let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            play(&ctx, app, &mut time, vec![Event::PointerMoved(at)], 3);
            play(&ctx, app, &mut time, vec![press(true)], 1);
            play(&ctx, app, &mut time, vec![press(false)], 12);
        };
        // The rail, and the gear at the top.
        for (y, page) in [(145.0, Page::Apps), (663.0, Page::Updates), (725.0, Page::Library), (207.0, Page::Apps), (83.0, Page::Home)] {
            click(&mut app, 36.0, y);
            assert_eq!(app.page, page);
            if y == 207.0 {
                assert_eq!(app.category, Some(crate::catalog::Category::Games));
            }
        }
        // A dot under the banner, then the banner itself, and back.
        click(&mut app, 409.0, 376.0);
        assert_eq!(app.featured, 2, "dot");
        click(&mut app, 300.0, 200.0);
        assert!(matches!(&app.page, Page::Detail(a) if a.id == "Mojang.MinecraftLauncher"), "{:?}", app.page);
        click(&mut app, 26.0, 26.0);
        assert_eq!(app.page, Page::Home);
        // The arrow brings the next popular apps; the first card is another app then.
        click(&mut app, 1140.0, 426.0);
        click(&mut app, 240.0, 480.0);
        assert!(matches!(&app.page, Page::Detail(a) if a.id != "Mozilla.Firefox"), "{:?}", app.page);
        // The search box is ready for typing.
        click(&mut app, 560.0, 26.0);
        play(&ctx, &mut app, &mut time, vec![Event::Text("krita".into())], 3);
        assert_eq!((app.query.as_str(), &app.page), ("krita", &Page::Search));
        app.query.clear();
        // To the store's own look and back, with the buttons in Settings.
        let mut click = |app: &mut App, x: f32, y: f32| {
            let at = pos2(x, y);
            let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            play(&ctx, app, &mut time, vec![Event::PointerMoved(at)], 3);
            play(&ctx, app, &mut time, vec![press(true)], 1);
            play(&ctx, app, &mut time, vec![press(false)], 12);
        };
        click(&mut app, 1148.0, 26.0);
        assert_eq!(app.page, Page::Settings);
        click(&mut app, 928.0, 649.0);
        let (own, saved) = (!app.t.ms, crate::setting("look"));
        click(&mut app, 1040.0, 671.0);
        let (back, saved2) = (app.t.ms, crate::setting("look"));
        crate::save_setting("look", &before);
        assert!(own && saved.as_deref() == Some("rustcrosoft"), "{own} {saved:?}");
        assert!(back && saved2.as_deref() == Some("microsoft"), "{back} {saved2:?}");
    }

    /// Saves frames while Home scrolls at 150% scaling, to look for drawing mistakes.
    /// Set RC_SCROLL_DIR to the folder for the pictures.
    #[test]
    #[ignore]
    fn live_scroll_pictures() {
        let Ok(dir) = std::env::var("RC_SCROLL_DIR") else { return };
        let (pw, ph, ppp) = (1770usize, 1140usize, 1.5f32);
        let ctx = egui::Context::default();
        let mut app = App::new(ctx.clone());
        app.set_ms(false);
        app.stage_still = true;
        app.featured = 0;
        wait(&mut app, Duration::from_secs(60), |a| !a.all_loading && !a.loading_installed);
        let mut r = EguiSoftwareRender::new(ColorFieldOrder::Rgba).with_caching(false);
        let mut buf = vec![[0u8, 0, 0, 255]; pw * ph];
        for f in 0..64 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(pw as f32 / ppp, ph as f32 / ppp))),
                focused: true,
                ..Default::default()
            };
            input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
            input.events.push(Event::PointerMoved(pos2(600.0, 400.0)));
            if f >= 8 && f % 8 == 0 {
                input.events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, -1.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Default::default(),
                });
            }
            let out = ctx.run_ui(input, |ui| app.draw(ui));
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            buf.fill([0, 0, 0, 255]);
            r.render(&mut BufferMutRef::new(&mut buf, pw, ph), &prims, &out.textures_delta, out.pixels_per_point);
            std::thread::sleep(Duration::from_millis(14));
            if f >= 7 && f % 4 == 3 {
                write_png(&format!("{dir}/f{f:02}.png"), pw, ph, &buf);
            }
        }
    }

    /// Scrolls every page in several ways and prints any frame that moves the wrong way.
    #[test]
    #[ignore]
    fn trace_scroll() {
        let ctx = egui::Context::default();
        let mut app = App::new(ctx.clone());
        wait(&mut app, Duration::from_secs(60), |a| !a.all_loading && !a.loading_installed);
        let mut time = 0.0;
        for page in [Page::Home, Page::Apps, Page::Library] {
            for (name, unit, size, every, flick) in [
                ("slow notches", egui::MouseWheelUnit::Line, 1.0, 30, 0),
                ("fast notches", egui::MouseWheelUnit::Line, 1.0, 4, 0),
                ("fine wheel", egui::MouseWheelUnit::Line, 0.125, 1, 0),
                ("touchpad", egui::MouseWheelUnit::Point, 7.0, 1, 0),
                ("stray tick back", egui::MouseWheelUnit::Line, 1.0, 5, 6),
            ] {
                for dir in [-1.0f32, 1.0] {
                    app.go(page.clone());
                    let mut last = 0.0f32;
                    let (mut back, mut sent, mut total) = (Vec::new(), 0, 0.0f32);
                    let mut start = 0.0;
                    for f in 0..150 {
                        time += 0.016;
                        let mut input = egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1180.0, 760.0))),
                            focused: true,
                            time: Some(time),
                            ..Default::default()
                        };
                        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.5);
                        input.events.push(Event::PointerMoved(pos2(600.0, 400.0)));
                        if f >= 5 && f < 100 && f % every == 0 {
                            sent += 1;
                            let sign = if flick > 0 && sent % flick == 0 { -0.3 } else { 1.0 };
                            input.events.push(Event::MouseWheel {
                                unit, delta: egui::vec2(0.0, dir * size * sign),
                                phase: egui::TouchPhase::Move, modifiers: Default::default(),
                            });
                        }
                        let _ = ctx.run_ui(input, |ui| app.draw(ui));
                        let now = app.scrolled.get();
                        if f == 4 { start = now; }
                        if f > 4 && (now - last) * -dir < -0.01 { back.push(format!("f{f}: {last:.1}->{now:.1}")); }
                        last = now;
                        total = now - start;
                        std::thread::sleep(Duration::from_millis(8));
                    }
                    assert!(back.is_empty(), "{name} on {:?}: {back:?}", crate::page_key(&page));
                    println!("{:8} {name:16} dir {dir:+} start {start:6.1} moved {total:8.1} back {:?}", crate::page_key(&page), back);
                }
            }
        }
    }

    /// Turning the wheel the other way for real still works.
    #[test]
    #[ignore]
    fn trace_turn() {
        let ctx = egui::Context::default();
        let mut app = App::new(ctx.clone());
        app.set_ms(false);
        app.stage_still = true;
        wait(&mut app, Duration::from_secs(60), |a| !a.all_loading && !a.loading_installed);
        let (mut time, mut top) = (0.0, 0.0f32);
        for f in 0..90 {
            time += 0.016;
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1180.0, 760.0))),
                focused: true,
                time: Some(time),
                ..Default::default()
            };
            input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.5);
            input.events.push(Event::PointerMoved(pos2(600.0, 400.0)));
            if f >= 5 && f % 5 == 0 && f < 70 {
                input.events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, if f < 45 { -1.0 } else { 1.0 }),
                    phase: egui::TouchPhase::Move,
                    modifiers: Default::default(),
                });
            }
            let _ = ctx.run_ui(input, |ui| app.draw(ui));
            top = top.max(app.scrolled.get());
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(top > 400.0 && app.scrolled.get() < top - 300.0);
    }
}
