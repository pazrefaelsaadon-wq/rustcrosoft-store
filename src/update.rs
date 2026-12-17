//! Updating Rustcrosoft Store itself from its GitHub Releases.
//!
//! Each release carries `latest.json` (made by release.ps1):
//!   {"version": "0.3.0", "url": "https://github.com/OWNER/REPO/releases/download/v0.3.0/Rustcrosoft-Store-Setup.exe", "sha256": "..."}
//! The app reads the newest one from /releases/latest/download/latest.json, and if it is
//! newer, downloads the setup, checks its SHA-256, runs it silently and closes itself.

/// "owner/repo" on GitHub, from github-repo.txt. Empty means updates are turned off.
pub fn repo() -> &'static str {
    include_str!("../github-repo.txt").trim()
}

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub sha256: String,
}

/// Reads a string field from a flat JSON object. Enough for latest.json.
fn json_str(json: &str, key: &str) -> Option<String> {
    let at = json.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = json[at..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_string())
}

fn parse_version(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches('v').split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (mut a, mut b) = (parse_version(candidate), parse_version(current));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

pub fn parse_manifest(json: &str, repo: &str) -> Option<Release> {
    let r = Release {
        version: json_str(json, "version")?,
        url: json_str(json, "url")?,
        sha256: json_str(json, "sha256")?.to_ascii_lowercase(),
    };
    // Only ever download from this app's own GitHub releases.
    let ok = r.url.starts_with(&format!("https://github.com/{repo}/releases/download/"))
        && r.sha256.len() == 64
        && r.sha256.chars().all(|c| c.is_ascii_hexdigit());
    ok.then_some(r)
}

/// Ok(Some(release)) when a newer version is out, Ok(None) when up to date.
pub fn check() -> Result<Option<Release>, String> {
    let repo = repo();
    if repo.is_empty() {
        return Ok(None);
    }
    let url = format!("https://github.com/{repo}/releases/latest/download/latest.json");
    let json = crate::web::get_text(&url).ok_or("Couldn't check for a new version.")?;
    let rel = parse_manifest(&json, repo).ok_or("The update info looks wrong.")?;
    Ok(is_newer(&rel.version, CURRENT).then_some(rel))
}

/// Downloads and checks the new setup, starts it, and returns. The caller then quits,
/// so the setup can replace the exe. Setup re-opens the app when it's done.
pub fn install(rel: &Release, on: &dyn Fn(f32)) -> Result<(), String> {
    let path = std::env::temp_dir().join(format!("Rustcrosoft-Store-Setup-{}.exe", rel.version));
    if !crate::web::download_progress(&rel.url, &path, 300, on) {
        return Err("Couldn't download the update.".into());
    }
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    if crate::web::sha256_hex(&bytes) != rel.sha256 {
        let _ = std::fs::remove_file(&path);
        return Err("The downloaded update was damaged. Try again.".into());
    }
    std::process::Command::new(&path)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"])
        .spawn()
        .map_err(|e| format!("Couldn't start the update ({e})."))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(is_newer("0.3.0", "0.2.0"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(is_newer("0.10.0", "0.9.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
    }

    #[test]
    fn manifest() {
        let sha = "a".repeat(64);
        let good = format!(
            r#"{{ "version": "0.3.0", "url": "https://github.com/me/rs/releases/download/v0.3.0/Setup.exe", "sha256": "{sha}" }}"#
        );
        let r = parse_manifest(&good, "me/rs").unwrap();
        assert_eq!(r.version, "0.3.0");
        // A link anywhere else is refused.
        assert!(parse_manifest(&good.replace("github.com/me/rs", "evil.com/me/rs"), "me/rs").is_none());
        assert!(parse_manifest(&good, "someone/else").is_none());
    }
}
