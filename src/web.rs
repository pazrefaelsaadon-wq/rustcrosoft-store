//! Downloads through curl.exe, which ships with Windows 10 and 11, so the app needs
//! no HTTP or TLS library of its own (smaller exe, less RAM).

use std::path::Path;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

fn curl() -> Command {
    let sys = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()) + "\\System32\\curl.exe";
    let mut c = Command::new(if Path::new(&sys).exists() { sys } else { "curl.exe".into() });
    // -f: fail on HTTP errors, -L: follow redirects (GitHub release links redirect).
    c.args(["-fsSL", "--proto", "=https", "--connect-timeout", "10"]);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000); // no console window
    c
}

/// Downloads many files side by side in one curl. Calls `on` with each file's number and
/// HTTP status (0: no connection) the moment it's done.
pub fn download_all(files: &[(String, std::path::PathBuf)], on: &mut dyn FnMut(usize, u16)) {
    use std::io::BufRead;
    if files.is_empty() {
        return;
    }
    let mut c = curl();
    // -w to stderr, because curl holds back what it writes to stdout until the end.
    c.args(["-Z", "--parallel-immediate", "--parallel-max", "16", "--max-time", "20", "--no-show-error"])
        .args(["-w", "%{stderr}%{urlnum} %{http_code}\n"]);
    for (url, to) in files {
        c.arg("-o").arg(to).arg(url);
    }
    c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
    let mut done = vec![false; files.len()];
    if let Ok(mut child) = c.spawn() {
        if let Some(out) = child.stderr.take() {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                let mut f = line.split_whitespace().map(str::parse::<usize>);
                if let (Some(Ok(i)), Some(Ok(code))) = (f.next(), f.next()) {
                    if i < done.len() && !std::mem::replace(&mut done[i], true) {
                        on(i, code as u16);
                    }
                }
            }
        }
        let _ = child.wait();
    }
    for i in (0..files.len()).filter(|&i| !done[i]) {
        on(i, 0);
    }
}

/// Starts a download that carries on from whatever is already in `to`. The server's
/// answer is written to `headers`.
pub fn start_download(url: &str, to: &Path, headers: &Path) -> Option<std::process::Child> {
    if !url.starts_with("https://") {
        return None;
    }
    curl()
        // Give up on a connection that has gone silent for 20 seconds.
        .args(["--speed-limit", "1", "--speed-time", "20", "-C", "-", "-D"])
        .arg(headers)
        .arg("-o")
        .arg(to)
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()
}

/// The full size of a file, from the headers curl saved (redirects come first; the last
/// answer counts). Knows about resumed downloads: "Content-Range: bytes 500-999/1000".
pub fn total_size(headers: &str) -> Option<u64> {
    let text = headers.replace("\r\n", "\n");
    let last = text.trim_start().split("\n\n").filter(|b| b.starts_with("HTTP/")).last()?;
    let code = last.split_whitespace().nth(1)?;
    let field = |name: &str| {
        last.lines().filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim())
    };
    match code {
        "200" => field("content-length")?.parse().ok(),
        "206" => field("content-range")?.rsplit('/').next()?.parse().ok(),
        _ => None,
    }
    .filter(|n| *n > 0)
}

/// Like `download`, reporting progress (0..1) from curl's progress meter as it goes.
pub fn download_progress(url: &str, to: &Path, max_secs: u32, on: &dyn Fn(f32)) -> bool {
    use std::io::Read;
    if !url.starts_with("https://") {
        return false;
    }
    let mut c = curl();
    // The progress meter ("####   45.6%") goes to stderr; -s from curl() would hide it, so turn it back on.
    c.args(["--no-silent", "-#", "--max-time", &max_secs.to_string(), "-o"])
        .arg(to)
        .arg(url)
        .stderr(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null());
    let Ok(mut child) = c.spawn() else { return false };
    if let Some(mut err) = child.stderr.take() {
        let (mut buf, mut seg) = ([0u8; 512], Vec::new());
        while let Ok(n) = err.read(&mut buf) {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                if b == b'\r' || b == b'\n' {
                    let s = String::from_utf8_lossy(&seg);
                    if let Some(p) = s.split_whitespace().last().and_then(|w| w.strip_suffix('%')).and_then(|p| p.parse::<f32>().ok()) {
                        on((p / 100.0).clamp(0.0, 1.0));
                    }
                    seg.clear();
                } else {
                    seg.push(b);
                }
            }
        }
    }
    let ok = child.wait().map(|s| s.success()).unwrap_or(false);
    if !ok {
        let _ = std::fs::remove_file(to);
    }
    ok
}

/// Fetches a small https resource as text.
pub fn get_text(url: &str) -> Option<String> {
    if !url.starts_with("https://") {
        return None;
    }
    let out = curl().args(["--max-time", "20"]).arg(url).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The host part of a URL, lowercased: "https://www.Foo.com/x" -> "www.foo.com".
pub fn host(url: &str) -> Option<String> {
    let rest = url.trim().split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?.split('@').last()?.split(':').next()?;
    let host = host.to_ascii_lowercase();
    let valid = host.contains('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    valid.then_some(host)
}

/// SHA-256 of a byte slice, as lowercase hex. Used to check downloaded updates.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
        0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
        0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
        0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_values() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let long = vec![b'a'; 1000];
        assert_eq!(sha256_hex(&long), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }

    #[test]
    fn sizes_from_headers() {
        let h = "HTTP/1.1 302 Found\r\nContent-Length: 0\r\n\r\nHTTP/2 200 \r\ncontent-length: 1234\r\n\r\n";
        assert_eq!(total_size(h), Some(1234));
        assert_eq!(total_size("HTTP/1.1 302 Found\r\nContent-Length: 10\r\n\r\n"), None);
        assert_eq!(total_size("HTTP/1.1 206 Partial\r\nContent-Length: 5\r\nContent-Range: bytes 5-9/10\r\n\r\n"), Some(10));
        assert_eq!(total_size(""), None);
    }

    #[test]
    fn hosts() {
        assert_eq!(host("https://www.OBSproject.com/download").as_deref(), Some("www.obsproject.com"));
        assert_eq!(host("http://7-zip.org:80/").as_deref(), Some("7-zip.org"));
        assert_eq!(host("not a url"), None);
        assert_eq!(host("https://localhost/"), None);
    }
}
