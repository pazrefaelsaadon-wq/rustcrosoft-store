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
    pub const CHEVRON: &str = "\u{E76C}";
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

#[cfg(windows)]
fn read_reg_binary(key: &str, value: &str, out: &mut [u8]) -> bool {
    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    const RRF_RT_REG_BINARY: u32 = 0x08;
    let key = win::wide(key);
    let val = win::wide(value);
    let mut len = out.len() as u32;
    let r = unsafe {
        win::RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_BINARY,
            std::ptr::null_mut(),
            out.as_mut_ptr() as *mut _,
            &mut len,
        )
    };
    r == 0 && len as usize == out.len()
}

/// The user's Windows accent color, as Windows 11 apps use it:
/// a light shade with dark text in dark mode, a deeper shade with white text in light mode.
/// Returns (fill, text on fill, link/selection color).
pub fn accent(light: bool) -> (egui::Color32, egui::Color32, egui::Color32) {
    use egui::Color32;
    // Fallback: the default Windows blue.
    let mut pal: [[u8; 3]; 7] = [
        [0x99, 0xEB, 0xFF],
        [0x4C, 0xC2, 0xFF],
        [0x00, 0x91, 0xF8],
        [0x00, 0x78, 0xD4],
        [0x00, 0x67, 0xC0],
        [0x00, 0x3E, 0x92],
        [0x00, 0x1A, 0x68],
    ];
    #[cfg(windows)]
    {
        let mut raw = [0u8; 32];
        if read_reg_binary("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent", "AccentPalette", &mut raw) {
            for (i, c) in pal.iter_mut().enumerate() {
                *c = [raw[i * 4], raw[i * 4 + 1], raw[i * 4 + 2]];
            }
        }
    }
    let c = |i: usize| Color32::from_rgb(pal[i][0], pal[i][1], pal[i][2]);
    if light {
        (c(4), Color32::WHITE, c(4))
    } else {
        (c(1), Color32::BLACK, c(1))
    }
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
