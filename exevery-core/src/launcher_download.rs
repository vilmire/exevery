use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::json;

use crate::launcher_catalog::CATALOG;
const MAX_INSTALLER_BYTES: u64 = 512 * 1024 * 1024;
const CANCEL_MARKER: &str = ".exevery-cancel-launcher-download";

#[derive(Deserialize)]
struct Launcher {
    id: String,
    installer: Option<Installer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Installer {
    filename: String,
    #[serde(default)]
    url: String,
    delivery_host: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LauncherDefaults {
    #[serde(default)]
    app_vcruntime_programs: Vec<String>,
}

/// Whether the catalog turns `app_vcruntime` on for the launcher whose program
/// this is (a file name, matched without case).
pub(crate) fn launcher_uses_app_vcruntime(program: &str) -> bool {
    serde_json::from_value::<Vec<LauncherDefaults>>(CATALOG.clone()).is_ok_and(|catalog| {
        catalog
            .iter()
            .flat_map(|launcher| &launcher.app_vcruntime_programs)
            .any(|name| name.eq_ignore_ascii_case(program))
    })
}

fn source_for(launcher_id: &str) -> Result<Installer> {
    ensure!(
        crate::launcher_catalog::INSTALLER_POLICIES[launcher_id]["page"].is_null(),
        "select the installer from the publisher's download page"
    );
    let catalog: Vec<Launcher> = serde_json::from_value(CATALOG.clone())?;
    let installer = catalog
        .into_iter()
        .find(|launcher| launcher.id == launcher_id)
        .and_then(|launcher| launcher.installer)
        .context("this launcher has no automatic installer download")?;
    ensure!(
        Path::new(&installer.filename)
            .file_name()
            .is_some_and(|name| name == installer.filename.as_str())
            && installer.filename.ends_with(".exe"),
        "invalid launcher installer filename"
    );
    ensure!(
        https_host(&installer.url).is_some(),
        "invalid installer URL"
    );
    Ok(installer)
}

fn https_host(url: &str) -> Option<&str> {
    let (host, _) = url.strip_prefix("https://")?.split_once('/')?;
    (!host.is_empty()
        && host.contains('.')
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.')))
    .then_some(host)
}

pub(crate) fn download(launcher_id: &str, output_dir: &Path, approved_stdin: bool) -> Result<()> {
    let installer = source_for(launcher_id)?;
    let review = |url: &str| println!("{}", json!({"filename":installer.filename,"url":url}));
    if !approved_stdin {
        review(&installer.url);
        return Ok(());
    }
    let mut approved = String::new();
    std::io::stdin().take(2049).read_to_string(&mut approved)?;
    ensure!(
        approved.len() <= 2048
            && approved.bytes().all(|b| b.is_ascii_graphic())
            && !approved.contains(['"', '\\', '#'])
            && (approved == installer.url || accepts_delivery_host(&installer, &approved)),
        "unexpected installer URL"
    );
    let dir = fs::canonicalize(output_dir).context("installer staging directory is unavailable")?;
    let cancel = dir.join(CANCEL_MARKER);
    ensure!(!cancel.exists(), "launcher_download_cancelled");
    let partial = dir.join("download.partial");
    let destination = dir.join(&installer.filename);
    ensure!(
        !destination.exists(),
        "staging directory already contains an installer"
    );
    // Reserve the partial file before invoking curl so downloads cannot share it.
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&partial)
        .context("cannot create partial installer file")?;

    let result = fetch(&approved, &partial, &cancel).and_then(|redirect| {
        if let Some(url) = redirect {
            fs::remove_file(&partial)?;
            ensure!(
                accepts_delivery_host(&installer, &url),
                "unexpected redirect host"
            );
            review(&url);
            return Ok(false);
        }
        ensure!(!cancel.exists(), "launcher_download_cancelled");
        validate_executable(&partial)?;
        fs::rename(&partial, &destination).context("cannot stage verified installer file")?;
        Ok(true)
    });
    if matches!(result, Ok(false)) {
        return Ok(());
    }
    if let Err(error) = result {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    println!("{}", json!({ "asset_path": destination }));
    Ok(())
}

fn fetch(url: &str, partial: &Path, cancel: &Path) -> Result<Option<String>> {
    let mut downloader = Command::new("/usr/bin/curl")
        .env("LC_ALL", "C")
        .args([
            "--disable",
            "--fail",
            "--silent",
            "--show-error",
            "--globoff",
            "--config",
            "-",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "12",
            "--speed-limit",
            "1024",
            "--speed-time",
            "25",
            "--max-filesize",
            &MAX_INSTALLER_BYTES.to_string(),
            "--write-out",
            "%{http_code}\n%{redirect_url}",
            "--output",
        ])
        .arg(partial)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("cannot run the launcher downloader")?;
    writeln!(
        downloader.stdin.take().context("no curl input")?,
        "url = {url:?}"
    )?;
    let stdout = downloader.stdout.take().expect("piped curl stdout");
    let stderr = downloader.stderr.take().expect("piped curl stderr");
    let read = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut output = Vec::new();
            pipe.read_to_end(&mut output)?;
            Ok::<_, std::io::Error>(output)
        })
    };
    let read_stdout = read(Box::new(stdout));
    let read_stderr = read(Box::new(stderr));
    let status = loop {
        if cancel.exists() {
            let _ = downloader.kill();
            let _ = downloader.wait();
            bail!("launcher_download_cancelled");
        }
        if let Some(status) = downloader.try_wait()? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let stdout = read_stdout.join().expect("curl stdout reader")?;
    let stderr = read_stderr.join().expect("curl stderr reader")?;
    if !status.success() {
        if status.code() == Some(23)
            && String::from_utf8_lossy(&stderr).contains("No space left on device")
        {
            bail!("insufficient_disk_space: Not enough free disk space to download the installer.");
        }
        bail!("the vendor's installer download failed (curl {})", status);
    }
    let (status, next) = std::str::from_utf8(&stdout)?
        .split_once('\n')
        .context("missing HTTP status")?;
    match status {
        "200" => Ok(None),
        "301" | "302" | "303" | "307" | "308" => Ok(Some(next.to_owned())),
        _ => bail!("unexpected installer response"),
    }
}

fn accepts_delivery_host(source: &Installer, final_url: &str) -> bool {
    let allowed_host = source
        .delivery_host
        .as_deref()
        .or_else(|| https_host(&source.url));
    https_host(final_url).is_some_and(|host| Some(host) == allowed_host)
}

fn validate_executable(path: &Path) -> Result<()> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    ensure!(
        size <= MAX_INSTALLER_BYTES,
        "installer download is too large"
    );
    let mut header = [0u8; 64];
    file.read_exact(&mut header)
        .context("downloaded installer is incomplete")?;
    ensure!(
        header.starts_with(b"MZ"),
        "downloaded file is not a Windows installer"
    );
    let offset = u32::from_le_bytes(header[60..64].try_into().unwrap()) as u64;
    ensure!(
        (64..=size.saturating_sub(4)).contains(&offset),
        "invalid Windows installer header"
    );
    file.seek(SeekFrom::Start(offset))?;
    let mut signature = [0u8; 4];
    file.read_exact(&mut signature)?;
    ensure!(
        signature == *b"PE\0\0",
        "downloaded file is not a Windows executable"
    );
    Ok(())
}
