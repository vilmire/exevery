//! Program settings can exist beside a Windows executable or in its prefix.
//! Stage replacements beside each original. Never reuse an application's
//! temporary files or overwrite a component somebody else has installed.
use super::*;
use std::{
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) type Edit = (PathBuf, Option<Vec<u8>>, Option<Vec<u8>>);

fn real_dir(path: &Path) -> Result<()> {
    ensure!(
        fs::symlink_metadata(path)?.is_dir(),
        "Expected a private directory"
    );
    Ok(())
}

pub(super) fn program(
    dir: &Path,
    prefix: &Path,
    store: &RegistrationStore,
    reg: &ExecutableRegistration,
) -> Result<PathBuf> {
    // External drives, aliases, shared assets and arbitrary host paths do not
    // establish ownership. Only work inside this installation's own C drive.
    ensure!(
        prefix == dir.join(ARM64_FEX_PREFIX_DIR_NAME),
        "Not a private prefix"
    );
    real_dir(dir)?;
    real_dir(prefix)?;
    let mut file = prefix.join("drive_c");
    real_dir(&file)?;
    let path = reg.path.replace('\\', "/");
    let rel = path
        .strip_prefix("C:/")
        .or_else(|| path.strip_prefix("c:/"))
        .context("Expected a local program")?;
    let parts: Vec<_> = rel.split('/').collect();
    ensure!(
        parts.len() >= 2
            && parts.iter().all(|s| !s.is_empty()
                && !s.starts_with('.')
                && !s.ends_with([' ', '.'])
                && !s.contains([':', '~'])
                && !s.chars().any(char::is_control)),
        "Unsafe program folder"
    );
    let top = parts[0].to_ascii_lowercase();
    ensure!(
        !matches!(
            top.as_str(),
            "windows"
                | "users"
                | "programdata"
                | "system32"
                | "system volume information"
                | "recovery"
                | "perflogs"
        ) && (!matches!(top.as_str(), "program files" | "program files (x86)")
            || (parts.len() > 2 && !parts[1].eq_ignore_ascii_case("Common Files"))),
        "Shared system folder"
    );
    let normal = |s: &str| {
        s.replace('\\', "/")
            .nfc()
            .collect::<String>()
            .to_lowercase()
    };
    let base = normal(path.rsplit_once('/').unwrap().0) + "/";
    for other in &store.registrations {
        if other.id == reg.id {
            continue;
        }
        let candidate = normal(&other.path);
        ensure!(!candidate.starts_with(&base), "Shared program folder");
    }
    for part in &parts[..parts.len() - 1] {
        file.push(part);
        real_dir(&file)?;
    }
    // The unregistered executable in the same folder would also see a
    // side-by-side DLL or a generic settings.ini.
    let mut count = 0;
    for item in fs::read_dir(&file)? {
        let name = item?.file_name();
        if name
            .to_string_lossy()
            .trim_end_matches([' ', '.'])
            .to_ascii_lowercase()
            .ends_with(".exe")
        {
            count += 1;
        }
    }
    file.push(parts.last().unwrap());
    let meta = fs::symlink_metadata(&file)?;
    ensure!(
        count == 1 && meta.is_file() && meta.nlink() == 1,
        "Expected one dedicated program"
    );
    let mut magic = [0; 2];
    fs::File::open(&file)?.read_exact(&mut magic)?;
    ensure!(&magic == b"MZ", "Invalid program");
    Ok(file)
}

fn matches_file(path: &Path, wanted: Option<&[u8]>) -> Result<bool> {
    let mut file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(wanted.is_none()),
        f => f?,
    };
    let Some(wanted) = wanted else {
        return Ok(false);
    };
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 || meta.len() != wanted.len() as u64 {
        return Ok(false);
    }
    let mut buf = [0; 32768];
    for chunk in wanted.chunks(buf.len()) {
        file.read_exact(&mut buf[..chunk.len()])?;
        if &buf[..chunk.len()] != chunk {
            return Ok(false);
        }
    }
    Ok(true)
}

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
impl Temp {
    fn stage(target: &Path, bytes: &[u8], mode: u32) -> Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = target.with_file_name(format!(
            ".exevery-{}-{}.pending",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        let tmp = Self(path);
        f.write_all(bytes)?;
        f.set_permissions(fs::Permissions::from_mode(mode & 0o777))?;
        f.sync_all()?;
        Ok(tmp)
    }
}

fn replace(target: &Path, from: Option<&[u8]>, staged: Option<&Temp>) -> Result<()> {
    real_dir(target.parent().context("Missing folder")?)?;
    ensure!(matches_file(target, from)?, "Program file changed");
    match (from, staged) {
        (None, Some(temp)) => {
            fs::hard_link(&temp.0, target)?;
            fs::remove_file(&temp.0)?;
        }
        (Some(_), Some(temp)) => fs::rename(&temp.0, target)?,
        (Some(_), None) => fs::remove_file(target)?,
        (None, None) => bail!("Empty program edit"),
    }
    Ok(())
}

pub fn publish(files: Vec<Edit>, finish: impl FnOnce() -> Result<()>) -> Result<()> {
    let mut staged = Vec::new();
    for (path, before, after) in &files {
        ensure!(
            matches_file(path, before.as_deref())?,
            "Program file changed"
        );
        let mode = if before.is_some() {
            fs::symlink_metadata(path)?.mode()
        } else {
            0o600
        };
        let stage = |data: &Vec<u8>| Temp::stage(path, data, mode);
        staged.push((
            before.as_ref().map(stage).transpose()?,
            after.as_ref().map(stage).transpose()?,
        ));
    }
    let mut done = 0;
    let result = (|| {
        for ((path, before, _), (_, next)) in files.iter().zip(&staged) {
            replace(path, before.as_deref(), next.as_ref())?;
            done += 1;
        }
        finish()
    })();
    if let Err(err) = result {
        let mut failed = false;
        for i in (0..done).rev() {
            let (path, _, after) = &files[i];
            failed |= replace(path, after.as_deref(), staged[i].0.as_ref()).is_err();
        }
        ensure!(!failed, "Failed to restore program files");
        return Err(err);
    }
    Ok(())
}

// Wine matches AppDefaults by executable name, including unregistered programs.
// Check the private drive only when an AppDefaults write is actually proposed.
pub(super) fn unique_program(prefix: &Path, exe: &Path) -> Result<()> {
    let target = exe
        .file_name()
        .context("Missing program")?
        .to_string_lossy()
        .nfc()
        .collect::<String>()
        .to_lowercase();
    let mut todo = vec![prefix.join("drive_c")];
    let mut seen = 0;
    let mut entries = 0;
    while let Some(dir) = todo.pop() {
        real_dir(&dir)?;
        for item in fs::read_dir(dir)? {
            entries += 1;
            ensure!(entries <= 200_000, "Cannot establish unique program name");
            let item = item?;
            let kind = item.file_type()?;
            if kind.is_dir() {
                todo.push(item.path());
            } else if item
                .file_name()
                .to_string_lossy()
                .trim_end_matches([' ', '.'])
                .nfc()
                .collect::<String>()
                .to_lowercase()
                == target
            {
                seen += 1;
                ensure!(kind.is_file() && seen == 1, "Shared program name");
            }
        }
    }
    ensure!(seen == 1, "Program not found");
    Ok(())
}
