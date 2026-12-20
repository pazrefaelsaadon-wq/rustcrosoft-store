// Bakes every assets/icons/<package id>.png into the exe, so icons load instantly and offline.
use std::{env, fs, path::Path};

fn main() {
    let out_dir = env::var("OUT_DIR").unwrap();
    // Small ones for every list, and sharp ones for the stage on Home.
    let list = bake("ICONS", "icons") + &bake("BIG_ICONS", "icons-big");
    fs::write(Path::new(&out_dir).join("icons.rs"), list).unwrap();

    // The logo as the exe's icon (taskbar, Start menu, desktop shortcut), the program's
    // details (name, maker, version: Windows and virus scanners look at these) and its
    // manifest (runs without admin rights, made for Windows 10 and 11).
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    let ico = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets").join("app.ico");
    if ico.exists() && env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let rc = Path::new(&out_dir).join("app.rc");
        let path = ico.display().to_string().replace('\\', "\\\\");
        let manifest = ico.with_file_name("app.manifest").display().to_string().replace('\\', "\\\\");
        let v = env::var("CARGO_PKG_VERSION").unwrap();
        let n: Vec<u32> = v.split(['.', '-']).filter_map(|p| p.parse().ok()).chain([0; 4]).take(4).collect();
        let (a, b, c, d) = (n[0], n[1], n[2], n[3]);
        let text = format!(
            r#"1 ICON "{path}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {a},{b},{c},{d}
PRODUCTVERSION {a},{b},{c},{d}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Rustcrosoft"
      VALUE "FileDescription", "Rustcrosoft Store"
      VALUE "FileVersion", "{v}"
      VALUE "InternalName", "rustcrosoft-store"
      VALUE "LegalCopyright", "Copyright (C) 2026 Rustcrosoft."
      VALUE "OriginalFilename", "rustcrosoft-store.exe"
      VALUE "ProductName", "Rustcrosoft Store"
      VALUE "ProductVersion", "{v}"
      VALUE "Comments", "An app store for Windows, built on winget. Source: https://github.com/pazrefaelsaadon-wq/rustcrosoft-store"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
        );
        fs::write(&rc, text).unwrap();
        embed_resource::compile(&rc, embed_resource::NONE).manifest_optional().unwrap();
    }
}

fn bake(list: &str, folder: &str) -> String {
    println!("cargo:rerun-if-changed=assets/{folder}");
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets").join(folder);
    let mut files: Vec<_> = fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "png"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut out = format!("pub static {list}: &[(&str, &[u8])] = &[\n");
    for p in files {
        let id = p.file_stem().unwrap().to_string_lossy().to_string();
        out.push_str(&format!("    ({:?}, include_bytes!({:?})),\n", id, p.display().to_string()));
    }
    out.push_str("];\n");
    out
}
