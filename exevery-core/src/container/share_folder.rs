use super::*;

const SHARE_FOLDER: &str = "ExeveryShare";
const SHARE_TARGET_RECORD: &str = ".exevery-share-target";

pub(crate) struct SharedFolder {
    pub path: PathBuf,
    pub source: &'static str,
}

pub(crate) fn resolve_shared_folder(
    data_dir: &Path,
    global: &str,
    instance_override: Option<&str>,
) -> SharedFolder {
    for (candidate, source) in [
        (instance_override.unwrap_or_default(), "instance"),
        (global, "settings"),
    ] {
        let candidate = Path::new(candidate.trim());
        if candidate.is_absolute() {
            return SharedFolder {
                path: candidate.to_path_buf(),
                source,
            };
        }
    }
    if let Some(path) = std::env::var_os("EXEVERY_SHARE_DIR").map(PathBuf::from)
        && path.is_absolute()
    {
        return SharedFolder {
            path,
            source: "env",
        };
    }
    SharedFolder {
        path: data_dir.join("share"),
        source: "default",
    }
}

pub(crate) fn validate_share_selection(value: &str) -> Result<()> {
    let value = value.trim();
    anyhow::ensure!(
        value.is_empty() || (Path::new(value).is_absolute() && Path::new(value).is_dir()),
        "Choose an existing Mac folder."
    );
    Ok(())
}

pub(super) fn sync_shared_folder(
    data_dir: &Path,
    prefix: &Path,
    record: &InstanceRecord,
) -> Result<()> {
    let settings = crate::metrics::read_settings(data_dir)?;
    let folder = resolve_shared_folder(
        data_dir,
        &settings.share_dir,
        record.share_dir_override.as_deref(),
    );
    if folder.source == "default" {
        fs::create_dir_all(&folder.path)?;
    }
    let target = if folder.path.is_dir() {
        let target = folder.path.canonicalize()?;
        let prefix_real = prefix.canonicalize()?;
        anyhow::ensure!(
            !target.starts_with(&prefix_real),
            "The shared folder must be outside the Windows environment."
        );
        Some(target)
    } else {
        None
    };
    let path = prefix.join("drive_c").join(SHARE_FOLDER);
    let receipt = prefix.join(SHARE_TARGET_RECORD);
    let owned = fs::read_to_string(&receipt).ok().map(PathBuf::from);
    if let Ok(meta) = fs::symlink_metadata(&path) {
        anyhow::ensure!(meta.is_symlink(), "C:\\ExeveryShare is already occupied.");
        let actual = fs::read_link(&path)?;
        anyhow::ensure!(
            owned.as_ref() == Some(&actual),
            "C:\\ExeveryShare is already occupied."
        );
        if target.as_ref() == Some(&actual) {
            return Ok(());
        }
        fs::remove_file(&path)?;
    }
    if let Some(target) = target {
        let target_text = target.to_str().context("Unsupported shared folder path")?;
        fs::create_dir_all(prefix.join("drive_c"))?;
        // Write the intended target before publishing the link. A retry can
        // recover a missing link, but must never replace an unrelated one.
        fs::write(&receipt, target_text)?;
        std::os::unix::fs::symlink(&target, &path)?;
    }
    Ok(())
}
