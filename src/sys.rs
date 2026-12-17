//! Small bits of Windows: system fonts, light/dark mode, memory trimming, opening links.

use egui::{FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

pub const SEMIBOLD: &str = "semibold";

/// Uses the fonts Windows already has instead of bundling our own (smaller exe, less RAM).
pub fn install_fonts(ctx: &egui::Context) {
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()) + "\\Fonts\\";
    let read = |names: &[&str]| names.iter().find_map(|n| map_file(&format!("{dir}{n}")));

    let mut fonts = FontDefinitions::empty();
    let mut add = |key: &str, names: &[&str]| -> bool {
        match read(names) {
            Some(bytes) => {
                fonts.font_data.insert(key.into(), Arc::new(FontData::from_static(bytes)));
                true
            }
            None => false,
        }
    };

    // Segoe UI Variable is the Windows 11 font; Segoe UI on Windows 10.
    let ui = add("ui", &["SegUIVar.ttf", "segoeui.ttf", "arial.ttf", "tahoma.ttf"]);
    let semi = add("semi", &["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"]);
    // Segoe Fluent Icons on Windows 11, Segoe MDL2 Assets on Windows 10: same codepoints.
    let icons = add("icons", &["SegoeIcons.ttf", "segmdl2.ttf"]);
    let symbols = add("symbols", &["seguisym.ttf"]);
    let mono = add("mono", &["consola.ttf", "cour.ttf"]);

    let mut base: Vec<String> = Vec::new();
    if ui {
        base.push("ui".into());
    }
    if symbols {
        base.push("symbols".into());
    }
    if icons {
        base.push("icons".into());
    }

    let mut semibold = Vec::new();
    if semi {
        semibold.push("semi".to_string());
    }
    semibold.extend(base.iter().cloned());

    let mut monospace = Vec::new();
    if mono {
        monospace.push("mono".to_string());
    }
    monospace.extend(base.iter().cloned());

    fonts.families.insert(FontFamily::Proportional, base);
    fonts.families.insert(FontFamily::Monospace, monospace);
    fonts.families.insert(FontFamily::Name(SEMIBOLD.into()), semibold);
    ctx.set_fonts(fonts);
}

/// Opens a file as memory for as long as the app runs. Windows shares it with every other
/// program and loads only the parts that are used, unlike reading a copy of it.
fn map_file(path: &str) -> Option<&'static [u8]> {
    use std::os::windows::io::AsRawHandle;
    use windows::core::PCWSTR;
    use windows::Win32::{Foundation::HANDLE, System::Memory::*};
    let file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len() as usize;
    unsafe {
        let map = CreateFileMappingW(HANDLE(file.as_raw_handle() as _), None, PAGE_READONLY, 0, 0, PCWSTR::null()).ok()?;
        let view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
        (!view.Value.is_null()).then(|| std::slice::from_raw_parts(view.Value as *const u8, len))
    }
}

/// Decodes any picture Windows can (JPEG, ICO, WebP...).
pub fn decode_picture(bytes: &[u8]) -> Option<egui::ColorImage> {
    use windows::Win32::{Graphics::Imaging::*, System::Com::*};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = wic.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let dec = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let rgba = wic.CreateFormatConverter().ok()?;
        rgba.Initialize(&frame, &GUID_WICPixelFormat32bppPRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)
            .ok()?;
        let (mut w, mut h) = (0, 0);
        rgba.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > 2048 || h > 2048 {
            return None;
        }
        let mut px = vec![0u8; (w * h * 4) as usize];
        rgba.CopyPixels(std::ptr::null(), w * 4, &mut px).ok()?;
        Some(egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], &px))
    }
}

/// Icon glyphs from Segoe Fluent Icons / Segoe MDL2 Assets.
pub mod icon {
    pub const HOME: &str = "\u{E80F}";
    pub const APPS: &str = "\u{E71D}";
    pub const LIBRARY: &str = "\u{E8F1}";
    pub const UPDATES: &str = "\u{E896}";
    pub const SEARCH: &str = "\u{E721}";
    pub const BACK: &str = "\u{E72B}";
    pub const CHECK: &str = "\u{E73E}";
    pub const DELETE: &str = "\u{E74D}";
    pub const REFRESH: &str = "\u{E72C}";
    pub const LINK: &str = "\u{E71B}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const INFO: &str = "\u{E946}";
    pub const THEME: &str = "\u{E790}";
    pub const WARNING: &str = "\u{E7BA}";
    pub const ARROW: &str = "\u{E72A}";
    pub const PAUSE: &str = "\u{E769}";
    pub const PLAY: &str = "\u{E768}";
    pub const CANCEL: &str = "\u{E711}";
}

// ---------- Windows API ----------

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetCurrentProcess() -> isize;
        pub fn SetProcessWorkingSetSize(process: isize, min: usize, max: usize) -> i32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        pub fn DwmFlush() -> i32;
        pub fn DwmSetWindowAttribute(window: isize, what: u32, value: *const u32, len: u32) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn GetActiveWindow() -> isize;
    }

    #[link(name = "advapi32")]
    extern "system" {
        pub fn RegGetValueW(
            hkey: isize,
            subkey: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            len: *mut u32,
        ) -> i32;
    }

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

/// Hands memory pages the app is not using back to Windows.
/// Called when the window loses focus and after big jobs finish.
pub fn trim_memory() {
    if std::env::var_os("RC_NO_TRIM").is_some() {
        return; // for measuring memory while in use
    }
    #[cfg(windows)]
    unsafe {
        win::SetProcessWorkingSetSize(win::GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Waits until the screen has shown the last frame.
pub fn wait_for_screen() {
    #[cfg(windows)]
    unsafe {
        win::DwmFlush();
    }
}

/// Gives the window's title bar the color of the page (Windows 11; older ones ignore it).
pub fn color_title_bar(c: egui::Color32, light: bool) {
    const DARK: u32 = 20;
    const CAPTION: u32 = 35;
    let color = u32::from_le_bytes([c.r(), c.g(), c.b(), 0]);
    unsafe {
        let window = win::GetActiveWindow();
        if window != 0 {
            win::DwmSetWindowAttribute(window, DARK, &(!light as u32), 4);
            win::DwmSetWindowAttribute(window, CAPTION, &color, 4);
        }
    }
}

/// True when Windows is set to light mode for apps.
pub fn windows_prefers_light() -> bool {
    #[cfg(windows)]
    unsafe {
        const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
        const RRF_RT_REG_DWORD: u32 = 0x10;
        let key = win::wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let val = win::wide("AppsUseLightTheme");
        let mut data: u32 = 0;
        let mut len: u32 = 4;
        let r = win::RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut _,
            &mut len,
        );
        return r == 0 && data == 1;
    }
    #[allow(unreachable_code)]
    false
}

/// Opens a web link in the default browser. Only http(s) links are allowed.
pub fn open_url(url: &str) {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) || url.contains('"') {
        return;
    }
    let mut cmd = std::process::Command::new("rundll32.exe");
    cmd.args(["url.dll,FileProtocolHandler", url]);
    let _ = cmd.spawn();
}

/// Opens an app's page in the Microsoft Store (where paid apps can be bought).
pub fn open_store(product_id: &str) {
    if product_id.is_empty() || !product_id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return;
    }
    let _ = std::process::Command::new("explorer.exe")
        .arg(format!("ms-windows-store://pdp/?ProductId={product_id}"))
        .spawn();
}

/// The logo (assets/logo-64.png, drawn by tools/make-logo.ps1).
pub const LOGO_PNG: &[u8] = include_bytes!("../assets/logo-64.png");

/// The logo as the window's icon.
pub fn app_icon() -> egui::IconData {
    let img = crate::icons::decode(LOGO_PNG).expect("logo decodes");
    let [w, h] = img.size;
    let rgba = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    egui::IconData { rgba, width: w as u32, height: h as u32 }
}

// ---------- opening installed apps ----------

/// `--start-menu`: prints every app in the Start menu as "name <tab> what to start".
/// Runs as a short-lived process of its own, because it loads a lot of Windows.
pub fn print_start_menu() {
    use std::io::Write;
    use windows::Win32::{System::Com::*, UI::Shell::*};
    let mut out = String::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(folder) = SHGetKnownFolderItem::<_, IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else { return };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return };
        loop {
            let mut one = [None];
            if items.Next(&mut one, None).is_err() {
                break;
            }
            let [Some(item)] = one else { break };
            let text = |kind| {
                let p = item.GetDisplayName(kind).ok()?;
                let s = p.to_string().ok();
                CoTaskMemFree(Some(p.0 as _));
                s
            };
            if let (Some(name), Some(app)) = (text(SIGDN_NORMALDISPLAY), text(SIGDN_PARENTRELATIVEPARSING)) {
                out.push_str(&format!("{name}\t{app}\n"));
            }
        }
    }
    let _ = std::io::stdout().write_all(out.as_bytes());
}

/// Every app in the Start menu: its name, and what to start.
pub fn start_menu() -> Vec<(String, String)> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let Ok(exe) = std::env::current_exe() else { return Vec::new() };
    let Ok(out) = std::process::Command::new(exe).arg("--start-menu").creation_flags(NO_WINDOW).output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_once('\t'))
        // Links to web pages and help files are in the Start menu too.
        .filter(|(_, app)| !app.contains("://"))
        .map(|(n, a)| (n.to_string(), a.to_string()))
        .collect()
}

/// An app's name without its version, "(x64)" and the like.
pub fn plain_name(name: &str) -> String {
    let name = name.to_lowercase();
    let name = name.split(" (").next().unwrap_or("");
    name.split_whitespace()
        .filter(|w| !matches!(*w, "x64" | "x86" | "64-bit" | "32-bit" | "version" | "-"))
        .filter(|w| !(w.trim_start_matches('v').starts_with(|c: char| c.is_ascii_digit()) && w.contains('.')))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Finds the Start menu entry of each installed app (lowercase id, what to start). Only a
/// clear match counts: better no Open button than one that opens the wrong app.
pub fn match_apps<'a>(
    installed: impl Iterator<Item = (&'a str, &'a str)>,
    menu: &[(String, String)],
) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    if menu.is_empty() {
        return out;
    }
    let plain: Vec<String> = menu.iter().map(|(n, _)| plain_name(n)).collect();
    for (id, name) in installed {
        let exact = menu.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, a)| a);
        let found = exact.or_else(|| {
            let want = plain_name(name);
            // "Mozilla Firefox" is called "Firefox" in the Start menu.
            let short = ["mozilla ", "microsoft ", "google "].iter().find_map(|m| want.strip_prefix(m));
            let mut hits = (0..menu.len()).filter(|&i| !want.is_empty() && (plain[i] == want || Some(plain[i].as_str()) == short));
            let first = hits.next()?;
            hits.all(|i| menu[i].1 == menu[first].1).then(|| &menu[first].1)
        });
        if let Some(app) = found {
            out.insert(id.to_lowercase(), app.clone());
        }
    }
    out
}

/// Starts an app from the Start menu.
pub fn launch(app: &str) {
    if app.contains('"') {
        return;
    }
    let _ = std::process::Command::new("explorer.exe").arg(format!("shell:AppsFolder\\{app}")).spawn();
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_start_menu_apps() {
        let menu: Vec<(String, String)> = [
            ("Discord", "d"), ("Firefox", "f"), ("Visual Studio Code", "c"), ("7-Zip File Manager", "z"),
            ("Python 3.12 (64-bit)", "p12"), ("Python 3.13 (64-bit)", "p13"), ("VLC media player", "v"),
        ].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let apps = [
            ("Discord.Discord", "Discord"), ("Mozilla.Firefox", "Mozilla Firefox (x64 en-US)"), ("VSC", "Microsoft Visual Studio Code (User)"),
            ("7zip.7zip", "7-Zip 24.08 (x64)"), ("Py", "Python 3.11.2 (64-bit)"), ("VLC", "VLC media player"),
        ];
        let m = super::match_apps(apps.into_iter(), &menu);
        assert_eq!(m.get("discord.discord").unwrap(), "d");
        assert_eq!(m.get("mozilla.firefox").unwrap(), "f");
        assert_eq!(m.get("vsc").unwrap(), "c");
        assert_eq!(m.get("vlc").unwrap(), "v");
        assert!(m.get("7zip.7zip").is_none()); // not called the same
        assert!(m.get("py").is_none()); // two different Pythons
    }
}
