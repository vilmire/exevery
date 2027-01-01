//! An update of an environment's registrations that was cut off.
//!
//! `exevery-metal-runner` brings an environment up to date with the runtime before the
//! program starts (`PrefixRegistrations`). Until that has ended, the registry and the Windows
//! folder of before are in [`BACKUP`]. If the Mac or the runner stopped in between, the next
//! launch puts them back first: it writes into the registry itself, and the files the update
//! was writing may be cut short.

use super::*;
use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};

const BACKUP: &str = ".exevery-registrations-update";
/// The runner holds it from before the backup until the app's own server runs.
const LOCK: &str = ".exevery-registrations.lock";

/// Returns whether there was something to put back.
pub(super) fn restore_unfinished_registrations(prefix_dir: &Path) -> Result<bool> {
    let backup = prefix_dir.join(BACKUP);
    match fs::symlink_metadata(&backup) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
        Ok(meta) => anyhow::ensure!(meta.is_dir(), "Invalid environment backup"),
    }
    let lock = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(prefix_dir.join(LOCK))?;
    anyhow::ensure!(lock.metadata()?.is_file(), "Invalid update lock");
    // SAFETY: lock owns the open descriptor.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = std::io::Error::last_os_error();
        if error.kind() == std::io::ErrorKind::WouldBlock {
            return Ok(false);
        }
        return Err(error.into());
    }
    put_back(&backup, prefix_dir)
        .and_then(|()| fs::remove_dir_all(&backup))
        .context("failed to undo an unfinished update of the environment")?;
    Ok(true)
}

/// Moves every file of `from` to its place in `to`. What was moved by an earlier try is no
/// longer in `from`, so this can go on where it stopped.
fn put_back(from: &Path, to: &Path) -> std::io::Result<()> {
    if !to.try_exists()? {
        fs::create_dir(to)?;
    }
    if !fs::symlink_metadata(to)?.is_dir() {
        return Err(std::io::Error::other("Invalid environment folder"));
    }
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            put_back(&entry.path(), &target)?;
        } else {
            fs::rename(entry.path(), target)?;
        }
    }
    Ok(())
}
