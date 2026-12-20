//! App icons. Popular apps have one built into the exe (see build.rs). For every other
//! app the icon is downloaded once, when the app first comes near the screen, and kept on
//! disk afterwards: Store apps use their Store logo, other apps the best logo found by
//! tools/improve-logos.py, their website's icon or their GitHub picture. Apps on this PC
//! use the icon Windows shows for them.

use egui::{Color32, ColorImage};
use std::path::{Path, PathBuf};
use std::time::Duration;

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

pub fn bytes_for(id: &str) -> Option<&'static [u8]> {
    // Also matches variants such as Google.Chrome.EXE for Google.Chrome.
    let l = id.to_ascii_lowercase();
    ICONS
        .iter()
        .find(|(i, _)| {
            let i = i.to_ascii_lowercase();
            l == i || l.strip_prefix(&i).is_some_and(|rest| rest.starts_with('.'))
        })
        .map(|(_, b)| *b)
}

/// The sharp logo of an app that can be on the stage.
pub fn big(id: &str) -> Option<&'static [u8]> {
    BIG_ICONS.iter().find(|(i, _)| i.eq_ignore_ascii_case(id)).map(|(_, b)| *b)
}

/// A logo's main color, whether it fills its square up to the corners, and whether it's
/// almost black. `plain` is the color for logos without one.
pub fn study(img: &ColorImage, plain: Color32) -> (Color32, bool, bool) {
    let [w, h] = img.size;
    let mut bins = [[0.0f32; 4]; 12];
    let (mut light, mut solid) = (0.0, 0.0);
    for p in &img.pixels {
        if p.a() < 128 {
            continue;
        }
        let (r, g, b) = (p.r() as f32, p.g() as f32, p.b() as f32);
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        light += 0.3 * r + 0.59 * g + 0.11 * b;
        solid += 1.0;
        if hi - lo < 24.0 {
            continue;
        }
        let hue = egui::ecolor::Hsva::from_srgb([p.r(), p.g(), p.b()]).h;
        let weight = (hi - lo) / 255.0;
        let bin = &mut bins[((hue * 12.0) as usize).min(11)];
        for (sum, v) in bin.iter_mut().zip([r, g, b, 1.0]) {
            *sum += v * weight;
        }
    }
    let best = bins.iter().max_by(|a, b| a[3].total_cmp(&b[3])).unwrap();
    let color = if best[3] < solid * 0.03 {
        plain
    } else {
        let c = |i: usize| (best[i] / best[3]) as u8;
        let mut c = egui::ecolor::Hsva::from_srgb([c(0), c(1), c(2)]);
        // Orange logos get a violet stage: it suits the store better and sets them off.
        if (0.01..0.16).contains(&c.h) {
            c.h = 0.72;
        }
        c.s = c.s.clamp(0.55, 0.82);
        c.v = c.v.clamp(0.5, 0.8);
        c.into()
    };
    let near = |x: usize, y: usize| img.pixels[y * w + x].a() > 200;
    let (a, b) = (w / 40, h / 40);
    let full = w > 8 && h > 8 && near(a, b) && near(w - 1 - a, b) && near(a, h - 1 - b) && near(w - 1 - a, h - 1 - b);
    (color, full, solid > 0.0 && light / solid < 48.0)
}

pub fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let px = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::Rgb => px.chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => px.chunks(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        _ => return None,
    };
    Some(egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

/// Shrinks to at most `max` pixels wide, so each icon costs little memory. Every pixel of
/// the picture counts by how much of it falls into the new one, which keeps edges clean.
pub fn shrink(img: ColorImage, max: usize) -> ColorImage {
    let [w, h] = img.size;
    if w <= max && h <= max {
        return img;
    }
    let big = w.max(h);
    let (nw, nh) = ((w * max / big).max(1), (h * max / big).max(1));
    // For each new pixel: the old ones it covers, and how much of each.
    let parts = |old: usize, new: usize| -> Vec<Vec<(usize, f32)>> {
        let k = old as f32 / new as f32;
        (0..new)
            .map(|i| {
                let (a, b) = (i as f32 * k, (i + 1) as f32 * k);
                (a as usize..(b.ceil() as usize).min(old))
                    .map(|p| (p, ((p + 1) as f32).min(b) - (p as f32).max(a)))
                    .filter(|p| p.1 > 0.001)
                    .collect()
            })
            .collect()
    };
    let (xs, ys) = (parts(w, nw), parts(h, nh));
    let area = (w * h) as f32 / (nw * nh) as f32;
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in &ys {
        for x in &xs {
            let mut acc = [0.0f32; 4];
            for &(sy, fy) in y {
                for &(sx, fx) in x {
                    let c = img.pixels[sy * w + sx].to_array(); // premultiplied
                    for i in 0..4 {
                        acc[i] += c[i] as f32 * fx * fy;
                    }
                }
            }
            out.extend(acc.iter().map(|v| (v / area + 0.5) as u8));
        }
    }
    ColorImage::from_rgba_premultiplied([nw, nh], &out)
}

fn cache_dir() -> PathBuf {
    crate::winget::data_dir().unwrap_or_default().join("logos2")
}

fn file_stem(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+') { c.to_ascii_lowercase() } else { '_' })
        .collect()
}

/// Size icons are saved at, and the sizes they are kept in memory at: for lists, for covers,
/// and for the top of an app's page.
const SAVED: usize = 256;
pub const SMALL: usize = 64;
pub const COVER: usize = 128;
pub const LARGE: usize = SAVED;

/// The saved answer for an app, if there is one: Some(None) means it has no icon.
pub fn saved(id: &str, px: usize) -> Option<Option<ColorImage>> {
    let (dir, stem) = (cache_dir(), file_stem(id));
    // The app's own icon from this PC, or else the downloaded one.
    for name in [pc_file(id), format!("{stem}.png")] {
        if let Some(img) = std::fs::read(dir.join(name)).ok().and_then(|b| decode(&b)) {
            return Some(Some(shrink(img, px)));
        }
    }
    let age = std::fs::metadata(dir.join(format!("{stem}.none"))).ok()?.modified().ok()?.elapsed().unwrap_or_default();
    (age < Duration::from_secs(3 * 86400)).then_some(None)
}

fn pc_file(id: &str) -> String {
    format!("{}.pc.png", file_stem(id))
}

/// Saves the icons Windows has for installed apps (id, name, Start menu entry or ""), in a
/// short-lived process of its own because it loads a lot of Windows. Returns the ids of the
/// apps that got one.
pub fn from_pc(apps: Vec<(String, String, String)>) -> Vec<String> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    // A week-old answer is checked again, in case the app has a new icon.
    let fresh = |id: &str| {
        let m = std::fs::metadata(dir.join(format!("{}.pc", file_stem(id)))).and_then(|m| m.modified());
        m.is_ok_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(7 * 86400))
    };
    let todo: Vec<_> = apps.into_iter().filter(|(id, ..)| !fresh(id)).collect();
    let Ok(exe) = std::env::current_exe() else { return Vec::new() };
    if todo.is_empty() {
        return Vec::new();
    }
    let child = Command::new(exe)
        .arg("--pc-icons")
        .creation_flags(0x0800_0000) // no console window
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return Vec::new() };
    let ask: String = todo.iter().map(|(id, name, app)| format!("{id}\t{name}\t{app}\n")).collect();
    if let Some(mut to) = child.stdin.take() {
        std::thread::spawn(move || to.write_all(ask.as_bytes()));
    }
    let Ok(out) = child.wait_with_output() else { return Vec::new() };
    String::from_utf8_lossy(&out.stdout).lines().map(String::from).collect()
}

/// Windows draws some Store apps' logos small, on a large square in the PC's color. Cuts
/// most of that away, or drops the icon if a better one can be downloaded.
fn off_plate(img: ColorImage, id: &str) -> Option<ColorImage> {
    let [w, h] = img.size;
    let plate = img.pixels[0];
    let edge = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]));
    if plate.a() != 255 || edge.into_iter().any(|(x, y)| img.pixels[y * w + x] != plate) {
        return Some(img);
    }
    // How far the logo reaches from the middle.
    let reach = (0..w * h)
        .filter(|i| img.pixels[*i] != plate)
        .map(|i| (i % w).abs_diff(w / 2).max((i / w).abs_diff(h / 2)))
        .max()?;
    if reach * 10 > w * 4 {
        return Some(img);
    }
    if !id.contains('\\') {
        return None;
    }
    let half = (reach * 3 / 2).min(w.min(h) / 2);
    let mut cut = ColorImage::filled([half * 2, half * 2], plate);
    for y in 0..half * 2 {
        for x in 0..half * 2 {
            cut.pixels[y * half * 2 + x] = img.pixels[(y + h / 2 - half) * w + x + w / 2 - half];
        }
    }
    Some(cut)
}

/// `--pc-icons`: the other side of `from_pc`. Prints the id of every icon it saved.
pub fn save_pc_icons() {
    use std::io::{BufRead, Write};
    let dir = cache_dir();
    let windows = crate::sys::AppIcons::new(&dir);
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let mut f = line.split('\t');
        let (Some(id), Some(name), Some(app)) = (f.next(), f.next(), f.next()) else { continue };
        let img = windows.get(id, name, app).and_then(|i| off_plate(i, id)).and_then(|i| neat(i, None));
        let img = img.filter(|i| i.size[0] >= 32);
        if let Some(b) = img.as_ref().and_then(encode) {
            if std::fs::write(dir.join(pc_file(id)), b).is_ok() {
                let _ = writeln!(std::io::stdout(), "{id}");
            }
        }
        let _ = std::fs::write(dir.join(format!("{}.pc", file_stem(id))), b"");
    }
}

/// Microsoft Store ids look like 9NBLGGH4NNS1 or XP89DCGQ3K6VLD.
pub fn guess_source(id: &str) -> &'static str {
    let store_like = (12..=14).contains(&id.len())
        && (id.starts_with('9') || id.starts_with("XP"))
        && id.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    if store_like { "msstore" } else { "winget" }
}

/// Websites whose favicon is the host's, not the app's.
const SHARED_HOSTS: [&str; 8] = [
    "github.com", "gitlab.com", "sourceforge.net", "codeberg.org", "apps.microsoft.com",
    "www.microsoft.com", "learn.microsoft.com", "marketplace.visualstudio.com",
];

/// "app id <tab> website, =logo address or @GitHub account" and "store id <tab> logo address <tab> background colour", sorted
/// by id (made by the scripts in tools/). They stay in the exe file and are searched there,
/// so they cost next to no memory, and save starting winget for every icon.
static APP_SITES: &str = include_str!("../data/app-sites.tsv");
static STORE_LOGOS: &str = include_str!("../data/store-logos.tsv");

/// Finds the line for `key` in a sorted table and returns what follows the first tab.
fn look_up(table: &'static str, key: &str) -> Option<&'static str> {
    let bytes = table.as_bytes();
    let (mut lo, mut hi) = (0, bytes.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        let start = bytes[..mid].iter().rposition(|b| *b == b'\n').map_or(0, |p| p + 1);
        let end = bytes[mid..].iter().position(|b| *b == b'\n').map_or(bytes.len(), |p| mid + p);
        let (k, v) = table[start..end].split_once('\t')?;
        match k.as_bytes().cmp(key.as_bytes()) {
            std::cmp::Ordering::Equal => return Some(v),
            std::cmp::Ordering::Less => lo = end + 1,
            std::cmp::Ordering::Greater => hi = start,
        }
    }
    None
}

/// An icon to download, and the colour to put behind it.
#[derive(Clone, Debug, PartialEq)]
struct Logo {
    url: String,
    back: Option<[u8; 3]>,
}

impl Logo {
    /// The icon Google has saved for a website.
    fn site(host: &str) -> Self {
        let url = format!(
            "https://t3.gstatic.com/faviconV2?client=SOCIAL&type=FAVICON&fallback_opts=TYPE,SIZE,URL&url=http://{host}&size=128"
        );
        Logo { url, back: None }
    }
    /// The picture of a GitHub account.
    fn account(name: &str) -> Self {
        Logo { url: format!("https://github.com/{name}.png?size={SAVED}"), back: None }
    }
    /// A logo found by tools/improve-logos.py.
    fn exact(address: &str) -> Self {
        Logo { url: format!("https://{address}"), back: None }
    }
    /// A picture from the Microsoft Store, which can resize it for us.
    fn store(address: &str, colour: &str) -> Self {
        let address = address.trim_start_matches("https://").trim_start_matches("http://");
        let sep = if address.contains('?') { '&' } else { '?' };
        let hex = |i: usize| colour.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
        let back = (|| Some([hex(0)?, hex(2)?, hex(4)?]))().filter(|_| colour.len() == 6);
        Logo { url: format!("https://{address}{sep}w={SAVED}&h={SAVED}"), back }
    }
}

enum Find {
    Logo(Logo),
    Nothing,
    /// Not in the tables: an app that is newer than they are.
    Unknown,
}

fn find(id: &str) -> Find {
    let key = id.to_lowercase();
    if guess_source(id) == "msstore" {
        return match look_up(STORE_LOGOS, &key).and_then(|v| v.split_once('\t')) {
            Some((address, colour)) => Find::Logo(Logo::store(address, colour)),
            None => Find::Unknown,
        };
    }
    match look_up(APP_SITES, &key) {
        Some("-") => Find::Nothing,
        Some(v) if v.starts_with('=') => Find::Logo(Logo::exact(&v[1..])),
        Some(v) => Find::Logo(match v.strip_prefix('@') {
            Some(owner) => Logo::account(owner),
            None => Logo::site(v),
        }),
        None => Find::Unknown,
    }
}

/// Picks the best logo out of a Microsoft Store product page (JSON).
fn store_logo(json: &str) -> Option<Logo> {
    let mut best: Option<(u32, &str, &str)> = None;
    for part in json.split("\"ImageType\":\"").skip(1) {
        let part = &part[..part.find('}').unwrap_or(part.len())];
        let field = |name: &str| {
            let v = part.split_once(&format!("\"{name}\":"))?.1;
            v.trim_start_matches('"').split(['"', ',']).next()
        };
        let kind = part.split('"').next().unwrap_or("").to_ascii_lowercase();
        let size = |n: &str| field(n).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        let (w, h) = (size("Width"), size("Height"));
        if (kind != "logo" && kind != "tile") || w != h {
            continue;
        }
        // Lower is better: a logo that's sharp enough, then a sharp tile, then the largest.
        let rank = match kind.as_str() {
            "logo" if w >= 150 => w,
            _ if w >= 150 => 100_000 + w,
            _ => 1_000_000 - w,
        };
        let Some(url) = field("Url").filter(|u| !u.is_empty()) else { continue };
        if best.is_none_or(|(r, ..)| rank < r) {
            best = Some((rank, url, field("BackgroundColor").unwrap_or("")));
        }
    }
    best.map(|(_, url, colour)| Logo::store(url, colour.trim_start_matches('#')))
}

type Found<'a> = &'a mut dyn FnMut(&str, Option<ColorImage>);

/// Looks up and downloads the icons of several apps at once, calling `on` for each as it
/// arrives (None: it has no icon). Runs on a worker thread.
pub fn fetch(ids: &[String], on: Found) {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let (mut logos, mut store, mut other) = (Vec::new(), Vec::new(), Vec::new());
    for id in ids {
        match find(id) {
            Find::Logo(l) => logos.push((id.clone(), l)),
            Find::Nothing => on(id, None),
            Find::Unknown if guess_source(id) == "msstore" => store.push(id.clone()),
            Find::Unknown => other.push(id.clone()),
        }
    }
    for id in download(&dir, logos, on) {
        // The address in the table doesn't work any more: look the app up again.
        if guess_source(&id) == "msstore" {
            store.push(id)
        } else {
            other.push(id)
        }
    }

    // Store apps that aren't in the table: ask the Store for their pages, all at once.
    let pages: Vec<_> = store
        .iter()
        .map(|id| {
            let url = format!(
                "https://storeedgefd.dsx.mp.microsoft.com/v9.0/products/{id}?market=US&locale=en-us&deviceFamily=Windows.Desktop"
            );
            (url, dir.join(format!("{}.page", file_stem(id))))
        })
        .collect();
    let mut found = Vec::new();
    crate::web::download_all(&pages, &mut |i, code| {
        let logo = std::fs::read_to_string(&pages[i].1).ok().and_then(|t| store_logo(&t));
        let _ = std::fs::remove_file(&pages[i].1);
        match logo {
            Some(l) if code == 200 => found.push((store[i].clone(), l)),
            _ => finish(&dir, &store[i], None, code == 200 || code == 404, on),
        }
    });
    for id in download(&dir, found, on) {
        finish(&dir, &id, None, true, on);
    }

    // Brand new winget apps: winget knows their website.
    for id in other {
        let Ok(info) = crate::winget::details(&id, "winget") else {
            on(&id, None);
            continue;
        };
        let links: Vec<&String> = ["Homepage", "Publisher Url", "Purchase Url"]
            .iter()
            .filter_map(|k| info.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, u)| u))
            .collect();
        let site = links.iter().filter_map(|u| crate::web::host(u)).find(|h| {
            !SHARED_HOSTS.contains(&h.as_str())
                && !h.ends_with(".github.io")
                && h != "google.com"
                && !h.ends_with(".google.com")
        });
        let account = links.iter().find_map(|u| {
            let name = u.strip_prefix("https://github.com/")?.split(['/', '?', '#']).next()?;
            let ok = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            ok.then(|| Logo::account(name))
        });
        let mut left = vec![id];
        for logo in site.map(|h| Logo::site(&h)).into_iter().chain(account) {
            let Some(id) = left.pop() else { break };
            left = download(&dir, vec![(id, logo)], on);
        }
        for id in left {
            finish(&dir, &id, None, true, on);
        }
    }
}

/// Downloads and saves logos. Returns the apps whose address has no usable picture.
fn download(dir: &Path, logos: Vec<(String, Logo)>, on: Found) -> Vec<String> {
    let files: Vec<_> =
        logos.iter().map(|(id, l)| (l.url.clone(), dir.join(format!("{}.part", file_stem(id))))).collect();
    let mut bad = Vec::new();
    crate::web::download_all(&files, &mut |i, code| {
        let (id, logo) = &logos[i];
        let img = std::fs::read(&files[i].1).ok().filter(|_| code == 200).and_then(|b| tidy(&b, logo.back));
        let _ = std::fs::remove_file(&files[i].1);
        match img {
            Some(_) => finish(dir, id, img, true, on),
            None if matches!(code, 200 | 403 | 404 | 410) => bad.push(id.clone()),
            // No connection, or a busy server: nothing is learned, so nothing is remembered.
            None => on(id, None),
        }
    });
    bad
}

/// Saves the answer for an app and passes it on.
fn finish(dir: &Path, id: &str, img: Option<ColorImage>, remember: bool, on: Found) {
    let stem = file_stem(id);
    match &img {
        Some(i) => {
            if let Some(b) = encode(i) {
                let _ = std::fs::write(dir.join(format!("{stem}.png")), b);
            }
        }
        None if remember => {
            let _ = std::fs::write(dir.join(format!("{stem}.none")), b"");
        }
        None => {}
    }
    on(id, img.map(|i| shrink(i, SMALL)));
}

/// Makes a downloaded picture into a neat icon: trims empty edges, puts the app's colour
/// behind it, and rounds square corners.
fn tidy(bytes: &[u8], back: Option<[u8; 3]>) -> Option<ColorImage> {
    neat(decode(bytes).or_else(|| crate::sys::decode_picture(bytes))?, back)
}

/// GitHub draws a pattern of blocks for accounts without a picture. A letter says more.
fn is_pattern(img: &ColorImage) -> bool {
    let back = Color32::from_rgb(240, 240, 240);
    let Some(ink) = img.pixels.iter().find(|p| **p != back) else { return true };
    img.pixels[0] == back && img.pixels.iter().all(|p| *p == back || p == ink)
}

fn neat(img: ColorImage, back: Option<[u8; 3]>) -> Option<ColorImage> {
    if is_pattern(&img) {
        return None;
    }
    let [w, h] = img.size;
    let at = |x: usize, y: usize| img.pixels[y * w + x];
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if at(x, y).a() > 8 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    // Tiny icons look blurry blown up; a letter tile looks better.
    let side = x1.saturating_sub(x0).max(y1.saturating_sub(y0));
    if side < 24 {
        return None;
    }
    let solid = img.pixels.iter().all(|p| p.a() == 255);
    let mut square = ColorImage::filled([side, side], Color32::TRANSPARENT);
    let (ox, oy) = ((side - (x1 - x0)) / 2, (side - (y1 - y0)) / 2);
    for y in y0..y1 {
        for x in x0..x1 {
            square.pixels[(y - y0 + oy) * side + x - x0 + ox] = at(x, y);
        }
    }
    let mut out = match back {
        Some([r, g, b]) if !solid => {
            let logo = shrink(square, SAVED * 5 / 8);
            let n = logo.size[0];
            let all = n * 8 / 5;
            let mut out = ColorImage::filled([all, all], Color32::from_rgb(r, g, b));
            let o = (all - n) / 2;
            for y in 0..n {
                for x in 0..n {
                    let p = &mut out.pixels[(y + o) * all + x + o];
                    *p = p.blend(logo.pixels[y * n + x]);
                }
            }
            out
        }
        _ => shrink(square, SAVED),
    };
    let n = out.size[0];
    if solid || back.is_some() {
        let r = n as f32 * 0.16;
        // How far a pixel lies into a corner, along one side.
        let into = |v: usize| (r - (v as f32 + 0.5)).max((v as f32 + 0.5) - (n as f32 - r)).max(0.0);
        for y in 0..n {
            for x in 0..n {
                let cover = (r - into(x).hypot(into(y)) + 0.5).clamp(0.0, 1.0);
                if cover < 1.0 {
                    out.pixels[y * n + x] = out.pixels[y * n + x].gamma_multiply(cover);
                }
            }
        }
    }
    Some(out)
}

fn encode(img: &ColorImage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, img.size[0] as u32, img.size[1] as u32);
    e.set_color(png::ColorType::Rgba);
    let mut w = e.write_header().ok()?;
    let px: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
    w.write_image_data(&px).ok()?;
    w.finish().ok()?;
    Some(out)
}

/// Forgets every saved icon.
pub fn clear_saved() {
    let _ = std::fs::remove_dir_all(cache_dir());
}

/// Removes the icon folders of versions up to 0.4.4, whose icons were lower quality.
pub fn clean_old() {
    if let Some(d) = crate::winget::data_dir() {
        for old in ["icons", "logos"] {
            let _ = std::fs::remove_dir_all(d.join(old));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_icon_decodes() {
        assert!(super::ICONS.len() > 10);
        for (id, bytes) in super::ICONS {
            let img = super::decode(bytes).unwrap_or_else(|| panic!("{id} did not decode"));
            assert!(img.size[0] == img.size[1] && img.size[0] >= 96, "{id} is {:?}", img.size);
            assert_eq!(super::shrink(img, 64).size, [64, 64]);
        }
    }

    #[test]
    fn store_ids() {
        assert_eq!(super::guess_source("9NBLGGH4NNS1"), "msstore");
        assert_eq!(super::guess_source("XP89DCGQ3K6VLD"), "msstore");
        assert_eq!(super::guess_source("Discord.Discord"), "winget");
        assert_eq!(super::file_stem("Foo.Bar/../x"), "foo.bar_.._x");
    }

    #[test]
    fn tables_are_sorted_and_found() {
        use super::*;
        for t in [APP_SITES, STORE_LOGOS] {
            let keys: Vec<&str> = t.lines().map(|l| l.split('\t').next().unwrap()).collect();
            assert!(keys.windows(2).all(|w| w[0].as_bytes() < w[1].as_bytes()));
            for k in keys.iter().step_by(37).chain([&keys[0], keys.last().unwrap()]) {
                assert!(look_up(t, k).is_some(), "{k}");
            }
        }
        assert!(look_up(APP_SITES, "videolan.vlc").is_some_and(|v| !v.is_empty()));
        assert_eq!(look_up(APP_SITES, "no.such.app"), None);
        assert_eq!(look_up(APP_SITES, ""), None);
    }

    #[test]
    fn store_pages() {
        let j = r##"{"Images":[{"ImageType":"logo","BackgroundColor":"#0078D4","Url":"https://x.com/a","Height":50,"Width":50},{"ImageType":"tile","BackgroundColor":"","Url":"https://x.com/t","Height":150,"Width":150},{"ImageType":"logo","BackgroundColor":"#0078D4","Url":"https://x.com/b","Height":300,"Width":300}]}"##;
        let l = super::store_logo(j).unwrap();
        assert_eq!((l.url.as_str(), l.back), ("https://x.com/b?w=256&h=256", Some([0, 0x78, 0xd4])));
        assert!(super::store_logo("{}").is_none());
    }

    /// Times a screenful of icons that have never been loaded.
    #[test]
    #[ignore]
    fn live_speed() {
        let t = std::time::Instant::now();
        let ids = ["9WZDNCRFJ3TJ", "9NKSQGP7F2NH", "9MSMLRH6LZF3", "XP89DCGQ3K6VLD", "SweetScape.010Editor",
            "VideoLAN.VLC", "0-don.clippy", "BlenderFoundation.Blender", "Inkscape.Inkscape", "WildfireGames.0AD"]
            .map(String::from);
        super::fetch(&ids, &mut |id, img| println!("{:.2}s {id} {:?}", t.elapsed().as_secs_f32(), img.map(|i| i.size)));
    }
}
