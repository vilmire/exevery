//! Microsoft .NET Framework 4.8 in every new app's prefix.
//!
//! Wine Mono, which the runtime ships, runs most .NET programs, but some call
//! what Mono does not implement. Microsoft's own runtime runs those too, so new
//! prefixes get it by default:
//!
//! - Microsoft's installers are fetched once (pinned, verified) into the data
//!   dir, when the user's setting allows it (on unless turned off).
//! - A base prefix with .NET 4.8 is built once per runtime revision
//!   (`dotnet-base/<revision>`), by `profiles/common/dotnet48-install.sh`
//!   run through the runner's owned install.
//! - A new app's prefix starts as an APFS clone of that base (`seed_prefix`):
//!   instant, and only what the app changes takes space.
//! - An existing prefix can have it installed (`install_into`).
//! - The bases of earlier revisions go once this one is there
//!   (`remove_earlier_bases`).
//!
//! With Microsoft's CLR in a prefix, launches load its mscoree
//! (`container::launch_env::prefix_has_microsoft_dotnet`), and the runner does
//! not install Wine Mono's registration there.

use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::redist::RedistSource;

/// Microsoft's offline installer for .NET Framework 4.8.
pub const NDP48: RedistSource = RedistSource {
    url: "https://download.microsoft.com/download/f/3/a/f3a6af84-da23-40a5-8d1c-49cc10c8e76f/NDP48-x86-x64-AllOS-ENU.exe",
    sha256: "0a3a390c47e639d0f7fc65b21195fee6b7f65b066f80f70c60fab191d14b7e40",
};

/// .NET Framework 4.0; only its mscoree.dll is used (from 4.5 on, mscoree
/// belongs to Windows and 4.8's installer does not install it).
pub const FX40: RedistSource = RedistSource {
    url: "https://download.microsoft.com/download/9/5/A/95A9616B-7A37-4AF6-BC36-D6EA96C8DAAE/dotNetFx40_Full_x86_x64.exe",
    sha256: "65e064258f2e418816b304f646ff9e87af101e4c9552ab064bb74d281c38659f",
};

const SCRIPT: &str = "dotnet48-install.sh";
const READY: &str = "READY";

/// The user's choice; on unless they turned it off.
pub fn enabled(data_dir: &Path) -> bool {
    crate::metrics::read_settings(data_dir)
        .map(|s| s.microsoft_dotnet.unwrap_or(true))
        .unwrap_or(true)
}

pub fn set_enabled(data_dir: &Path, on: bool) -> Result<()> {
    crate::metrics::update_settings(data_dir, |s| s.microsoft_dotnet = Some(on))?;
    Ok(())
}

fn downloads_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("redist").join("dotnet48")
}

fn file_name(source: &RedistSource) -> &'static str {
    source.url.rsplit('/').next().unwrap_or("download.exe")
}

/// What each installer weighs.
const NDP48_BYTES: u64 = 121_346_568;
const FX40_BYTES: u64 = 50_449_456;
const DOWNLOAD_BYTES: u64 = NDP48_BYTES + FX40_BYTES;

/// A missing or damaged cache must not authorize a network request.
fn ensure_downloads(data_dir: &Path, allow_download: bool) -> Result<(PathBuf, PathBuf)> {
    let dir = downloads_dir(data_dir);
    fs::create_dir_all(&dir)?;
    let mut paths = Vec::new();
    let mut done = 0;
    for source in [&NDP48, &FX40] {
        let path = dir.join(file_name(source));
        let good = path.is_file()
            && crate::redist::sha256_file(&path)
                .is_ok_and(|h| h.eq_ignore_ascii_case(source.sha256));
        if !good {
            anyhow::ensure!(allow_download, "dotnet_download_required");
            let partial = dir.join(format!("{}.part", file_name(source)));
            let fetched = crate::download::fetch(source.url, &partial, |bytes| {
                crate::runtime::report_runtime_bytes(
                    "dotnet_downloading",
                    done + bytes,
                    DOWNLOAD_BYTES,
                )
            });
            if let Err(error) = fetched {
                if crate::download::is_cancelled_error(&error) {
                    return Err(error);
                }
                return Err(error.context(format!("failed to download {}", source.url)));
            }
            let hash = crate::redist::sha256_file(&partial)?;
            if !hash.eq_ignore_ascii_case(source.sha256) {
                let _ = fs::remove_file(&partial);
                bail!(
                    "{} does not match its pin (sha256 {hash})",
                    file_name(source)
                );
            }
            fs::rename(&partial, &path)?;
        }
        done += fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        paths.push(path);
    }
    Ok((paths.remove(0), paths.remove(0)))
}

/// The base prefix for the running runtime revision.
pub fn base_dir(data_dir: &Path) -> PathBuf {
    data_dir
        .join("dotnet-base")
        .join(crate::host_metal_policy::ARM64_FEX_REVISION)
}

fn base_prefix(base: &Path) -> PathBuf {
    base.join("prefix-arm64-fex")
}

pub fn prefix_has_dotnet(prefix: &Path) -> bool {
    crate::container::prefix_has_microsoft_dotnet(prefix)
}

pub fn base_ready(data_dir: &Path) -> bool {
    let base = base_dir(data_dir);
    base.join(READY).is_file() && prefix_has_dotnet(&base_prefix(&base))
}

/// `profiles/common/dotnet48-install.sh`, from the app bundle or the checkout.
fn script_path() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for rel in [
            "../profiles/common",
            "../Resources/profiles/common",
            "../../profiles/common",
            "../../../profiles/common",
        ] {
            candidates.push(dir.join(rel).join(SCRIPT));
        }
    }
    if let Some(root) = crate::source_root() {
        candidates.push(root.join("profiles/common").join(SCRIPT));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// The per-app installer can be the first program to boot a portable app.
/// Record ownership before Wine writes any hives, even if setup is cancelled.
fn prepare_install_prefix(prefix: &Path) -> Result<()> {
    crate::host_metal_policy::record_prefix_runtime_for(
        &crate::host_metal_policy::ARM64_FEX,
        prefix,
    )?;
    Ok(())
}

pub(crate) fn install_for_instance(
    data_dir: &Path,
    id: &str,
    review: Option<&str>,
    expected_prefix: Option<&str>,
) -> Result<()> {
    use crate::instance;
    instance::validate_instance_id_shape(id)?;
    let dir = instance::instance_dir(data_dir, id);
    let _action = instance::InstanceActionLock::acquire(&dir, id)?;
    instance::check_reviewed_instance(&dir, id, review)?;
    let record = instance::read_instance(&dir)?;
    anyhow::ensure!(
        record.instance_id == id
            && record.status != "installing"
            && review.is_some() == expected_prefix.is_some()
            && expected_prefix.is_none_or(|path| record
                .prefix_path_override
                .as_deref()
                .unwrap_or("")
                == path),
        "The Windows environment changed. Reopen its settings."
    );
    let prefix = {
        // The installer takes the launch lock itself. Keep the action lock
        // throughout to exclude other app operations on this environment.
        let _idle = instance::idle_session_guard(&dir)?;
        crate::container::resolve_container_prefix_dir(&dir, &record)?
    };
    if !prefix_has_dotnet(&prefix) {
        install_into(data_dir, &dir, &prefix, false)?;
    }
    Ok(())
}

/// Installs .NET 4.8 into `prefix` (booting it first if it is new), with
/// `instance_dir` holding the owned launch's control record and the log
/// (`logs/dotnet.log`). The prefix must not be running.
fn install_into(
    data_dir: &Path,
    instance_dir: &Path,
    prefix: &Path,
    allow_download: bool,
) -> Result<()> {
    let (ndp48, fx40) = ensure_downloads(data_dir, allow_download)?;
    eprintln!("EXEVERY_RUNTIME_PROGRESS dotnet_installing");
    let script = script_path().context("dotnet48-install.sh not found")?;
    let runtime = crate::runtime::select_arm64_fex_runtime(data_dir)?;
    prepare_install_prefix(prefix)?;
    fs::create_dir_all(instance_dir.join("logs"))?;
    fs::create_dir_all(instance_dir.join("tmp"))?;
    let log_path = instance_dir.join("logs/dotnet.log");
    let log = fs::File::create(&log_path)
        .with_context(|| format!("failed to create {}", log_path.display()))?;
    // An app's own record, when this goes into an app; the base has none.
    let config = crate::instance::read_instance(instance_dir)
        .ok()
        .map(|record| record.container_config);
    let mut command = Command::new(crate::container::resolve_metal_runner_binary(None));
    command
        .arg("--owned-install-script")
        .arg(script.canonicalize()?)
        .env("EXEVERY_DATA_DIR", data_dir)
        .env("EXEVERY_PREFIX_DIR", prefix)
        .env("EXEVERY_INSTANCE_DIR", instance_dir)
        .env("EXEVERY_TMP_DIR", instance_dir.join("tmp"))
        .env(
            "EXEVERY_HOST_ENGINE",
            crate::container::HOST_ENGINE_ARM64_FEX,
        )
        .env("EXEVERY_METAL_RUNTIME_DIR", &runtime)
        .env("EXEVERY_HOST_WINE_BIN", runtime.join("wine/bin/wine"))
        .env("EXEVERY_DOTNET_NDP48", &ndp48)
        .env("EXEVERY_DOTNET_FX40", &fx40)
        .envs(crate::container::sync_mode_env(Default::default()))
        .envs(crate::container::processor_env(config.as_ref()))
        .envs([crate::edition::closed_modules_env(data_dir, prefix, None)]);
    let (status, cancelled) = crate::container::metal_instance_control::run_install(
        &mut command,
        instance_dir,
        prefix,
        &log,
    )?;
    if cancelled {
        bail!("the .NET install was cancelled");
    }
    let output = fs::read_to_string(&log_path).unwrap_or_default();
    if !status.success()
        || !output.contains("EXEVERY_DOTNET_INSTALL_OK")
        || !prefix_has_dotnet(prefix)
    {
        bail!(
            "the .NET install did not complete (exit {status}); see {}",
            log_path.display()
        );
    }
    Ok(())
}

/// Builds the base prefix for this runtime revision if it is not there yet.
fn prepare_base(data_dir: &Path, allow_download: bool) -> Result<PathBuf> {
    let base = base_dir(data_dir);
    if base_ready(data_dir) {
        return Ok(base);
    }
    if !enabled(data_dir) {
        bail!("Microsoft .NET for new apps is turned off");
    }
    // One build at a time (the app starts one at launch; a second call while
    // it runs leaves it alone).
    let Some(_lock) = take_build_lock(data_dir)? else {
        bail!("the .NET base is being built");
    };
    build_base(data_dir, &base, allow_download).map(|()| base)
}

/// The base, built now or by the build already running (the app starts one
/// at launch). Gives up after 30 minutes.
pub fn wait_for_base(data_dir: &Path, allow_download: bool) -> Result<()> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30 * 60);
    loop {
        match prepare_base(data_dir, allow_download) {
            Ok(_) => return Ok(()),
            Err(_) if base_ready(data_dir) => return Ok(()),
            Err(error) if !build_running(data_dir) => return Err(error),
            Err(_) => eprintln!("EXEVERY_RUNTIME_PROGRESS dotnet_installing"),
        }
        if crate::download::parent_gone() {
            bail!("the program that asked for the .NET base is gone");
        }
        if std::time::Instant::now() > deadline {
            bail!("the .NET base was not ready after 30 minutes");
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
}

/// Held while a base is built, or None when another process holds it. The
/// system releases it when the process ends, however it ends.
fn take_build_lock(data_dir: &Path) -> Result<Option<fs::File>> {
    let revision = crate::host_metal_policy::ARM64_FEX_REVISION;
    lock_base(data_dir, revision, libc::LOCK_EX | libc::LOCK_NB)
}

/// The lock of one revision's base: exclusive to build or remove it, shared to
/// copy it. None when a call that may not wait finds it held.
fn lock_base(data_dir: &Path, revision: &str, operation: i32) -> Result<Option<fs::File>> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    let dir = data_dir.join("dotnet-base");
    fs::create_dir_all(&dir)?;
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(libc::O_NOFOLLOW)
        .open(dir.join(format!("{revision}.lock")))?;
    // SAFETY: flock on a descriptor `file` owns.
    let taken = unsafe { libc::flock(file.as_raw_fd(), operation) } == 0;
    Ok(taken.then_some(file))
}

fn build_running(data_dir: &Path) -> bool {
    matches!(take_build_lock(data_dir), Ok(None))
}

fn build_base(data_dir: &Path, base: &Path, allow_download: bool) -> Result<()> {
    // A half-built base (an earlier attempt that failed) starts over.
    if base.exists() {
        fs::remove_dir_all(base)?;
    }
    install_into(data_dir, base, &base_prefix(base), allow_download)?;
    fs::write(
        base.join(READY),
        crate::host_metal_policy::ARM64_FEX_REVISION,
    )?;
    Ok(())
}

/// A base on its way out. A removal that was cut short is finished under this
/// name, so no half-removed base is ever taken for one that can be copied.
const REMOVING: &str = ".removing-";

/// Removes the bases of earlier runtime revisions, once this revision's base
/// is there to take their place or .NET is turned off. This app never reads
/// them: it only copies its own. What an older app that is still open may be
/// using stays until the next time. Returns the revisions removed.
pub fn remove_earlier_bases(data_dir: &Path) -> Vec<String> {
    let dir = data_dir.join("dotnet-base");
    if !real_dir(&dir) || (enabled(data_dir) && !base_ready(data_dir)) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    let mut removed = Vec::new();
    for name in names {
        let revision = name.strip_prefix(REMOVING).unwrap_or(&name);
        if !crate::host_metal_policy::ARM64_FEX.is_earlier(revision) {
            continue;
        }
        match remove_base(data_dir, &name, revision) {
            Ok(true) => removed.push(revision.to_string()),
            Ok(false) => {}
            Err(error) => eprintln!("note: the .NET base {name} stays: {error:#}"),
        }
    }
    removed
}

fn remove_base(data_dir: &Path, name: &str, revision: &str) -> Result<bool> {
    let dir = data_dir.join("dotnet-base");
    let base = dir.join(name);
    if !real_dir(&base) {
        return Ok(false);
    }
    let Some(_lock) = lock_base(data_dir, revision, libc::LOCK_EX | libc::LOCK_NB)? else {
        return Ok(false);
    };
    let removing = dir.join(format!("{REMOVING}{revision}"));
    if base != removing {
        if !is_our_base(&base, revision) {
            return Ok(false);
        }
        // Older apps copy a base without its lock, but only during an install.
        if crate::instance::any_action_in_progress(data_dir) {
            return Ok(false);
        }
        // Refuses while a build, or anything it left running, uses the prefix.
        let _idle = crate::container::metal_instance_control::snapshot_guard(
            &base,
            &base_prefix(&base),
            false,
        )?;
        crate::snapshot::remove_tree(&removing)?;
        fs::rename(&base, &removing)?;
    }
    crate::snapshot::remove_tree(&removing)?;
    Ok(true)
}

fn real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// Whether `build_base` made this folder: a finished base names its revision
/// in `READY`, an unfinished one in its prefix's runtime record.
fn is_our_base(base: &Path, revision: &str) -> bool {
    let prefix = base_prefix(base);
    if !real_dir(&prefix) {
        return false;
    }
    let ready = base.join(READY);
    if fs::symlink_metadata(&ready).is_ok_and(|meta| meta.is_file() && meta.len() < 256) {
        return fs::read_to_string(&ready).is_ok_and(|text| text.trim() == revision);
    }
    crate::host_metal_policy::prefix_runtime_record(&prefix).is_some_and(|(id, recorded)| {
        id == crate::host_metal_policy::ARM64_FEX_RUNTIME_ID && recorded.trim() == revision
    })
}

/// Starts a new prefix as a clone of the base when .NET is on, the base is
/// built, and `prefix` has never been booted. Returns whether it did. Never
/// touches a prefix that exists.
pub fn seed_prefix(data_dir: &Path, prefix: &Path) -> Result<bool> {
    if !enabled(data_dir) {
        return Ok(false);
    }
    // Never booted: no hive Wine has saved (one has an `#arch=` line). Setup
    // writes settings into hives before Wine first runs and may have made
    // drive_c's folders; the clone fills those in.
    if hive_saved_by_wine(&prefix.join("system.reg")) {
        return Ok(false);
    }
    // An app added while the base is being built waits for it, rather than
    // starting on Wine Mono. It does not start the download: the library's card
    // does, where it is seen and can be cancelled.
    let _copying = loop {
        if !base_ready(data_dir) {
            if !downloads_ready(data_dir) && !build_running(data_dir) {
                return Ok(false);
            }
            if let Err(error) = wait_for_base(data_dir, false) {
                if error.to_string() == "dotnet_download_required" {
                    return Ok(false);
                }
                return Err(error);
            }
        }
        // A newer app may be removing this revision's base.
        let revision = crate::host_metal_policy::ARM64_FEX_REVISION;
        let lock = lock_base(data_dir, revision, libc::LOCK_SH)?;
        if base_ready(data_dir) {
            break lock;
        }
    };
    let source = base_prefix(&base_dir(data_dir));
    fs::create_dir_all(prefix)?;
    // Setup's seed hives wait where the runner looks for them, and it merges
    // them into the cloned hives at the first launch, as it does into the
    // hives a first boot creates.
    let stash = prefix.join(UNBOOTED_HIVE_STASH);
    for name in ["system.reg", "user.reg", "userdef.reg"] {
        let seed = prefix.join(name);
        if seed.is_file() {
            fs::create_dir_all(&stash)?;
            fs::rename(&seed, stash.join(name))?;
        }
    }
    // cp -c: APFS clones (clonefile), so the copy is instant and shares the
    // base's blocks until the app changes them.
    let status = Command::new("/bin/cp")
        .arg("-c")
        .arg("-R")
        .arg(format!("{}/.", source.display()))
        .arg(prefix)
        .status()
        .context("failed to run cp")?;
    if !status.success() {
        bail!(
            "cloning the .NET base into {} failed ({status})",
            prefix.display()
        );
    }
    // The clone carries the base's runtime record (this same revision), which
    // the launch requires of a prefix that holds a Windows tree.
    Ok(true)
}

/// Where the runner keeps hives written before Wine first ran
/// (`MetalRunnerPlanner.unbootedHiveStashName`).
const UNBOOTED_HIVE_STASH: &str = ".exevery-unbooted-hive-seeds";

/// Whether Wine has saved this hive (`MetalRunnerPlanner.hiveWasSavedByWine`).
fn hive_saved_by_wine(path: &Path) -> bool {
    fs::read(path)
        .is_ok_and(|data| data.starts_with(b"#arch=") || data.windows(7).any(|w| w == b"\n#arch="))
}

#[derive(Debug, serde::Serialize)]
pub struct DotnetStatus {
    pub enabled: bool,
    pub downloads_ready: bool,
    pub base_ready: bool,
    pub base_dir: String,
    pub revision: &'static str,
}

/// The installers, as files the user can fetch and hand over.
pub fn needed_files(data_dir: &Path) -> Vec<crate::runtime::NeededFile> {
    [(&NDP48, NDP48_BYTES), (&FX40, FX40_BYTES)]
        .into_iter()
        .map(|(source, size_bytes)| {
            let place = downloads_dir(data_dir).join(file_name(source));
            crate::runtime::NeededFile {
                component: "dotnet",
                name: file_name(source).to_string(),
                url: source.url.to_string(),
                size_bytes,
                sha256: source.sha256.to_string(),
                ready: place
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() == size_bytes),
                place,
            }
        })
        .collect()
}

pub fn downloads_ready(data_dir: &Path) -> bool {
    let dir = downloads_dir(data_dir);
    [&NDP48, &FX40]
        .iter()
        .all(|s| dir.join(file_name(s)).is_file())
}

pub fn status(data_dir: &Path) -> DotnetStatus {
    DotnetStatus {
        enabled: enabled(data_dir),
        downloads_ready: downloads_ready(data_dir),
        base_ready: base_ready(data_dir),
        base_dir: base_dir(data_dir).to_string_lossy().to_string(),
        revision: crate::host_metal_policy::ARM64_FEX_REVISION,
    }
}
