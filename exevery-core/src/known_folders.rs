//! Prefixes that keep Windows' user folders inside themselves instead of
//! linking them to the Mac user's own. This guards where the app writes; it is
//! not a sandbox.
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

const SEAL: &str = ".exevery-private-known-folders.json";

/// Refuse relative/traversing paths, symlinks (including dangling ones), and
/// non-directory ancestors. Missing suffixes are allowed only for creation.
pub(crate) fn check_path(path: &Path, directory: bool) -> Result<()> {
    ensure!(
        path.is_absolute(),
        "private known folders require absolute paths"
    );
    let mut current = PathBuf::new();
    for component in path.components() {
        ensure!(
            matches!(component, Component::RootDir | Component::Normal(_)),
            "private path traversal is forbidden"
        );
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(meta) => {
                ensure!(
                    !meta.file_type().is_symlink(),
                    "private path contains a symlink"
                );
                if current != path || directory {
                    ensure!(meta.is_dir(), "private path requires a directory");
                } else {
                    ensure!(meta.is_file(), "private asset must be a regular file");
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::MetadataExt;
                        ensure!(meta.nlink() == 1, "private files must not be hard-linked");
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn check_tree(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    check_path(path, meta.is_dir())?;
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            check_tree(&entry?.path())?;
        }
    }
    Ok(())
}

pub(crate) fn preflight_new(data: &Path, instance: &Path, source: &Path) -> Result<()> {
    check_path(data, true)?;
    check_path(instance, true)?;
    ensure!(
        fs::symlink_metadata(instance).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
        "private policy requires a new instance"
    );
    ensure!(
        source.starts_with(data) && !source.starts_with(data.join("instances")),
        "private onboarding requires a staged asset inside its dedicated data directory"
    );
    ensure!(
        !instance.starts_with(source),
        "private staged asset must be separate from instance storage"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            fs::metadata(data)?.uid() == unsafe { libc::geteuid() },
            "private data directory must be owned by this user"
        );
    }
    check_tree(source)?;
    // A dedicated data root cannot adopt ordinary existing instances.
    if data.join("instances").exists() {
        for entry in fs::read_dir(data.join("instances"))? {
            let path = entry?.path();
            ensure!(
                instance_is_private(&path),
                "private onboarding requires dedicated data with only private instances"
            );
        }
    }
    Ok(())
}

pub(crate) fn is_sealed(prefix: &Path) -> bool {
    // Broken or malformed seals must fail closed, never select host linking.
    !matches!(fs::symlink_metadata(prefix.join(SEAL)), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

pub(crate) fn instance_is_private(instance: &Path) -> bool {
    is_sealed(&instance.join("prefix"))
        || crate::instance::read_instance(instance)
            .map(|r| r.container_config.private_known_folders)
            .unwrap_or(false)
}

pub(crate) fn seal(prefix: &Path) -> Result<()> {
    check_path(prefix, true)?;
    ensure!(
        fs::read_dir(prefix)?.next().is_none(),
        "private policy requires an empty fresh prefix"
    );
    let binding = serde_json::to_vec(&prefix)?;
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(prefix.join(SEAL))?;
    file.write_all(&binding)?;
    file.sync_all()?;
    prepare(prefix)
}

pub(crate) fn validate(prefix: &Path, private: bool) -> Result<()> {
    ensure!(
        private == is_sealed(prefix),
        "known-folder policy/seal mismatch; existing prefixes cannot change policy"
    );
    if !private {
        return Ok(());
    }
    check_path(prefix, true)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            fs::metadata(prefix)?.uid() == unsafe { libc::geteuid() },
            "private prefix must be owned by this user"
        );
    }
    check_path(&prefix.join(SEAL), false)?;
    let bound: PathBuf = serde_json::from_slice(&fs::read(prefix.join(SEAL))?)
        .context("invalid private known-folder seal")?;
    ensure!(
        bound == prefix,
        "private known-folder prefix binding changed"
    );
    for rel in ["drive_c/users", "drive_c/ProgramData"] {
        let path = prefix.join(rel);
        check_path(&path, true)?;
        if path.exists() {
            check_tree(&path)?;
        }
    }
    check_path(&prefix.join(".exevery-runtime-links"), true)?;
    check_path(
        &prefix.join(".exevery-runtime-links/host-metal-compat.reg"),
        false,
    )?;
    for rel in ["user.reg", "userdef.reg", "system.reg"] {
        check_path(&prefix.join(rel), false)?;
    }
    Ok(())
}

pub(crate) fn registry_values() -> Vec<String> {
    [
        ("Personal", "Documents"),
        ("{FDD39AD0-238F-46AF-ADB4-6C85480369C7}", "Documents"),
        ("{374DE290-123F-4565-9164-39C4925E467B}", "Downloads"),
        ("My Music", "Music"),
        ("{4BD8D571-6D19-48D3-BE97-422220080E43}", "Music"),
        ("My Pictures", "Pictures"),
        ("{33E28130-4E1E-4676-835A-98395C3BC3BB}", "Pictures"),
        ("My Video", "Videos"),
        ("My Videos", "Videos"),
        ("{18989B1D-99B5-455B-841C-AB7C74E4DDFC}", "Videos"),
        ("Templates", "Templates"),
        ("{A63293E8-664E-48DB-A079-DF759E0509F7}", "Templates"),
    ]
    .into_iter()
    .map(|(key, folder)| format!(r#""{key}"="C:\\users\\user\\{folder}""#))
    .chain(public_registry_values())
    .collect()
}

pub(crate) fn public_registry_values() -> Vec<String> {
    [
        ("CommonMusic", "Music"),
        ("{3214FAB5-9757-4298-BB61-92A9DEAA44FF}", "Music"),
        ("CommonPictures", "Pictures"),
        ("{B6EBFB86-6907-413C-9AF7-4FC2ABF07CC5}", "Pictures"),
        ("CommonVideo", "Videos"),
        ("{2400183A-6185-49FB-A2D8-4A392A602BA3}", "Videos"),
    ]
    .into_iter()
    .map(|(key, folder)| format!(r#""{key}"="C:\\users\\Public\\{folder}""#))
    .collect()
}

/// Applied after the compatibility settings, so those cannot redirect these
/// folders.
pub(crate) fn registry_import() -> String {
    let mut result = String::new();
    for leaf in ["Shell Folders", "User Shell Folders"] {
        result.push_str(&format!("[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\{leaf}]\r\n"));
        for value in registry_values() {
            result.push_str(&value);
            result.push_str("\r\n");
        }
        result.push_str("\r\n");
    }
    for leaf in ["Shell Folders", "User Shell Folders"] {
        result.push_str(&format!("[HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\{leaf}]\r\n"));
        for value in public_registry_values() {
            result.push_str(&value);
            result.push_str("\r\n");
        }
        result.push_str("\r\n");
    }
    result
}

pub(crate) fn prepare(prefix: &Path) -> Result<()> {
    validate(prefix, true)?;
    for rel in [
        "drive_c/users/user/Documents",
        "drive_c/users/user/Downloads",
        // Wine's shell32 links to the Mac's folders only where these default
        // paths are missing. They are made before wineboot runs; the registry
        // import alone comes too late.
        "drive_c/users/user/Music",
        "drive_c/users/user/Pictures",
        "drive_c/users/user/Videos",
        "drive_c/users/user/Templates",
        "drive_c/users/user/Desktop",
        "drive_c/users/user/Saved Games",
        "drive_c/users/user/AppData/Local/Temp",
        "drive_c/users/user/AppData/LocalLow",
        "drive_c/users/user/AppData/Roaming/Microsoft/Windows/Templates",
        "drive_c/users/user/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/StartUp",
        "drive_c/users/Public/Documents",
        "drive_c/users/Public/Downloads",
        "drive_c/users/Public/Desktop",
        "drive_c/users/Public/Music",
        "drive_c/users/Public/Pictures",
        "drive_c/users/Public/Videos",
        "drive_c/ProgramData/Microsoft/Windows/Start Menu/Programs/StartUp",
    ] {
        fs::create_dir_all(prefix.join(rel))?;
    }
    crate::container::repair_private_known_folder_registry(prefix)?;
    Ok(())
}
