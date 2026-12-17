//! One install, update or uninstall. Downloads the installer itself, so it can show
//! progress, pause, resume and cancel, then gives the file to winget, which checks its
//! hash and installs it. Microsoft Store apps go through the Store's own download queue.
//! For the few other cases winget does the download, and its progress is read from a
//! hidden console.

use crate::winget::{self, Package, Verb};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    /// Waiting for another download or install to finish.
    Waiting,
    /// Looking up what to download.
    Preparing,
    /// Bytes so far, and the total if the server said.
    Downloading { done: u64, total: Option<u64> },
    /// winget is doing the download (0..1). It can be cancelled but not paused.
    Winget(f32),
    /// The Microsoft Store is doing the download (0..1).
    Store(f32),
    /// Setup is running. Stopping it now could leave the app half installed.
    Installing,
}

const RUN: u8 = 0;
const PAUSE: u8 = 1;
const CANCEL: u8 = 2;

pub struct Job {
    pub verb: Verb,
    stage: Mutex<Stage>,
    control: AtomicU8,
}

pub enum Outcome {
    Done,
    Failed(String),
    Cancelled,
}

/// winget can only install one thing at a time.
static INSTALLING: Mutex<()> = Mutex::new(());
/// One download at a time gives each the full speed ("Update all" queues many).
static DOWNLOADING: Mutex<()> = Mutex::new(());
static RUNNING: AtomicUsize = AtomicUsize::new(0);
static CLOSING: AtomicBool = AtomicBool::new(false);

/// Called when the app closes: cancels downloads, and waits for a setup that is already
/// running, because winget would be stopped halfway if the app went away.
pub fn finish() {
    CLOSING.store(true, Ordering::Relaxed);
    while RUNNING.load(Ordering::Relaxed) > 0 {
        std::thread::sleep(Duration::from_millis(50));
    }
}

impl Job {
    pub fn new(verb: Verb) -> Self {
        Job { verb, stage: Mutex::new(Stage::Preparing), control: AtomicU8::new(RUN) }
    }
    /// A job standing still at one stage, for preview pictures.
    pub fn still(verb: Verb, stage: Stage) -> Self {
        Job { stage: Mutex::new(stage), ..Job::new(verb) }
    }
    pub fn stage(&self) -> Stage {
        *self.stage.lock().unwrap()
    }
    pub fn paused(&self) -> bool {
        self.control.load(Ordering::Relaxed) == PAUSE && !self.cancelled()
    }
    pub fn cancelled(&self) -> bool {
        self.control.load(Ordering::Relaxed) == CANCEL || CLOSING.load(Ordering::Relaxed)
    }
    pub fn toggle_pause(&self) {
        let _ = self.control.try_update(Ordering::Relaxed, Ordering::Relaxed, |c| match c {
            RUN => Some(PAUSE),
            PAUSE => Some(RUN),
            _ => None,
        });
    }
    pub fn cancel(&self) {
        self.control.store(CANCEL, Ordering::Relaxed);
    }
    pub fn can_pause(&self) -> bool {
        matches!(self.stage(), Stage::Downloading { .. } | Stage::Store(_))
    }
    pub fn can_cancel(&self) -> bool {
        self.verb != Verb::Uninstall && self.stage() != Stage::Installing && !self.cancelled()
    }

    fn set(&self, stage: Stage, repaint: &dyn Fn()) {
        // The lock is let go before `repaint`, which may want to read the stage.
        let before = std::mem::replace(&mut *self.stage.lock().unwrap(), stage);
        if before != stage {
            repaint();
        }
    }

    /// Takes a turn, staying cancellable while it waits.
    fn turn<'a>(&self, lock: &'a Mutex<()>, repaint: &dyn Fn()) -> Option<std::sync::MutexGuard<'a, ()>> {
        loop {
            if self.cancelled() {
                return None;
            }
            if let Ok(g) = lock.try_lock() {
                return Some(g);
            }
            self.set(Stage::Waiting, repaint);
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Does the whole job. Runs on its own thread.
    pub fn run(&self, pkg: &Package, repaint: &(dyn Fn() + Sync)) -> Outcome {
        RUNNING.fetch_add(1, Ordering::Relaxed);
        let outcome = self.work(pkg, repaint);
        RUNNING.fetch_sub(1, Ordering::Relaxed);
        outcome
    }

    fn work(&self, pkg: &Package, repaint: &(dyn Fn() + Sync)) -> Outcome {
        if self.verb != Verb::Uninstall {
            let Some(_turn) = self.turn(&DOWNLOADING, repaint) else { return Outcome::Cancelled };
            self.set(Stage::Preparing, repaint);
            if !is_store(pkg) {
                if let Some(i) = winget::installer(&pkg.id) {
                    // If this fails, winget gets to try the download its own way.
                    self.download(&i, repaint);
                }
            }
            if self.cancelled() {
                return Outcome::Cancelled;
            }
        }
        let Some(_turn) = self.turn(&INSTALLING, repaint) else { return Outcome::Cancelled };
        self.set(if self.verb == Verb::Uninstall { Stage::Installing } else { Stage::Preparing }, repaint);
        // Store ids starting with XP are ordinary installers that winget downloads itself.
        let store = is_store(pkg) && pkg.id.starts_with('9') && self.verb != Verb::Uninstall;
        let done = AtomicBool::new(false);
        let (ok, text) = std::thread::scope(|s| {
            if store {
                s.spawn(|| self.follow_store(&pkg.id, &done, repaint));
            }
            let r = winget::act(
                self.verb,
                pkg,
                &mut |p| match p {
                    // winget says "installing" before a Store download has even begun.
                    _ if store => {}
                    winget::Progress::Download(f) => self.set(Stage::Winget(f), repaint),
                    winget::Progress::Installing => self.set(Stage::Installing, repaint),
                },
                // Never interrupt a setup that has already started.
                &|| self.cancelled() && self.stage() != Stage::Installing,
            );
            done.store(true, Ordering::Relaxed);
            r
        });
        match (ok, self.cancelled()) {
            (true, _) => Outcome::Done,
            (false, true) => Outcome::Cancelled,
            (false, false) => Outcome::Failed(text),
        }
    }

    /// Keeps the job and the Store's queue in step until winget is done.
    fn follow_store(&self, id: &str, done: &AtomicBool, repaint: &dyn Fn()) {
        use crate::store::{Queue, State};
        let Some(queue) = Queue::open() else { return };
        let mut cancelled = false;
        let mut paused = false;
        while !done.load(Ordering::Relaxed) {
            let state = queue.state(id);
            match state {
                Some(State::Downloading(f)) => self.set(Stage::Store(f), repaint),
                Some(State::Installing) => self.set(Stage::Installing, repaint),
                _ => {}
            }
            if state.is_some() {
                if self.cancelled() && !cancelled && self.stage() != Stage::Installing {
                    queue.cancel(id);
                    cancelled = true;
                } else if !cancelled && self.paused() != paused {
                    paused = !paused;
                    if paused {
                        queue.pause(id);
                    } else {
                        queue.resume(id);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Downloads the installer to where winget looks for one it already has.
    fn download(&self, i: &winget::Installer, repaint: &dyn Fn()) -> bool {
        let Some(target) = i.cache_path() else { return false };
        if target.exists() {
            return true;
        }
        let Some(dir) = winget::data_dir().map(|d| d.join("downloads")) else { return false };
        if std::fs::create_dir_all(&dir).is_err() {
            return false;
        }
        let part = dir.join(format!("{}.part", i.sha256));
        let ok = self.fetch(&i.url, &part, repaint);
        if self.cancelled() {
            remove(&part);
            return false;
        }
        // Moving needs both on one drive; copy when they aren't.
        let moved = ok
            && target.parent().is_some_and(|p| std::fs::create_dir_all(p).is_ok())
            && (std::fs::rename(&part, &target).is_ok() || std::fs::copy(&part, &target).is_ok());
        remove(&part);
        moved
    }

    /// Downloads `url` into `part`. Pausing stops curl; resuming carries on from the
    /// bytes already there.
    fn fetch(&self, url: &str, part: &Path, repaint: &dyn Fn()) -> bool {
        let headers = part.with_extension("head");
        let size = || std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
        let mut total = None;
        let mut retries = 3;
        let ok = loop {
            while self.paused() {
                std::thread::sleep(Duration::from_millis(100));
            }
            if self.cancelled() {
                break false;
            }
            let start = size();
            let _ = std::fs::remove_file(&headers);
            let Some(mut child) = crate::web::start_download(url, part, &headers) else { break false };
            let status = loop {
                if self.paused() || self.cancelled() {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                if total.is_none() {
                    total = std::fs::read_to_string(&headers).ok().and_then(|h| crate::web::total_size(&h));
                }
                self.set(Stage::Downloading { done: size(), total }, repaint);
                match child.try_wait() {
                    Ok(Some(s)) => break Some(s.success()),
                    Ok(None) => std::thread::sleep(Duration::from_millis(80)),
                    Err(_) => break Some(false),
                }
            };
            match status {
                None => repaint(), // paused or cancelled
                Some(true) => break true,
                // Everything was already there when it was paused.
                Some(false) if start > 0 && Some(size()) == total => break true,
                Some(false) if retries == 0 => break false,
                Some(false) => {
                    retries -= 1;
                    if size() == start && start > 0 {
                        remove(part); // this server can't resume: start over
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        };
        let _ = std::fs::remove_file(&headers);
        ok
    }
}

fn is_store(pkg: &Package) -> bool {
    pkg.source.eq_ignore_ascii_case("msstore") || crate::icons::guess_source(&pkg.id) == "msstore"
}

/// Deletes a file, waiting a moment if a just-stopped curl still holds it.
fn remove(p: &Path) {
    for _ in 0..10 {
        match std::fs::remove_file(p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(50)),
            _ => return,
        }
    }
}

/// Clears downloads left over from a time the app was closed in the middle of one.
pub fn clean_leftovers() {
    if let Some(dir) = winget::data_dir().map(|d: PathBuf| d.join("downloads")) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real download of a 60 MB file: pause, check it stands still, resume, finish, check.
    #[test]
    #[ignore]
    fn live_pause_resume_cancel() {
        let i = winget::installer("VideoLAN.VLC").expect("installer info");
        println!("{i:?}");
        let part = std::env::temp_dir().join("rc-job-test.part");
        let _ = std::fs::remove_file(&part);
        let wait = |job: &Job| loop {
            if let Stage::Downloading { done, total: Some(t) } = job.stage() {
                if done > t / 20 { break (done, t); }
            }
            std::thread::sleep(Duration::from_millis(5));
        };

        let job = Job::new(Verb::Install);
        std::thread::scope(|s| {
            let h = s.spawn(|| job.fetch(&i.url, &part, &|| {}));
            wait(&job);
            job.toggle_pause();
            std::thread::sleep(Duration::from_millis(600));
            let a = std::fs::metadata(&part).unwrap().len();
            std::thread::sleep(Duration::from_millis(1000));
            let b = std::fs::metadata(&part).unwrap().len();
            println!("paused at {a}, a second later {b}, stage {:?}", job.stage());
            assert_eq!(a, b);
            job.toggle_pause();
            assert!(h.join().unwrap());
        });
        let Stage::Downloading { total: Some(t), .. } = job.stage() else { panic!() };
        assert_eq!(std::fs::metadata(&part).unwrap().len(), t);
        assert_eq!(crate::web::sha256_hex(&std::fs::read(&part).unwrap()), i.sha256, "resumed file is intact");
        let _ = std::fs::remove_file(&part);

        let job = Job::new(Verb::Install);
        std::thread::scope(|s| {
            let h = s.spawn(|| job.download(&winget::Installer { version: "rc-test".into(), ..i.clone() }, &|| {}));
            wait(&job);
            job.cancel();
            assert!(!h.join().unwrap());
        });
        let left = winget::data_dir().unwrap().join("downloads").join(format!("{}.part", i.sha256));
        assert!(!left.exists(), "cancel removes the partial file");
    }

    /// Runs a job, printing each stage, and cancels it when `stop` says so.
    fn watch(job: &Job, pkg: &Package, stop: impl Fn(Stage) -> bool + Sync) -> Outcome {
        let last = Mutex::new(None);
        let outcome = job.run(pkg, &|| {
            let s = job.stage();
            if last.lock().unwrap().replace(s) != Some(s) {
                println!("{s:?}");
            }
            if stop(s) && job.can_cancel() {
                println!("-> cancel");
                job.cancel();
            }
        });
        match &outcome {
            Outcome::Done => println!("done"),
            Outcome::Cancelled => println!("cancelled"),
            Outcome::Failed(e) => println!("failed: {e}"),
        }
        outcome
    }

    /// Really installs a 1 MB tool, then removes it again.
    #[test]
    #[ignore]
    fn live_install_and_uninstall() {
        let pkg = Package { id: "jqlang.jq".into(), source: "winget".into(), ..Default::default() };
        assert!(matches!(watch(&Job::new(Verb::Install), &pkg, |_| false), Outcome::Done));
        assert!(matches!(watch(&Job::new(Verb::Uninstall), &pkg, |_| false), Outcome::Done));
    }

    /// Starts a Microsoft Store download (VLC), pauses it, resumes it, then cancels it.
    #[test]
    #[ignore]
    fn live_store_pause_and_cancel() {
        let pkg = Package { id: "9NBLGGH4VVNH".into(), source: "msstore".into(), ..Default::default() };
        let job = Job::new(Verb::Install);
        let start = std::time::Instant::now();
        std::thread::scope(|s| {
            let h = s.spawn(|| watch(&job, &pkg, |_| false));
            let until = |f: &dyn Fn(Stage) -> bool| {
                while !f(job.stage()) && start.elapsed().as_secs() < 200 {
                    std::thread::sleep(Duration::from_millis(50));
                }
                println!("{:.1}s {:?}", start.elapsed().as_secs_f32(), job.stage());
            };
            until(&|s| matches!(s, Stage::Store(f) if f > 0.0));
            job.toggle_pause();
            std::thread::sleep(Duration::from_secs(6));
            let a = job.stage();
            std::thread::sleep(Duration::from_secs(8));
            println!("paused: {a:?} then {:?}; queue says paused: {}", job.stage(),
                matches!(crate::store::Queue::open().unwrap().state(&pkg.id), Some(crate::store::State::Paused)));
            job.toggle_pause();
            std::thread::sleep(Duration::from_secs(5));
            println!("resumed: {:?}, can cancel: {}", job.stage(), job.can_cancel());
            job.cancel();
            let r = h.join().unwrap();
            println!("{:.1}s", start.elapsed().as_secs_f32());
            assert!(matches!(r, Outcome::Cancelled));
        });
    }
}
