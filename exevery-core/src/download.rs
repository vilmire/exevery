//! Large downloads: resumed, retried over a new connection when one is slow,
//! and stopped when the user cancels. Every caller checks the file's sha256,
//! so a server that resumes wrongly is caught there.

use anyhow::{Context, Result, bail};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The slowest each try may be: bytes a second, and for how many seconds. A
/// server can crawl while another one with the same file is fast, so a slow try
/// is dropped and the next goes on from there, over another route where one is
/// known. The later tries use the fastest route and end only when it stalls.
/// There is no `--max-time`: it would end a slow but working download.
const TRIES: [(u32, u32); 6] = [
    (QUICK, 10),
    (QUICK, 10),
    (QUICK, 10),
    (1024, 60),
    (1024, 60),
    (1024, 60),
];
const QUICK: u32 = 200 * 1024;
/// The bar while another route is known. On a line that is slow everywhere this
/// costs three connections; what they brought is kept.
const QUICK_WITH_ROUTES: u32 = 1024 * 1024;

/// Microsoft's downloads come from two delivery networks. Its DNS picks one,
/// which can be the far one for the user, and connecting again usually reaches
/// the same one. Only the address differs; the name curl asks for and checks
/// the certificate against stays Microsoft's.
const MICROSOFT_ROUTES: [&str; 2] = [
    "download.microsoft.com:443:download.microsoft.com.edgekey.net:443",
    "download.microsoft.com:443:fg.microsoft.map.fastly.net:443",
];

/// curl's `--connect-to` values to try for `url`; none is the DNS's choice.
fn routes(url: &str) -> Vec<Option<&'static str>> {
    let mut routes = vec![None];
    if url.starts_with("https://download.microsoft.com/") {
        routes.extend(MICROSOFT_ROUTES.map(Some));
    }
    routes
}

const RETRY_DELAY: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(250);

const CANCELLED: &str = "download_cancelled";
static CANCEL_FILE: OnceLock<PathBuf> = OnceLock::new();

/// The app makes this file to stop the command's downloads.
pub fn set_cancel_file(path: Option<PathBuf>) {
    if let Some(path) = path {
        let _ = CANCEL_FILE.set(path);
    }
}

static PARENT: OnceLock<libc::pid_t> = OnceLock::new();

fn parent() -> libc::pid_t {
    // SAFETY: getppid has no arguments and cannot fail.
    unsafe { libc::getppid() }
}

/// Called first thing, so that `parent_gone` can tell.
pub fn remember_parent() {
    let _ = PARENT.set(parent());
}

/// Whether the app that started this command has quit: nobody sees a download
/// any more, and it must not be running when the app starts again.
pub fn parent_gone() -> bool {
    PARENT.get().is_some_and(|first| *first != parent())
}

fn cancelled() -> bool {
    CANCEL_FILE.get().is_some_and(|path| path.exists())
}

#[derive(Debug)]
pub(crate) struct MissingDownload;

impl std::fmt::Display for MissingDownload {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the server answered 404")
    }
}

impl std::error::Error for MissingDownload {}

pub fn is_cancelled_error(error: &anyhow::Error) -> bool {
    error.to_string() == CANCELLED
}

/// Downloads `url` to `out`, going on from what is already in it. `progress`
/// gets the file's size whenever it has changed. A failed or cancelled
/// download leaves what it has for the next one.
pub fn fetch(url: &str, out: &Path, progress: impl FnMut(u64)) -> Result<()> {
    fetch_with(
        url,
        out,
        &routes(url),
        &TRIES,
        RETRY_DELAY,
        cancelled,
        progress,
    )
}

fn fetch_with(
    url: &str,
    out: &Path,
    routes: &[Option<&str>],
    tries: &[(u32, u32)],
    delay: Duration,
    cancelled: impl Fn() -> bool,
    mut progress: impl FnMut(u64),
) -> Result<()> {
    let mut failure = String::new();
    let mut fastest = (0.0, 0);
    for (index, (speed, seconds)) in tries.iter().enumerate() {
        if index > 0 {
            std::thread::sleep(delay);
        }
        if cancelled() {
            bail!(CANCELLED);
        }
        let route = if *speed < QUICK {
            fastest.1
        } else {
            index % routes.len()
        };
        let speed = if *speed == QUICK && routes.len() > 1 {
            &QUICK_WITH_ROUTES
        } else {
            speed
        };
        let had = size(out);
        let started = Instant::now();
        // curl's own --retry is not used: it starts the file over.
        let mut command = Command::new("curl");
        if let Some(route) = routes[route] {
            command.args(["--connect-to", route]);
        }
        let child = command
            .args(["--fail", "--location", "--silent", "--show-error"])
            .args(["--connect-timeout", "30", "--continue-at", "-"])
            .args(["--speed-limit", &speed.to_string()])
            .args(["--speed-time", &seconds.to_string()])
            .args(["--write-out", "%{http_code}", "--output"])
            .arg(out)
            .arg(url)
            .stdout(Stdio::piped())
            .spawn()
            .context("failed to launch curl")?;
        let Some((exit, http)) = wait(Curl(child), out, &cancelled, &mut progress)? else {
            bail!(CANCELLED);
        };
        let rate = size(out).saturating_sub(had) as f64 / started.elapsed().as_secs_f64();
        if rate > fastest.0 {
            fastest = (rate, route);
        }
        // With --continue-at, curl may report a 404 as a receive error (56).
        // The final HTTP status is available in either case.
        if http == 404 {
            return Err(MissingDownload.into());
        }
        match exit {
            Some(0) => return Ok(()),
            // The server will not go on from there.
            Some(33) => {
                let _ = fs::remove_file(out);
            }
            // Refused for good, unless the server is only busy. 416 answers a
            // partial that is longer than the file.
            Some(22) if http == 416 => {
                let _ = fs::remove_file(out);
            }
            Some(22) if http < 500 && http != 408 && http != 429 => {
                bail!("the server answered {http}");
            }
            // The file cannot be written.
            Some(23) => bail!("curl could not write {}", out.display()),
            _ => {}
        }
        failure = match exit {
            Some(22) => format!("the server answered {http}"),
            Some(28) => "the connection was too slow".to_string(),
            Some(code) => format!("curl exited with {code}"),
            None => "curl was stopped".to_string(),
        };
        eprintln!("note: download try {} failed: {failure}", index + 1);
    }
    bail!(failure)
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Ends curl with this process. Left behind, it would write into the next
/// download's file.
struct Curl(Child);

impl Drop for Curl {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// curl's exit code and the HTTP status, or None when the user cancelled.
fn wait(
    mut curl: Curl,
    out: &Path,
    cancelled: &impl Fn() -> bool,
    progress: &mut impl FnMut(u64),
) -> Result<Option<(Option<i32>, u32)>> {
    let mut previous = None;
    let mut report = |progress: &mut dyn FnMut(u64)| {
        let bytes = size(out);
        if previous != Some(bytes) {
            progress(bytes);
            previous = Some(bytes);
        }
    };
    loop {
        report(progress);
        if let Some(status) = curl.0.try_wait()? {
            report(progress);
            // A status code is all that is in the pipe.
            let mut http = String::new();
            if let Some(mut stdout) = curl.0.stdout.take() {
                stdout.read_to_string(&mut http)?;
            }
            return Ok(Some((status.code(), http.trim().parse().unwrap_or(0))));
        }
        if cancelled() {
            return Ok(None);
        }
        if parent_gone() {
            bail!("the program that started the download is gone");
        }
        std::thread::sleep(POLL);
    }
}
