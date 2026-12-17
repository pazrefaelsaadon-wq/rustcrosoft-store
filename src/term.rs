//! Runs winget inside a hidden Windows pseudo console. winget only reports live progress
//! when it is drawing to a real console, so this gives it one and reads the screen back.

use std::ffi::c_void;
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::FromRawHandle;

type Handle = *mut c_void;

#[repr(C)]
struct StartupInfoEx {
    cb: u32,
    _a: [usize; 3],
    _b: [u32; 8],
    _c: [u16; 2],
    _d: usize,
    _std: [usize; 3],
    attrs: *mut c_void,
}

#[repr(C)]
struct ProcessInfo {
    process: Handle,
    thread: Handle,
    pid: u32,
    tid: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreatePipe(read: *mut Handle, write: *mut Handle, attrs: *const c_void, size: u32) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn CreatePseudoConsole(size: u32, input: Handle, output: Handle, flags: u32, out: *mut Handle) -> i32;
    fn ClosePseudoConsole(h: Handle);
    fn InitializeProcThreadAttributeList(list: *mut c_void, n: u32, flags: u32, size: *mut usize) -> i32;
    fn UpdateProcThreadAttribute(
        list: *mut c_void, flags: u32, attr: usize, value: *mut c_void, size: usize, prev: *mut c_void, ret: *mut usize,
    ) -> i32;
    fn DeleteProcThreadAttributeList(list: *mut c_void);
    fn CreateProcessW(
        app: *const u16, cmd: *mut u16, pa: *const c_void, ta: *const c_void, inherit: i32, flags: u32,
        env: *const c_void, dir: *const u16, si: *const StartupInfoEx, pi: *mut ProcessInfo,
    ) -> i32;
    fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    fn GetExitCodeProcess(h: Handle, code: *mut u32) -> i32;
    fn TerminateProcess(h: Handle, code: u32) -> i32;
    fn SetConsoleCtrlHandler(handler: *const c_void, add: i32) -> i32;
}

const COLS: usize = 200;
const ROWS: usize = 40;

/// What is on the console's screen. Understands just enough escape codes to place text.
pub struct Screen {
    cells: Vec<Vec<char>>,
    x: usize,
    y: usize,
    /// Bytes of an unfinished character or escape code, kept for the next read.
    rest: Vec<u8>,
}

impl Screen {
    pub fn new() -> Self {
        Screen { cells: vec![vec![' '; COLS]; ROWS], x: 0, y: 0, rest: Vec::new() }
    }

    fn newline(&mut self) {
        if self.y + 1 < ROWS {
            self.y += 1;
        } else {
            self.cells.remove(0);
            self.cells.push(vec![' '; COLS]);
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.rest.extend_from_slice(bytes);
        let data = std::mem::take(&mut self.rest);
        let mut i = 0;
        while i < data.len() {
            let b = data[i];
            match b {
                0x1b => match self.escape(&data[i..]) {
                    Some(n) => i += n,
                    None => break,
                },
                b'\r' => {
                    self.x = 0;
                    i += 1;
                }
                b'\n' => {
                    self.newline();
                    i += 1;
                }
                8 => {
                    self.x = self.x.saturating_sub(1);
                    i += 1;
                }
                0..=0x1f => i += 1,
                _ => {
                    let n = match b {
                        0xf0.. => 4,
                        0xe0.. => 3,
                        0xc0.. => 2,
                        _ => 1,
                    };
                    if i + n > data.len() {
                        break;
                    }
                    let c = std::str::from_utf8(&data[i..i + n]).ok().and_then(|s| s.chars().next()).unwrap_or('?');
                    if self.x >= COLS {
                        self.x = 0;
                        self.newline();
                    }
                    self.cells[self.y][self.x] = c;
                    self.x += 1;
                    i += n;
                }
            }
        }
        self.rest = data[i..].to_vec();
    }

    /// Handles one escape code; returns its length, or None if it isn't complete yet.
    fn escape(&mut self, s: &[u8]) -> Option<usize> {
        match *s.get(1)? {
            b'[' => {
                let end = 2 + s[2..].iter().position(|b| (0x40..=0x7e).contains(b))?;
                let args: Vec<usize> =
                    String::from_utf8_lossy(&s[2..end]).split(';').map(|a| a.parse().unwrap_or(0)).collect();
                let n = args[0].max(1);
                match s[end] {
                    b'H' | b'f' => {
                        self.y = (n - 1).min(ROWS - 1);
                        self.x = (args.get(1).copied().unwrap_or(1).max(1) - 1).min(COLS - 1);
                    }
                    b'A' => self.y = self.y.saturating_sub(n),
                    b'B' => self.y = (self.y + n).min(ROWS - 1),
                    b'C' => self.x = (self.x + n).min(COLS - 1),
                    b'D' => self.x = self.x.saturating_sub(n),
                    b'G' => self.x = (n - 1).min(COLS - 1),
                    b'X' => {
                        let end = (self.x + n).min(COLS);
                        let x = self.x.min(end);
                        self.cells[self.y][x..end].fill(' ');
                    }
                    b'K' => {
                        let (a, b) = match args[0] {
                            0 => (self.x.min(COLS), COLS),
                            1 => (0, (self.x + 1).min(COLS)),
                            _ => (0, COLS),
                        };
                        self.cells[self.y][a..b].fill(' ');
                    }
                    b'J' if args[0] >= 2 => self.cells.iter_mut().for_each(|r| r.fill(' ')),
                    b'J' => {
                        let x = self.x.min(COLS);
                        self.cells[self.y][x..].fill(' ');
                        self.cells[self.y + 1..].iter_mut().for_each(|r| r.fill(' '));
                    }
                    _ => {}
                }
                Some(end + 1)
            }
            b']' => {
                // A window title: ends with BEL or ESC \
                let p = s[2..].iter().position(|b| *b == 7 || *b == 0x1b)? + 2;
                if s[p] == 7 {
                    Some(p + 1)
                } else {
                    s.get(p + 1).map(|_| p + 2)
                }
            }
            b'(' | b')' => s.get(2).map(|_| 3),
            _ => Some(2),
        }
    }

    /// The lines with text on them, top to bottom.
    pub fn lines(&self) -> Vec<String> {
        self.cells
            .iter()
            .map(|r| r.iter().collect::<String>().trim().to_string())
            .filter(|l| !l.is_empty())
            .collect()
    }
}

/// Quotes one command line argument the way Windows programs expect.
fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.into();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        let n = if c == '"' { slashes * 2 + 1 } else { slashes };
        out.extend(std::iter::repeat_n('\\', n));
        slashes = 0;
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

/// Runs a program in a hidden console. `on` sees the screen after every change;
/// `cancelled` is polled, and once true the program is sent Ctrl+C. It gets two minutes to
/// stop by itself: killing winget earlier leaves its download running in the background.
/// Returns (succeeded, final screen).
pub fn run(args: &[&str], on: &mut dyn FnMut(&Screen), cancelled: &(dyn Fn() -> bool + Sync)) -> Result<(bool, Screen), String> {
    let mut cmd: Vec<u16> =
        args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ").encode_utf16().chain([0]).collect();
    let fail = |what: &str| format!("{what} ({})", std::io::Error::last_os_error());
    unsafe {
        let null = std::ptr::null_mut();
        let (mut in_r, mut in_w, mut out_r, mut out_w) = (null, null, null, null);
        if CreatePipe(&mut in_r, &mut in_w, std::ptr::null(), 0) == 0 {
            return Err(fail("Could not start winget"));
        }
        if CreatePipe(&mut out_r, &mut out_w, std::ptr::null(), 0) == 0 {
            CloseHandle(in_r);
            CloseHandle(in_w);
            return Err(fail("Could not start winget"));
        }
        let mut input = File::from_raw_handle(in_w);
        let mut output = File::from_raw_handle(out_r);
        let mut console: Handle = null;
        let hr = CreatePseudoConsole(COLS as u32 | (ROWS as u32) << 16, in_r, out_w, 0, &mut console);
        CloseHandle(in_r);
        CloseHandle(out_w);
        if hr != 0 {
            return Err(format!("Could not start winget (console error {hr:#x})"));
        }

        const PSEUDOCONSOLE: usize = 0x0002_0016;
        const EXTENDED_STARTUPINFO: u32 = 0x0008_0000;
        const USE_STD_HANDLES: u32 = 0x100;
        let mut size = 0usize;
        InitializeProcThreadAttributeList(null, 1, 0, &mut size);
        let mut list = vec![0usize; size.div_ceil(8).max(1)];
        let attrs = list.as_mut_ptr() as *mut c_void;
        InitializeProcThreadAttributeList(attrs, 1, 0, &mut size);
        UpdateProcThreadAttribute(attrs, 0, PSEUDOCONSOLE, console, 8, null, std::ptr::null_mut());
        let mut si: StartupInfoEx = std::mem::zeroed();
        si.cb = std::mem::size_of::<StartupInfoEx>() as u32;
        si._b[7] = USE_STD_HANDLES; // with null handles: don't leak our own stdout to winget
        si.attrs = attrs;
        let mut pi: ProcessInfo = std::mem::zeroed();
        // Programs inherit "ignore Ctrl+C" from whoever started them; make sure it's off,
        // or cancelling would do nothing.
        SetConsoleCtrlHandler(std::ptr::null(), 0);
        let ok = CreateProcessW(
            std::ptr::null(), cmd.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, EXTENDED_STARTUPINFO,
            std::ptr::null(), std::ptr::null(), &si, &mut pi,
        );
        let err = fail("Could not start winget");
        DeleteProcThreadAttributeList(attrs);
        if ok == 0 {
            // Nobody else reads the pipe: drop it so closing the console can't wait on us.
            drop(output);
            ClosePseudoConsole(console);
            return Err(format!("{err}. Is App Installer up to date?"));
        }
        CloseHandle(pi.thread);

        let (process, con) = (pi.process as usize, console as usize);
        let mut screen = Screen::new();
        std::thread::scope(|s| {
            s.spawn(move || {
                let mut asked: Option<std::time::Instant> = None;
                while WaitForSingleObject(process as Handle, 100) != 0 {
                    if !cancelled() {
                        continue;
                    }
                    match asked {
                        None => {
                            let _ = input.write_all(b"\x03");
                            asked = Some(std::time::Instant::now());
                        }
                        Some(t) if t.elapsed().as_secs() >= 120 => {
                            TerminateProcess(process as Handle, 1);
                        }
                        _ => {}
                    }
                }
                // Ends the read loop below.
                ClosePseudoConsole(con as Handle);
            });
            let mut buf = [0u8; 8192];
            while let Ok(n) = output.read(&mut buf) {
                if n == 0 {
                    break;
                }
                screen.feed(&buf[..n]);
                on(&screen);
            }
            drop(output);
        });
        let mut code = 1u32;
        GetExitCodeProcess(pi.process, &mut code);
        CloseHandle(pi.process);
        Ok((code == 0, screen))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_follows_partial_redraws() {
        let mut s = Screen::new();
        s.feed("\x1b[2J\x1b[HFound jq\r\n  \u{2588}\u{2592}  1.0 MB / 9.0 MB".as_bytes());
        assert_eq!(s.lines()[1], "\u{2588}\u{2592}  1.0 MB / 9.0 MB");
        // The console only resends the characters that changed.
        s.feed(b"\x1b[2;7H5");
        assert!(s.lines()[1].contains("5.0 MB / 9.0 MB"), "{:?}", s.lines());
        // An escape code and a character split between two reads.
        s.feed(b"\x1b[2");
        s.feed(b"K\r\xe2\x96");
        s.feed(b"\x88ok");
        assert_eq!(s.lines()[1], "\u{2588}ok");
    }

    #[test]
    fn quoting() {
        assert_eq!(quote("--id"), "--id");
        assert_eq!(quote("a b"), "\"a b\"");
        assert_eq!(quote("a\"b\\"), "\"a\\\"b\\\\\"");
    }

    /// Downloads a real installer through winget into a temp folder (nothing is installed).
    #[test]
    #[ignore]
    fn live_progress_and_cancel() {
        let dir = std::env::temp_dir().join("rc-term-test");
        let d = dir.display().to_string();
        let args = ["winget", "download", "--id", "Inkscape.Inkscape", "--exact", "--source", "winget", "-d", &d,
            "--accept-source-agreements", "--accept-package-agreements", "--disable-interactivity"];
        let mut seen = Vec::new();
        let mut asked = None;
        let stop = std::sync::atomic::AtomicBool::new(false);
        let r = run(&args, &mut |s| {
            for l in s.lines() {
                if let Some(p) = crate::winget::parse_progress(&l) {
                    if seen.last() != Some(&p) { seen.push(p); }
                    if p > 0.05 { asked.get_or_insert_with(std::time::Instant::now); stop.store(true, std::sync::atomic::Ordering::Relaxed); }
                }
            }
        }, &|| stop.load(std::sync::atomic::Ordering::Relaxed)).unwrap();
        println!("stopped after {:?}", asked.map(|a| a.elapsed()));
        println!("ok={} seen={seen:?}\n{:#?}", r.0, r.1.lines());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(asked.unwrap().elapsed().as_secs() < 8, "had to be killed");
        assert!(!r.0, "should have been cancelled");
    }
}
