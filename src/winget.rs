//! Everything that talks to winget: running it, and reading its table output.

use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Keeps winget from flashing a console window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Lookups run behind the window, so they never make scrolling stutter.
#[cfg(windows)]
const BELOW_NORMAL_PRIORITY: u32 = 0x0000_4000;

const COMMON: [&str; 2] = ["--accept-source-agreements", "--disable-interactivity"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Package {
    pub name: String,
    pub id: String,
    pub version: String,
    pub available: String,
    pub source: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verb {
    Install,
    Uninstall,
    Upgrade,
}

impl Verb {
    fn arg(self) -> &'static str {
        match self {
            Verb::Install => "install",
            Verb::Uninstall => "uninstall",
            Verb::Upgrade => "upgrade",
        }
    }
    pub fn doing(self) -> &'static str {
        match self {
            Verb::Install => "Installing",
            Verb::Uninstall => "Uninstalling",
            Verb::Upgrade => "Updating",
        }
    }
}

/// Runs winget and returns (succeeded, stdout).
fn run(args: &[&str]) -> Result<(bool, String), String> {
    // winget now and then exits without a word when several run at once: ask again.
    for wait in [150, 600] {
        let r = run_once(args)?;
        if r.0 || !r.1.trim().is_empty() {
            return Ok(r);
        }
        std::thread::sleep(std::time::Duration::from_millis(wait));
    }
    run_once(args)
}

fn run_once(args: &[&str]) -> Result<(bool, String), String> {
    let mut cmd = Command::new("winget");
    cmd.args(args).args(COMMON);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY);
    let out = cmd
        .output()
        .map_err(|e| format!("Could not start winget ({e}). Is App Installer up to date?"))?;
    Ok((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned()))
}

/// winget draws spinners with '\r'; keep only what is left visible on each line.
fn clean_lines(text: &str) -> Vec<Vec<char>> {
    text.lines()
        .map(|l| {
            l.split('\r')
                .filter(|s| !s.trim().is_empty())
                .last()
                .unwrap_or("")
                .chars()
                .collect()
        })
        .collect()
}

fn slice(line: &[char], start: usize, end: usize) -> String {
    let end = end.min(line.len());
    if start >= end {
        return String::new();
    }
    line[start..end].iter().collect::<String>().trim().to_string()
}

/// Parses winget's first fixed-width table: Name, Id, Version, [Available or Match], Source.
pub fn parse_table(text: &str, has_available: bool) -> Vec<Package> {
    let lines = clean_lines(text);
    let Some(dash) = lines
        .iter()
        .position(|l| l.len() > 10 && l.iter().all(|c| *c == '-'))
    else {
        return Vec::new(); // no table: nothing found
    };
    if dash == 0 {
        return Vec::new();
    }

    // Column starts are where header words begin.
    let header = &lines[dash - 1];
    let mut starts = Vec::new();
    for (i, c) in header.iter().enumerate() {
        if !c.is_whitespace() && (i == 0 || header[i - 1].is_whitespace()) {
            starts.push(i);
        }
    }
    if starts.len() < 3 {
        return Vec::new();
    }
    let col = |line: &[char], n: usize| -> String {
        let end = starts.get(n + 1).copied().unwrap_or(usize::MAX);
        slice(line, starts[n], end)
    };
    let ncols = starts.len();

    let mut out = Vec::new();
    for line in &lines[dash + 1..] {
        if line.iter().all(|c| c.is_whitespace()) {
            break; // end of the first table
        }
        let id = col(line, 1);
        if id.is_empty() || id.contains(' ') {
            continue; // footer such as "17 upgrades available."
        }
        out.push(Package {
            name: col(line, 0),
            id,
            version: col(line, 2),
            available: if has_available && ncols >= 5 { col(line, 3) } else { String::new() },
            source: if ncols >= 4 { col(line, ncols - 1) } else { String::new() },
        });
    }
    out
}

/// Searches one source. "winget" is a local index and answers fast;
/// "msstore" asks Microsoft's servers, so it is searched separately.
pub fn search(query: &str, source: &str) -> Result<Vec<Package>, String> {
    let (_, text) = run(&["search", "--query", query, "--source", source, "--count", "60"])?;
    let mut found = parse_table(&text, false);
    for p in &mut found {
        if p.source.is_empty() {
            p.source = source.to_string();
        }
    }
    Ok(found)
}

pub fn list_installed() -> Result<Vec<Package>, String> {
    // winget sometimes returns an empty answer while another winget call is busy; try once more.
    for attempt in 0..2 {
        let (_, text) = run(&["list"])?;
        let found = parse_table(&text, true);
        if !found.is_empty() || attempt == 1 {
            return Ok(found);
        }
        std::thread::sleep(std::time::Duration::from_millis(800));
    }
    Ok(Vec::new())
}

pub fn list_updates() -> Result<Vec<Package>, String> {
    let (_, text) = run(&["upgrade"])?;
    Ok(parse_table(&text, true))
}

/// Facts from `winget show`: (key, value) pairs such as Description, Homepage, License.
pub fn details(id: &str, source: &str) -> Result<Vec<(String, String)>, String> {
    let mut args = vec!["show", "--id", id, "--exact"];
    if !source.is_empty() {
        args.extend(["--source", source]);
    }
    let (ok, text) = run(&args)?;
    if !ok {
        return Err("No details found for this app.".into());
    }
    Ok(parse_show(&text))
}

pub fn parse_show(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in clean_lines(text) {
        let line: String = line.into_iter().collect();
        if line.trim().is_empty() {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if !indented {
            if let Some((k, v)) = line.split_once(':') {
                if !k.is_empty() && !k.contains("  ") && k.len() < 40 {
                    out.push((k.trim().to_string(), v.trim().to_string()));
                    continue;
                }
            }
        } else if let Some(last) = out.last_mut() {
            // Continuation of a multi-line value such as Description.
            if !last.1.is_empty() {
                last.1.push('\n');
            }
            last.1.push_str(line.trim());
        }
    }
    out
}

/// Reads a download fraction from one piece of winget's progress output:
/// "██████▒▒▒▒  12.0 MB / 50.0 MB" or "████▒▒▒▒  45%".
pub fn parse_progress(seg: &str) -> Option<f32> {
    let seg = seg.trim();
    if let Some((a, b)) = seg.split_once(" / ") {
        let size = |toks: &[&str]| -> Option<f64> {
            let [n, unit] = toks else { return None };
            let n: f64 = n.parse().ok()?;
            let mul = match unit.to_ascii_uppercase().as_str() {
                "B" => 1.0,
                "KB" => 1e3,
                "MB" => 1e6,
                "GB" => 1e9,
                _ => return None,
            };
            Some(n * mul)
        };
        let left: Vec<&str> = a.split_whitespace().collect();
        let right: Vec<&str> = b.split_whitespace().collect();
        let done = size(left.get(left.len().saturating_sub(2)..)?)?;
        let total = size(right.get(..2)?)?;
        return (total > 0.0).then(|| (done / total).clamp(0.0, 1.0) as f32);
    }
    let last = seg.split_whitespace().last()?;
    let pct: f32 = last.strip_suffix('%')?.parse().ok()?;
    Some((pct / 100.0).clamp(0.0, 1.0))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    /// winget is downloading (0..1).
    Download(f32),
    /// The app's setup is running.
    Installing,
}

/// What winget is doing, judging by the last line on its screen.
fn progress_from(lines: &[String]) -> Option<Progress> {
    let last = lines.last()?;
    if let Some(f) = parse_progress(last) {
        Some(Progress::Download(f))
    } else if last.starts_with("Starting package install") {
        Some(Progress::Installing)
    } else {
        None
    }
}

/// Installs, updates or uninstalls, reporting progress as it goes.
/// Returns (succeeded, winget's last message).
pub fn act(verb: Verb, pkg: &Package, on: &mut dyn FnMut(Progress), cancelled: &(dyn Fn() -> bool + Sync)) -> (bool, String) {
    let mut args = vec!["winget", verb.arg(), "--id", pkg.id.as_str(), "--exact"];
    if !pkg.source.is_empty() && verb != Verb::Uninstall {
        args.extend(["--source", pkg.source.as_str()]);
    }
    if verb != Verb::Uninstall {
        args.push("--accept-package-agreements");
    }
    args.push("--silent");
    args.extend(COMMON);
    let mut watch = |s: &crate::term::Screen| {
        if verb != Verb::Uninstall {
            if let Some(p) = progress_from(&s.lines()) {
                on(p);
            }
        }
    };
    match crate::term::run(&args, &mut watch, cancelled) {
        Ok((ok, screen)) => (ok, screen.lines().pop().unwrap_or_default()),
        Err(e) => (false, e),
    }
}

/// The installer winget would use for an app.
#[derive(Clone, Debug, PartialEq)]
pub struct Installer {
    pub id: String,
    pub version: String,
    pub url: String,
    pub sha256: String,
}

impl Installer {
    /// Where winget looks for an installer it has already downloaded. It checks the
    /// file's hash itself before using it.
    pub fn cache_path(&self) -> Option<std::path::PathBuf> {
        let folder = format!("{}.{}", self.id, self.version);
        let plain = !folder.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) && !folder.ends_with(['.', ' ']);
        plain.then(|| std::env::temp_dir().join("WinGet").join(folder).join(&self.sha256))
    }
}

/// Looks up an app's installer. None when there isn't a plain https download for it.
pub fn installer(id: &str) -> Option<Installer> {
    let (ok, text) = run(&["show", "--id", id, "--exact", "--source", "winget"]).ok()?;
    if ok { parse_installer(&text) } else { None }
}

fn parse_installer(text: &str) -> Option<Installer> {
    // "Found jq [jqlang.jq]", then "Version: 1.8.2" on the next line.
    let found = text.lines().map(str::trim_end).find(|l| l.contains("Found ") && l.ends_with(']'))?;
    let id = found.trim_end_matches(']').rsplit_once('[')?.1;
    let version = text.lines().find_map(|l| l.trim().strip_prefix("Version:"))?;
    // Long links are put on the next line, so look past any line break.
    let after = |label: &str| text.split_once(label)?.1.split_whitespace().next().map(str::to_string);
    let url = after("Installer Url:")?;
    let sha256 = after("Installer SHA256:")?.to_ascii_lowercase();
    let good = url.starts_with("https://") && sha256.len() == 64 && sha256.chars().all(|c| c.is_ascii_hexdigit());
    good.then(|| Installer { id: id.into(), version: version.trim().into(), url, sha256 })
}

// ---------- the whole winget catalog ----------

/// The full winget catalog (about 17,000 apps), kept as one block of text: much smaller
/// than a name, id and version allocated for each app.
#[derive(Default)]
pub struct Catalog {
    /// "name <tab> id <tab> version <newline>", as in catalog.tsv.
    text: String,
    /// Where each line starts.
    starts: Vec<u32>,
}

/// One app in the catalog.
#[derive(Clone, Copy)]
pub struct Entry<'a> {
    pub name: &'a str,
    pub id: &'a str,
    pub version: &'a str,
}

impl Entry<'_> {
    pub fn package(&self) -> Package {
        Package {
            name: self.name.into(),
            id: self.id.into(),
            version: self.version.into(),
            source: "winget".into(),
            ..Default::default()
        }
    }
}

impl Catalog {
    fn parse(mut text: String) -> Self {
        text.shrink_to_fit();
        let mut starts = Vec::with_capacity(text.bytes().filter(|b| *b == b'\n').count() + 1);
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            if line.contains('\t') {
                starts.push(at as u32);
            }
            at += line.len();
        }
        Catalog { text, starts }
    }
    pub fn len(&self) -> usize {
        self.starts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }
    pub fn get(&self, i: usize) -> Entry<'_> {
        let line = self.text[self.starts[i] as usize..].lines().next().unwrap_or("");
        let mut f = line.split('\t');
        let mut next = || f.next().unwrap_or("");
        Entry { name: next(), id: next(), version: next() }
    }
    pub fn iter(&self) -> impl Iterator<Item = Entry<'_>> {
        (0..self.len()).map(|i| self.get(i))
    }
    /// Whether the name or id of app `i` contains `q` (lowercase). `key` is scratch space.
    pub fn matches(&self, i: usize, q: &str, key: &mut String) -> bool {
        lower(&self.get(i), key);
        key.contains(q)
    }
}

/// Writes "name id" in lowercase into `out`; returns the length of the name.
fn lower(e: &Entry, out: &mut String) -> usize {
    let add = |s: &str, out: &mut String| {
        if s.is_ascii() {
            let at = out.len();
            out.push_str(s);
            out[at..].make_ascii_lowercase();
        } else {
            out.push_str(&s.to_lowercase());
        }
    };
    out.clear();
    add(e.name, out);
    let n = out.len();
    out.push(' ');
    add(e.id, out);
    n
}

/// Lists every app in the winget catalog (`--id .` matches every id). Takes ~4 seconds.
pub fn list_all() -> Result<Catalog, String> {
    let (_, text) = run(&["search", "--id", ".", "--source", "winget"])?;
    let mut all = parse_table(&text, false);
    drop(text);
    if all.is_empty() {
        return Err("Could not read the app catalog from winget.".into());
    }
    all.sort_by_cached_key(|a| a.name.to_lowercase());
    let mut text = String::with_capacity(all.len() * 70);
    for p in all {
        text.push_str(&format!("{}\t{}\t{}\n", p.name, p.id, p.version));
    }
    Ok(Catalog::parse(text))
}

/// Parts of Windows and developer plumbing rather than apps: runtimes, redistributables,
/// SDKs, drivers and libraries. Hidden when browsing (search still finds them).
pub fn is_system(name: &str, id: &str) -> bool {
    const WORDS: [&str; 22] = [
        "redistributable", "redist", "runtime", " sdk ", " sdk)", "driver", "framework", "library",
        "libraries", "toolkit", "headers", "build tools", "hotfix", "service pack", "dependenc",
        "bootstrapper", "webview2", "vc++", "visual c++", "codecontracts", "language pack", "debug symbols",
    ];
    const IDS: [&str; 9] = [
        "microsoft.dotnet", "microsoft.vcredist", "microsoft.vclibs", "microsoft.windowssdk", "microsoft.ui.xaml",
        "microsoft.windowsappruntime", "microsoft.directx", "microsoft.netframework", "microsoft.edgewebview",
    ];
    let n = format!(" {} ", name.to_lowercase());
    let i = id.to_lowercase();
    WORDS.iter().any(|w| n.contains(w)) || IDS.iter().any(|p| i.starts_with(p)) || n.trim_start().starts_with('.')
}

/// Words searched to gather Microsoft Store apps. The Store can only be searched, never
/// listed, and each search returns a few dozen apps, so many searches are combined.
const STORE_WORDS: [&str; 96] = [
    "whatsapp", "netflix", "spotify", "instagram", "tiktok", "facebook", "messenger", "telegram", "discord", "zoom",
    "teams", "skype", "prime video", "disney", "hulu", "youtube", "twitch", "apple music", "apple tv", "icloud",
    "itunes", "xbox", "minecraft", "roblox", "solitaire", "candy crush", "asphalt", "chess", "sudoku", "mahjong",
    "racing", "shooter", "puzzle", "adventure", "strategy", "simulator", "rpg", "arcade", "card game", "word game",
    "photo editor", "video editor", "paint", "drawing", "camera", "screen recorder", "music player", "video player",
    "podcast", "radio", "pdf", "office", "word", "excel", "notes", "to do", "calendar", "mail", "calculator",
    "translator", "dictionary", "weather", "news", "maps", "fitness", "recipes", "finance", "budget", "bank",
    "vpn", "antivirus", "password", "backup", "file manager", "zip", "cleaner", "terminal", "code editor",
    "python", "linux", "ubuntu", "remote desktop", "wallpaper", "widgets", "clock", "timer", "scanner", "printer",
    "learn", "language", "kids", "math", "reader", "ebook", "comics", "shopping",
];

/// Gathers Microsoft Store apps by running many searches, 4 at a time. Calls `on_batch`
/// with the new apps from each search, as they arrive.
pub fn list_store(on_batch: &(dyn Fn(Vec<Package>) + Sync)) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(word) = STORE_WORDS.get(i) else { break };
                if let Ok((_, text)) = run(&["search", "--source", "msstore", "--query", word, "--count", "100"]) {
                    let mut list = parse_table(&text, false);
                    for p in &mut list {
                        p.source = "msstore".into();
                        p.version.clear(); // the Store reports "Unknown"
                    }
                    list.retain(|p| !p.id.is_empty() && !is_system(&p.name, &p.id));
                    on_batch(list);
                }
            });
        }
    });
}

/// The Store apps gathered last time, and whether that list is less than a week old.
pub fn load_store_cache() -> Option<(Vec<Package>, bool)> {
    let path = data_dir()?.join("store.tsv");
    let age = std::fs::metadata(&path).ok()?.modified().ok()?.elapsed().unwrap_or_default();
    let text = std::fs::read_to_string(path).ok()?;
    let list: Vec<Package> = text
        .lines()
        .filter_map(|l| {
            let (name, id) = l.split_once('\t')?;
            Some(Package { name: name.into(), id: id.into(), source: "msstore".into(), ..Default::default() })
        })
        .collect();
    (list.len() >= 20).then_some((list, age < std::time::Duration::from_secs(7 * 24 * 3600)))
}

pub fn save_store_cache(list: &[Package]) {
    let Some(dir) = data_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let text: String = list.iter().map(|p| format!("{}\t{}\n", p.name, p.id)).collect();
    let _ = std::fs::write(dir.join("store.tsv"), text);
}

pub fn data_dir() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(std::path::Path::new(&base).join("Rustcrosoft Store"))
}

/// The catalog saved last time, and whether it is less than a day old.
pub fn load_catalog_cache() -> Option<(Catalog, bool)> {
    let path = data_dir()?.join("catalog.tsv");
    let age = std::fs::metadata(&path).ok()?.modified().ok()?.elapsed().unwrap_or_default();
    let text = std::fs::read_to_string(path).ok()?;
    let all = Catalog::parse(text);
    if all.len() < 100 {
        return None;
    }
    Some((all, age < std::time::Duration::from_secs(24 * 3600)))
}

pub fn save_catalog_cache(all: &Catalog) {
    let Some(dir) = data_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("catalog.tsv"), &all.text);
}

/// Instant search over the local catalog, best matches first.
pub fn search_local(all: &Catalog, query: &str, limit: usize) -> Vec<Package> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(u8, usize)> = Vec::new();
    let mut key = String::new();
    for (i, e) in all.iter().enumerate() {
        let name_len = lower(&e, &mut key);
        let Some(pos) = key.find(&q) else { continue };
        let name = &key[..name_len];
        let score = if name == q {
            0
        } else if pos == 0 {
            1
        } else if pos < name_len && key.as_bytes()[pos - 1] == b' ' {
            2 // a word in the name starts with it
        } else if pos < name_len {
            3
        } else {
            4 // only the id matches
        };
        hits.push((score, i));
    }
    hits.sort_by_key(|&(s, i)| (s, all.get(i).name.len(), i));
    hits.into_iter().take(limit).map(|(_, i)| all.get(i).package()).collect()
}

// ---------- cache, so the app shows what is installed the moment it opens ----------

fn cache_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(std::path::Path::new(&base).join("Rustcrosoft Store").join("cache.tsv"))
}

pub fn load_cache() -> (Vec<Package>, Vec<Package>) {
    let (mut installed, mut updates) = (Vec::new(), Vec::new());
    let Some(text) = cache_path().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return (installed, updates);
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 6 {
            continue;
        }
        let p = Package {
            id: f[1].into(),
            name: f[2].into(),
            version: f[3].into(),
            available: f[4].into(),
            source: f[5].into(),
        };
        match f[0] {
            "I" => installed.push(p),
            "U" => updates.push(p),
            _ => {}
        }
    }
    (installed, updates)
}

pub fn save_cache(installed: &[Package], updates: &[Package]) {
    let Some(path) = cache_path() else { return };
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    let mut text = String::new();
    for (tag, list) in [("I", installed), ("U", updates)] {
        for p in list {
            text.push_str(&format!(
                "{tag}\t{}\t{}\t{}\t{}\t{}\n",
                clean(&p.id),
                clean(&p.name),
                clean(&p.version),
                clean(&p.available),
                clean(&p.source)
            ));
        }
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_with_spinner_and_agreement_text() {
        let text = "The `msstore` source requires that you view the following agreements before using.\r\n\
\r   - \r   \\ \r\n\
Name         Id                   Version Match                  Source\r\n\
-----------------------------------------------------------------------\r\n\
Notepad++    Notepad++.Notepad++  8.9.9.1 ProductCode: notepad++ winget\r\n\
Notepad Next dail8859.NotepadNext 0.15    Tag: notepad++         winget\r\n";
        let p = parse_table(text, false);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].name, "Notepad++");
        assert_eq!(p[0].id, "Notepad++.Notepad++");
        assert_eq!(p[0].version, "8.9.9.1");
        assert_eq!(p[0].source, "winget");
        assert_eq!(p[1].name, "Notepad Next");
    }

    #[test]
    fn parses_upgrades_and_skips_footer() {
        let text = "Name                    Id                     Version Available Source\n\
----------------------------------------------------------------------\n\
EaseUS Partition Master EaseUS.PartitionMaster < 20.11 20.11     winget\n\
Spotify                 Spotify.Spotify        1.2.99  1.3.13    winget\n\
2 upgrades available.\n";
        let p = parse_table(text, true);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].version, "< 20.11");
        assert_eq!(p[0].available, "20.11");
        assert_eq!(p[1].id, "Spotify.Spotify");
    }

    #[test]
    fn no_results_gives_empty_list() {
        assert!(parse_table("No package found matching input criteria.\n", false).is_empty());
    }

    #[test]
    fn parses_show_multiline_description() {
        let text = "Found Notepad++ [Notepad++.Notepad++]\n\
Version: 8.9.9.1\n\
Publisher: Notepad++ Team\n\
Description:\n  A free source code editor.\n  It supports many languages.\n\
Homepage: https://notepad-plus-plus.org/\n\
License: GPL-3.0\n";
        let d = parse_show(text);
        let get = |k: &str| d.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone()).unwrap();
        assert_eq!(get("Version"), "8.9.9.1");
        assert_eq!(get("Description"), "A free source code editor.\nIt supports many languages.");
        assert_eq!(get("Homepage"), "https://notepad-plus-plus.org/");
    }

    #[test]
    fn system_components_are_spotted() {
        assert!(is_system("Microsoft Visual C++ 2015-2022 Redistributable (x64)", "Microsoft.VCRedist.2015+.x64"));
        assert!(is_system(".NET CodeContracts", "Microsoft.DotNet.CodeContracts"));
        assert!(is_system("Microsoft Edge WebView2 Runtime", "Microsoft.EdgeWebView2Runtime"));
        assert!(is_system("NVIDIA Graphics Driver", "Nvidia.GraphicsDriver"));
        assert!(!is_system("Discord", "Discord.Discord"));
        assert!(!is_system("OBS Studio", "OBSProject.OBSStudio"));
        assert!(!is_system("Visual Studio Code", "Microsoft.VisualStudioCode"));
        assert!(!is_system("Sdkman", "Foo.Sdkman")); // "sdk" only as its own word
    }

    #[test]
    fn installer_info() {
        let sha = "AB".repeat(32);
        let t = format!("Found Claude [Anthropic.Claude]\r\nVersion: 19.9903.1\r\nInstaller:\r\n  Installer Type: exe\r\n  Installer Url: \r\nhttps://downloads.claude.ai/x/Claude.exe\r\n  Installer SHA256: {sha}\r\n");
        let i = parse_installer(&t).unwrap();
        assert_eq!((i.id.as_str(), i.version.as_str()), ("Anthropic.Claude", "19.9903.1"));
        assert_eq!(i.url, "https://downloads.claude.ai/x/Claude.exe");
        assert!(i.cache_path().unwrap().ends_with(format!("WinGet/Anthropic.Claude.19.9903.1/{}", sha.to_lowercase())));
        assert!(parse_installer(&t.replace("https://", "http://")).is_none());
        assert!(Installer { version: "< 2".into(), ..i }.cache_path().is_none());
    }

    #[test]
    fn stages_from_the_screen() {
        let l = |s: &str| vec!["Found x".to_string(), s.to_string()];
        assert_eq!(progress_from(&l("\u{2588}\u{2592} 1.0 MB / 4.0 MB")), Some(Progress::Download(0.25)));
        assert_eq!(progress_from(&l("Starting package install...")), Some(Progress::Installing));
        assert_eq!(progress_from(&l("Successfully installed")), None);
    }

    #[test]
    fn progress_lines() {
        let p = parse_progress("  ██████████████▒▒▒▒▒▒▒▒▒▒  12.0 MB / 48.0 MB").unwrap();
        assert!((p - 0.25).abs() < 0.001);
        assert_eq!(parse_progress("  ████████▒▒▒▒  50%"), Some(0.5));
        assert_eq!(parse_progress("  1.00 GB / 2.00 GB"), Some(0.5));
        assert_eq!(parse_progress("Successfully verified installer hash"), None);
        assert_eq!(parse_progress("Found Discord [Discord.Discord] Version 1.0"), None);
    }

    #[test]
    fn local_search_ranks_best_matches_first() {
        let text = [
            "BetterDiscord CLI\tbetterdiscord.cli\t1.0\n",
            "Beeper\tBeeper.Beeper\t4.3\n",
            "Discord\tDiscord.Discord\t1.0.9274\n",
            "Discord (x86)\tDiscord.Discord.x86\t1.0\n",
            "Café Über\tCafe.Uber\t1\n",
        ];
        let all = Catalog::parse(text.concat());
        let r = search_local(&all, "discord", 10);
        let ids: Vec<&str> = r.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["Discord.Discord", "Discord.Discord.x86", "betterdiscord.cli"]);
        assert_eq!(search_local(&all, "über", 10).len(), 1);
        assert!(search_local(&all, "  ", 10).is_empty());
    }

    #[test]
    fn live_winget_list_finds_apps() {
        let (_, text) = run(&["list"]).unwrap();
        let found = parse_table(&text, true);
        assert!(found.len() > 5, "only {} apps; raw start:\n{:?}", found.len(), &text.chars().take(1500).collect::<String>());
    }

    #[test]
    fn live_winget_search_finds_something() {
        let r = search("notepad++", "winget").expect("search failed");
        assert!(r.iter().any(|p| p.id == "Notepad++.Notepad++"), "{r:?}");
    }
}
