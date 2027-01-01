use super::*;
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;

pub(super) const WRAPPER: &str = ".exevery-ddraw-staged";

/// A folder can contain both a bundled DLL and a user's own INI. Remember the
/// bytes of each file separately, and leave replacements with the user.
pub(super) struct Staging<'a> {
    _lock: fs::File,
    dir: &'a Path,
    marker: PathBuf,
    receipt: Option<Vec<u8>>,
    files: BTreeMap<String, String>,
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(meta) => anyhow::ensure!(meta.is_file(), "expected a regular file"),
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    let mut bytes = Vec::new();
    const LIMIT: u64 = 16 * 1024 * 1024;
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(
        bytes.len() as u64 <= LIMIT,
        "unexpected size for a wrapper file"
    );
    Ok(Some(bytes))
}

// The directory lock serializes our writers. Check again after writing the
// temporary file in case another program edited this folder meanwhile.
fn publish(path: &Path, before: Option<&[u8]>, bytes: &[u8]) -> Result<()> {
    if before == Some(bytes) {
        return Ok(());
    }
    let tmp = path.with_file_name(format!(".exevery-stage-{}", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)?;
    let result = (|| -> Result<()> {
        file.write_all(bytes)?;
        if let Some(before) = before {
            file.set_permissions(fs::symlink_metadata(path)?.permissions())?;
            anyhow::ensure!(
                read(path)?.as_deref() == Some(before),
                "file changed during staging"
            );
            fs::rename(&tmp, path)?;
        } else {
            #[cfg(target_os = "macos")]
            super::super::prefix_move::rename_exclusive(&tmp, path)?;
            #[cfg(not(target_os = "macos"))]
            {
                fs::hard_link(&tmp, path)?;
                fs::remove_file(&tmp)?;
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

impl<'a> Staging<'a> {
    pub(super) fn open(dir: &'a Path, name: &str) -> Result<Self> {
        let lock = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY)
            .open(dir)?;
        lock.lock()?;
        let marker = dir.join(name);
        let receipt = read(&marker)?;
        let files = match receipt.as_deref() {
            None => BTreeMap::new(),
            // The old marker identifies no particular INI. Only the exact
            // shipped DLL can safely be recognized without a receipt.
            Some([]) if name == WRAPPER => {
                BTreeMap::from([("ddraw.dll".to_owned(), SHIPPED_CNC_DDRAW_SHA256.to_owned())])
            }
            Some(bytes)
                if name == EXEVERY_SHADERS_STAGED_MARKER && bytes.starts_with(b"Shaders/") =>
            {
                BTreeMap::new()
            }
            Some(bytes) => serde_json::from_slice(bytes)?,
        };
        Ok(Self {
            _lock: lock,
            dir,
            marker,
            receipt,
            files,
        })
    }

    pub(super) fn contents(&self, name: &str) -> Result<Option<Vec<u8>>> {
        read(&self.dir.join(name))
    }

    pub(super) fn owns(&self, name: &str, data: &[u8]) -> bool {
        self.files.get(name).is_some_and(|s| *s == digest(data))
    }

    pub(super) fn install(&mut self, name: &str, before: Option<&[u8]>, data: &[u8]) -> Result<()> {
        if before == Some(data) {
            return Ok(());
        }
        if let Some(old) = before {
            anyhow::ensure!(self.owns(name, old), "file belongs to the user");
        }
        self.files.insert(name.to_owned(), digest(data));
        let next = serde_json::to_vec(&self.files)?;
        publish(&self.marker, self.receipt.as_deref(), &next)?;
        let result = publish(&self.dir.join(name), before, data);
        if result.is_err() {
            if let Some(old) = &self.receipt {
                let _ = publish(&self.marker, Some(&next), old);
            } else if read(&self.marker)?.as_deref() == Some(&next) {
                let _ = fs::remove_file(&self.marker);
            }
        } else {
            self.receipt = Some(next);
        }
        result
    }

    pub(super) fn merge_user_ini(&self, original: &[u8], merged: &[u8]) -> Result<()> {
        if original == merged {
            return Ok(());
        }
        let backup = self.dir.join("ddraw.ini.user.bak");
        if read(&backup)?.is_none() {
            publish(&backup, None, original)?;
        }
        publish(&self.dir.join("ddraw.ini"), Some(original), merged)
    }

    // Only the caller's fixed file list is trusted. A receipt can be present
    // in an arbitrary download, so it must never supply a path to delete.
    pub(super) fn cleanup(&mut self, names: &[&str]) -> Result<()> {
        let Some(receipt) = self.receipt.as_deref() else {
            return Ok(());
        };
        for &name in names {
            if !self.files.contains_key(name) {
                continue;
            }
            let path = self.dir.join(name);
            if name.starts_with("Shaders/") && shader_parent(&path, false).is_err() {
                continue;
            }
            if let Some(bytes) = read(&path)?
                && self.owns(name, &bytes)
            {
                fs::remove_file(&path)?;
                if name.starts_with("Shaders/") {
                    let _ = fs::remove_dir(path.parent().unwrap());
                    let _ = fs::remove_dir(self.dir.join("Shaders"));
                }
            }
        }
        if read(&self.marker)?.as_deref() == Some(receipt) {
            fs::remove_file(&self.marker)?;
        }
        self.receipt = None;
        self.files.clear();
        Ok(())
    }
}

/// The only supported shader paths are Shaders/<filter>/<file>.
pub(super) fn shader_parent(path: &Path, create: bool) -> Result<()> {
    let parent = path.parent().context("missing shader folder")?;
    for dir in [parent.parent().context("missing shader root")?, parent] {
        match fs::symlink_metadata(dir) {
            Ok(meta) => anyhow::ensure!(meta.is_dir(), "expected a shader directory"),
            Err(e) if create && e.kind() == ErrorKind::NotFound => fs::create_dir(dir)?,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
