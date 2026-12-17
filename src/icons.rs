//! App icons. Popular apps have one built into the exe (see build.rs). For every other
//! app the icon is fetched once, when the app first appears on screen, from the
//! favicon of the website its winget listing names, and kept on disk afterwards.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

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

/// Decodes and shrinks to at most `max` pixels wide, so each icon costs little memory.
pub fn decode_small(bytes: &[u8], max: usize) -> Option<egui::ColorImage> {
    let img = decode(bytes)?;
    let [w, h] = img.size;
    if w <= max && h <= max {
        return Some(img);
    }
    let (nw, nh) = (max, (h * max / w).max(1));
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
        for x in 0..nw {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            let mut acc = [0u32; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let c = img.pixels[sy * w + sx].to_array(); // premultiplied
                    for i in 0..4 {
                        acc[i] += c[i] as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            out.extend(acc.iter().map(|v| (v / n) as u8));
        }
    }
    Some(egui::ColorImage::from_rgba_premultiplied([nw, nh], &out))
}

/// Width of a PNG, read from its header.
fn png_width(b: &[u8]) -> u32 {
    if b.len() > 24 && &b[1..4] == b"PNG" {
        u32::from_be_bytes([b[16], b[17], b[18], b[19]])
    } else {
        0
    }
}

fn cache_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("Rustcrosoft Store").join("icons")
}

pub fn file_stem(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+') { c.to_ascii_lowercase() } else { '_' })
        .collect()
}

/// Ids (as file names) whose icon, or lack of one, is already saved: quick to load.
pub fn saved() -> std::collections::HashSet<String> {
    let Ok(dir) = std::fs::read_dir(cache_dir()) else { return Default::default() };
    dir.flatten()
        .filter_map(|e| e.file_name().to_str()?.rsplit_once('.').map(|(stem, _)| stem.to_string()))
        .collect()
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

/// Gets an app's icon: from the disk cache, or else by looking up its website with
/// `winget show` and downloading that site's favicon. Runs on a worker thread.
/// Returns None when the app has no usable icon (that answer is remembered for 2 weeks).
pub fn fetch(id: &str) -> Option<Vec<u8>> {
    let dir = cache_dir();
    let stem = file_stem(id);
    let png = dir.join(format!("{stem}.png"));
    let none = dir.join(format!("{stem}.none"));
    if let Ok(b) = std::fs::read(&png) {
        return Some(b);
    }
    let recent = |p: &PathBuf| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .map(|t| SystemTime::now().duration_since(t).unwrap_or_default() < Duration::from_secs(14 * 86400))
            .unwrap_or(false)
    };
    if recent(&none) {
        return None;
    }
    let _ = std::fs::create_dir_all(&dir);

    let found = (|| {
        let info = crate::winget::details(id, guess_source(id)).ok()?;
        let urls = ["Homepage", "Publisher Url", "Purchase Url"]
            .iter()
            .filter_map(|k| info.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.clone()));
        let host = urls
            .filter_map(|u| crate::web::host(&u))
            .find(|h| !SHARED_HOSTS.contains(&h.as_str())
                    && !h.ends_with(".github.io")
                    && h != "google.com"
                    && !h.ends_with(".google.com"))?;
        let tmp = dir.join(format!("{stem}.part"));
        let url = format!("https://www.google.com/s2/favicons?domain={host}&sz=128");
        if !crate::web::download(&url, &tmp, 15) {
            return None;
        }
        let bytes = std::fs::read(&tmp).ok();
        let _ = std::fs::remove_file(&tmp);
        // Tiny 16 px favicons look blurry blown up; a letter tile looks better.
        bytes.filter(|b| png_width(b) >= 32 && decode(b).is_some())
    })();

    match &found {
        Some(b) => {
            let _ = std::fs::write(&png, b);
            let _ = std::fs::remove_file(&none);
        }
        None => {
            let _ = std::fs::write(&none, b"");
        }
    }
    found
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_icon_decodes() {
        assert!(super::ICONS.len() > 10);
        for (id, bytes) in super::ICONS {
            let img = super::decode(bytes).unwrap_or_else(|| panic!("{id} did not decode"));
            assert_eq!(img.size, [96, 96], "{id}");
            assert_eq!(super::decode_small(bytes, 64).unwrap().size, [64, 64]);
        }
    }

    #[test]
    fn store_ids() {
        assert_eq!(super::guess_source("9NBLGGH4NNS1"), "msstore");
        assert_eq!(super::guess_source("XP89DCGQ3K6VLD"), "msstore");
        assert_eq!(super::guess_source("Discord.Discord"), "winget");
        assert_eq!(super::file_stem("Foo.Bar/../x"), "foo.bar_.._x");
    }
}
