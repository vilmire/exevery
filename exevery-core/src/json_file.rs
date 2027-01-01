//! Settings may be edited by more than one process. Lock a stable sibling
//! through the entire read, change and replacement, not the inode we replace.
use anyhow::{Context, Result, ensure};
use serde_json::{Map, Value};
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{ErrorKind, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub fn lock(path: &Path) -> Result<File> {
    let parent = path.parent().context("Missing settings directory")?;
    fs::create_dir_all(parent)?;
    let name = path.file_name().context("Missing settings filename")?;
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(libc::O_NOFOLLOW)
        .mode(0o600)
        .open(parent.join(format!(".{}.lock", name.to_string_lossy())))?;
    file.lock()?;
    Ok(file)
}

pub struct PendingFile {
    target: PathBuf,
    temporary: PathBuf,
    published: bool,
    /// Its lock tells other writers that this edit is still going on.
    file: File,
}

/// A pending file nobody writes is left alone this long.
const ABANDONED_AFTER: Duration = Duration::from_secs(10);

/// How long to wait for the pending file that is in the way: for a writer until
/// it is done, not at all for something that is no pending file. The file of a
/// process that ended while writing is removed, or it would refuse every edit
/// from then on.
fn patience(path: &Path) -> Duration {
    let same = |file: &File| {
        let (held, now) = (file.metadata().ok()?, fs::symlink_metadata(path).ok()?);
        (held.is_file() && (held.dev(), held.ino()) == (now.dev(), now.ino())).then_some(held)
    };
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Duration::from_secs(2),
        Err(_) => return Duration::ZERO,
    };
    if matches!(file.try_lock(), Err(TryLockError::WouldBlock)) {
        return Duration::from_secs(2);
    }
    // The lock is held here, so of several that find the file only one removes
    // it, and none removes the next writer's.
    match same(&file) {
        Some(held)
            if held
                .modified()
                .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > ABANDONED_AFTER)) =>
        {
            match fs::remove_file(path) {
                Ok(()) => Duration::from_secs(2),
                Err(_) => Duration::ZERO,
            }
        }
        // Its writer may be about to take the lock.
        Some(_) => Duration::from_millis(50),
        None if file.metadata().is_ok_and(|m| m.is_file()) => Duration::from_secs(2),
        None => Duration::ZERO,
    }
}

impl PendingFile {
    pub fn prepare(path: &Path, bytes: &[u8]) -> Result<Self> {
        Self::stage(path, bytes, ".tmp")
    }

    fn stage(path: &Path, bytes: &[u8], suffix: &str) -> Result<Self> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        if let Ok(m) = fs::symlink_metadata(path) {
            ensure!(m.is_file(), "Expected a regular file at {}", path.display());
        }
        let mut temporary = path.as_os_str().to_os_string();
        temporary.push(suffix);
        let temporary = PathBuf::from(temporary);
        let started = Instant::now();
        let file = loop {
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&temporary)
            {
                Err(e)
                    if e.kind() == ErrorKind::AlreadyExists
                        && started.elapsed() < patience(&temporary) =>
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                result => break result,
            }
        }
        .with_context(|| format!("Cannot stage {}", path.display()))?;
        let mut pending = Self {
            target: path.to_owned(),
            temporary,
            published: false,
            file,
        };
        pending.file.lock()?;
        pending.file.write_all(bytes)?;
        pending.file.sync_all()?;
        Ok(pending)
    }

    pub fn publish(mut self) -> Result<()> {
        fs::rename(&self.temporary, &self.target)?;
        self.published = true;
        Ok(())
    }
}

impl Drop for PendingFile {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_file(&self.temporary);
        }
    }
}

/// Change selected fields without dropping settings understood by a newer client.
pub fn edit_json_object<T>(
    path: &Path,
    change: impl FnOnce(&mut Map<String, Value>) -> Result<T>,
) -> Result<T> {
    let _lock = lock(path)?;
    let mut object: Map<String, Value> = match fs::read(path) {
        Ok(data) => serde_json::from_slice(&data)?,
        Err(e) if e.kind() == ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(e.into()),
    };
    let result = change(&mut object)?;
    PendingFile::prepare(path, &serde_json::to_vec_pretty(&object)?)?.publish()?;
    Ok(result)
}

/// Callers hold the instance, registration and (when present) overlay locks.
/// Reserve rollback space before replacing a single file. All files already
/// exist and each rename stays on the original volume.
pub(crate) fn publish_group(edits: Vec<(PathBuf, Vec<u8>, Vec<u8>)>) -> Result<()> {
    let mut staged = Vec::new();
    for (index, (path, before, after)) in edits.iter().enumerate() {
        ensure!(
            !edits[..index].iter().any(|(other, _, _)| other == path),
            "Duplicate target"
        );
        let next = PendingFile::prepare(path, after)?;
        let restore = if index + 1 < edits.len() {
            Some(PendingFile::stage(path, before, ".recipe-rollback.tmp")?)
        } else {
            None
        };
        staged.push((next, restore));
    }
    for (path, before, _) in &edits {
        ensure!(fs::read(path)? == *before, "Settings changed");
    }
    let mut backups: Vec<PendingFile> = Vec::new();
    for (next, restore) in staged {
        if let Err(error) = next.publish() {
            let mut failed = false;
            for backup in backups.into_iter().rev() {
                if backup.publish().is_err() {
                    failed = true;
                }
            }
            ensure!(!failed, "Could not restore all settings");
            return Err(error);
        }
        if let Some(backup) = restore {
            backups.push(backup);
        }
    }
    Ok(())
}
