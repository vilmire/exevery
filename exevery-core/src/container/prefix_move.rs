use super::*;

const PREFIX_LIBRARY: &str = "Exevery Prefixes";
const PREFIX_OWNER: &str = ".exevery-prefix-owner.json";
const LIBRARY_MARKER: &str = ".exevery-library.json";

pub(crate) fn is_managed_location(prefix: &Path) -> bool {
    registered_library(prefix).is_some()
        || prefix.parent().and_then(Path::file_name) == Some(PREFIX_LIBRARY.as_ref())
}

fn registered_library(prefix: &Path) -> Option<(&Path, bool)> {
    let parent = prefix.parent()?;
    let (registry, portable) = match parent.file_name()?.to_str()? {
        "library" => (parent.parent()?, true),
        PREFIX_LIBRARY if parent.parent()?.file_name()?.to_str()? == "volume" => {
            (parent.parent()?.parent()?, false)
        }
        _ => return None,
    };
    (registry.parent()?.file_name()?.to_str()? == "prefix-libraries")
        .then_some((registry, portable))
}

pub(super) fn library_instance_dir(prefix: &Path) -> Option<PathBuf> {
    let (registry, _) = registered_library(prefix)?;
    let instance_id = prefix.file_name()?.to_str()?.strip_suffix("-arm64-fex")?;
    crate::instance::validate_instance_id_shape(instance_id).ok()?;
    Some(
        registry
            .parent()?
            .parent()?
            .join("instances")
            .join(instance_id),
    )
}

/// Resolve only the mounted image that hosts this registered prefix. The shell
/// updates the library link after matching the volume and library on reconnect.
pub(super) fn library_image_root<'a>(
    prefix: &'a Path,
    volumes: &Path,
) -> Option<(&'a str, PathBuf)> {
    let (registry, true) = registered_library(prefix)? else {
        return None;
    };
    let id = registry.file_name()?.to_str()?;
    let location: serde_json::Value =
        serde_json::from_slice(&fs::read(registry.join("location.json")).ok()?).ok()?;
    if !location["image"].is_object() || !library_marker_matches(prefix.parent()?, id) {
        return None;
    }
    let folder = prefix.parent()?.canonicalize().ok()?;
    let volumes = volumes.canonicalize().ok()?;
    let name = folder.strip_prefix(&volumes).ok()?.components().next()?;
    let root = volumes.join(name);
    let relative = Path::new(location["relativePath"].as_str()?);
    (relative
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)))
        && !relative.as_os_str().is_empty()
        && root.join(relative) == folder)
        .then_some((id, root))
}

fn library_marker_matches(folder: &Path, id: &str) -> bool {
    let path = folder.join(LIBRARY_MARKER);
    if !fs::symlink_metadata(&path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= 4096)
    {
        return false;
    }
    let Some(marker) = fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
    else {
        return false;
    };
    marker["schemaVersion"].as_u64() == Some(1)
        && marker["id"]
            .as_str()
            .is_some_and(|value| value.eq_ignore_ascii_case(id))
}

#[derive(PartialEq, serde::Deserialize, serde::Serialize)]
struct PrefixOwner {
    instance_id: String,
    created_at: String,
}

impl PrefixOwner {
    fn for_instance(record: &InstanceRecord) -> Self {
        Self {
            instance_id: record.instance_id.clone(),
            created_at: record.created_at.clone(),
        }
    }
}

pub(crate) fn check_managed_location(prefix: &Path, record: &InstanceRecord) -> Result<()> {
    if let Some((registry, true)) = registered_library(prefix) {
        let id = registry
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        anyhow::ensure!(
            library_marker_matches(prefix.parent().context("Missing prefix library")?, id),
            "prefix_location_unavailable: connect the registered Exevery library"
        );
    }
    let owner = crate::instance::read_optional_json_file::<PrefixOwner>(&prefix.join(PREFIX_OWNER))
        .ok()
        .flatten();
    anyhow::ensure!(
        fs::symlink_metadata(prefix).is_ok_and(|meta| meta.is_dir())
            && owner == Some(PrefixOwner::for_instance(record)),
        "prefix_location_unavailable: reconnect the drive containing {}",
        prefix.display()
    );
    Ok(())
}

pub(super) fn is_current_registered_library_prefix(instance: &Path, prefix: &Path) -> bool {
    let Ok(record) = read_instance(instance) else {
        return false;
    };
    let configured = engine_prefix_dir(instance, &record);
    registered_library(&configured).is_some()
        && check_managed_location(&configured, &record).is_ok()
        && configured.canonicalize().is_ok_and(|path| path == prefix)
}

pub(crate) fn stamp_owner(prefix: &Path, record: &InstanceRecord) -> Result<()> {
    let file = prefix.join(PREFIX_OWNER);
    // A restored copy can contain old owner metadata. Never follow a link.
    if fs::symlink_metadata(&file).is_ok() {
        fs::remove_file(&file)?;
    }
    let output = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(file)?;
    serde_json::to_writer(output, &PrefixOwner::for_instance(record))?;
    Ok(())
}

/// Reserve the actual C: drive before staging a new installation. The shell
/// owns the stable library link. Never create its missing parents or adopt
/// a directory left behind by another installation.
pub(crate) struct NewPrefix {
    base: PathBuf,
    directory: PathBuf,
    library: String,
    identity: fs::Metadata,
    committed: bool,
}

impl NewPrefix {
    pub(crate) fn reserve(data: &Path, id: &str, library: &str) -> Result<Self> {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (data, id, library);
            anyhow::bail!("prefix_location_unavailable: expected a mounted APFS library")
        }
        #[cfg(target_os = "macos")]
        {
            crate::instance::validate_instance_id_shape(id)?;
            anyhow::ensure!(valid_library_id(library), "Invalid prefix library ID.");
            let data = data.canonicalize()?;
            let registry = data.join("prefix-libraries").join(library);
            let link = registry.join("library");
            let root = link.canonicalize().context("prefix_location_unavailable")?;
            anyhow::ensure!(
                registry.join("location.json").is_file()
                    && link.is_symlink()
                    && library_marker_matches(&root, library)
                    && !root.starts_with(data.join("instances"))
                    && !data.starts_with(&root),
                "prefix_location_unavailable: reconnect the selected library"
            );
            require_apfs(&root)?;
            let directory = root.join(format!("{id}-{HOST_ENGINE_ARM64_FEX}"));
            fs::create_dir(&directory)
                .context("prefix_location_unavailable: cannot reserve a new Windows environment")?;
            Ok(Self {
                base: link.join(id),
                library: library.to_owned(),
                identity: fs::symlink_metadata(&directory)?,
                directory,
                committed: false,
            })
        }
    }

    fn still_reserved(&self) -> bool {
        use std::os::unix::fs::MetadataExt;
        fs::symlink_metadata(&self.directory).is_ok_and(|current| {
            current.is_dir()
                && current.dev() == self.identity.dev()
                && current.ino() == self.identity.ino()
        })
    }

    pub(crate) fn save(mut self, instance: &Path, record: &mut InstanceRecord) -> Result<()> {
        record.prefix_path_override = Some(
            self.base
                .to_str()
                .context("Invalid library path")?
                .to_owned(),
        );
        let prefix = engine_prefix_dir(instance, record);
        anyhow::ensure!(
            self.still_reserved()
                && prefix.canonicalize()? == self.directory
                && self
                    .directory
                    .parent()
                    .is_some_and(|root| library_marker_matches(root, &self.library)),
            "prefix_location_unavailable"
        );
        let output = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(self.directory.join(PREFIX_OWNER))?;
        serde_json::to_writer(output, &PrefixOwner::for_instance(record))?;
        check_managed_location(&prefix, record)?;
        crate::instance::write_instance(instance, record)?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for NewPrefix {
    fn drop(&mut self) {
        if !self.committed && self.still_reserved() {
            let _ = fs::remove_dir(&self.directory);
        }
    }
}

/// A newly created, unused C: drive has no Wine installation yet. Keep
/// partially installed or damaged environments out of this exception.
#[cfg(target_os = "macos")]
fn empty_environment(path: &Path, record: &InstanceRecord) -> bool {
    let drive = path.join("drive_c");
    record.profile_slug == "windows-environment"
        && record.instance_id.starts_with("windows-environment.")
        && crate::host_metal_policy::prefix_runtime_record(path).is_some()
        && fs::symlink_metadata(&drive).is_ok_and(|meta| meta.is_dir())
        && fs::read_dir(&drive).is_ok_and(|mut files| files.next().is_none())
        && fs::read_dir(path).is_ok_and(|mut entries| {
            entries.all(|entry| {
                let Ok(entry) = entry else { return false };
                match entry.file_name().to_str() {
                    Some("drive_c") => true,
                    Some(
                        "system.reg"
                        | "user.reg"
                        | "userdef.reg"
                        | PREFIX_OWNER
                        | crate::host_metal_policy::PREFIX_RUNTIME_RECORD,
                    ) => entry.file_type().is_ok_and(|kind| kind.is_file()),
                    _ => false,
                }
            })
        })
}

#[cfg(target_os = "macos")]
pub fn cmd_move_prefix(
    data_dir: &Path,
    instance_id: &str,
    directory: Option<&Path>,
    library_id: Option<&str>,
) -> Result<()> {
    use std::os::unix::fs::MetadataExt;

    crate::instance::validate_instance_id_shape(instance_id)?;
    let instance = instance_dir(data_dir, instance_id).canonicalize()?;
    let _action = crate::instance::InstanceActionLock::acquire(&instance, instance_id)?;
    let mut record = read_instance(&instance)?;
    anyhow::ensure!(
        !record.container_config.private_known_folders,
        "Private Windows environments cannot be moved."
    );
    let requested_source = engine_prefix_dir(&instance_dir(data_dir, instance_id), &record);
    let configured_source = engine_prefix_dir(&instance, &record);
    if is_managed_location(&configured_source) {
        check_managed_location(&configured_source, &record)?;
    }
    anyhow::ensure!(
        fs::symlink_metadata(&configured_source).is_ok_and(|meta| meta.is_dir()),
        "prefix_location_unavailable: the current Windows environment is unavailable"
    );
    let source = configured_source.canonicalize()?;
    let blank = empty_environment(&configured_source, &record);
    for entry in fs::read_dir(data_dir.join("instances"))? {
        let other = entry?.path();
        if other.file_name() == instance.file_name() {
            continue;
        }
        if let Ok(other_record) = read_instance(&other)
            && let Ok(other_prefix) = engine_prefix_dir(&other, &other_record).canonicalize()
        {
            anyhow::ensure!(
                !other_prefix.starts_with(&source) && !source.starts_with(&other_prefix),
                "This Windows environment overlaps another instance."
            );
        }
    }

    let library_registry = library_id
        .map(|id| {
            anyhow::ensure!(valid_library_id(id), "Invalid prefix library ID.");
            Ok::<_, anyhow::Error>(data_dir.canonicalize()?.join("prefix-libraries").join(id))
        })
        .transpose()?;
    let portable = library_registry
        .as_ref()
        .is_some_and(|registry| registry.join("location.json").is_file());
    let library_path = library_registry
        .as_ref()
        .map(|registry| registry.join(if portable { "library" } else { "volume" }));
    record.prefix_path_override = if let Some(directory) = library_path.as_deref().or(directory) {
        anyhow::ensure!(
            directory.is_absolute(),
            "Choose an absolute destination folder."
        );
        let directory = directory
            .canonicalize()
            .context("Open the destination folder")?;
        anyhow::ensure!(
            directory.is_dir()
                && !directory.starts_with(&source)
                && !directory.starts_with(&instance),
            "Choose a folder outside the current environment and instance."
        );
        require_apfs(&directory)?;
        let library = if portable {
            anyhow::ensure!(
                library_marker_matches(&directory, library_id.unwrap_or("")),
                "prefix_location_unavailable: connect the registered Exevery library"
            );
            library_path.context("Missing prefix library path")?
        } else {
            let path = library_path
                .as_deref()
                .unwrap_or(&directory)
                .join(PREFIX_LIBRARY);
            match fs::create_dir(&path) {
                Ok(()) => (),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(error) => return Err(error).context("Create Exevery prefix library"),
            }
            anyhow::ensure!(
                fs::symlink_metadata(&path)?.is_dir(),
                "Invalid Exevery prefix library."
            );
            path
        };
        Some(
            library
                .join(instance_id)
                .to_str()
                .context("Invalid path")?
                .to_owned(),
        )
    } else {
        None
    };
    let destination = engine_prefix_dir(&instance, &record);
    if destination.canonicalize().is_ok_and(|path| path == source) {
        return write_json(&json!({ "ok": true, "prefix_dir": destination }));
    }
    let parent = destination.parent().context("Missing destination parent")?;
    require_apfs(parent)?;
    anyhow::ensure!(
        !destination.starts_with(&source),
        "Destination is inside the source."
    );
    match fs::symlink_metadata(&destination) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(error.into()),
        Ok(_) => bail!("Destination already exists. Choose another folder."),
    }
    let _launch = metal_instance_control::snapshot_guard(&instance, &source, true)?;
    let valid_copy = |path: &Path, record: &InstanceRecord| {
        if blank {
            empty_environment(path, record)
        } else {
            is_host_metal_prefix_healthy(path, None)
        }
    };
    anyhow::ensure!(
        valid_copy(&configured_source, &record),
        "The current Windows environment has not finished initializing."
    );
    crate::host_metal_policy::record_prefix_runtime_for(
        &crate::host_metal_policy::ARM64_FEX,
        &source,
    )?;
    let original = fs::metadata(&source)?;
    // A removable volume can be replaced while ditto is running. Pin the
    // physical parent, but keep the stable library link in the app record.
    let physical_parent = parent.canonicalize()?;
    let parent_info = fs::metadata(&physical_parent)?;
    let same_directory = |path: &Path, expected: &fs::Metadata| {
        fs::symlink_metadata(path)
            .is_ok_and(|m| m.is_dir() && m.dev() == expected.dev() && m.ino() == expected.ino())
    };
    let destination_ready = || {
        same_directory(&physical_parent, &parent_info)
            && parent.canonicalize().is_ok_and(|p| p == physical_parent)
            && (!portable || library_marker_matches(parent, library_id.unwrap_or("")))
    };
    let stage = reserve_stage(&physical_parent)?;
    let stage_info = fs::metadata(&stage)?;
    let staged_prefix = stage.join("prefix");
    let result = (|| -> Result<_> {
        copy_verified(&source, &staged_prefix)?;
        let history_target = if record.prefix_path_override.is_some() {
            crate::snapshot::external_history(&physical_parent, &record)
        } else {
            instance.join("backups")
        };
        let mut history = crate::snapshot::transfer::Transfer::prepare(
            &instance,
            history_target,
            &stage,
            [&source, &configured_source, &requested_source],
        )?;
        // Keep the spelling used by the caller too. Foundation can present
        // /private/var as /var, including in absolute links inside a prefix.
        rebase_internal_links(
            &staged_prefix,
            [&source, &configured_source, &requested_source],
            0,
        )?;
        if is_managed_location(&destination) {
            stamp_owner(&staged_prefix, &record)?;
        }
        anyhow::ensure!(
            destination_ready()
                && same_directory(&stage, &stage_info)
                && same_directory(&source, &original)
                && valid_copy(&staged_prefix, &record),
            "The source or destination changed while copying."
        );
        history.publish()?;
        let copied = fs::symlink_metadata(&staged_prefix)?;
        let published =
            physical_parent.join(destination.file_name().context("Missing prefix name")?);
        rename_exclusive(&staged_prefix, &published)
            .context("Publish verified Windows environment")?;
        anyhow::ensure!(
            destination_ready()
                && same_directory(&destination, &copied)
                && valid_copy(&destination, &record),
            "The copied Windows environment did not pass validation."
        );
        record.updated_at = now_string();
        if let Err(error) = write_instance(&instance, &record) {
            if destination_ready() && same_directory(&published, &copied) {
                let _ = fs::remove_dir_all(&published);
            }
            return Err(error).context("Switch to the copied Windows environment");
        }
        history.commit();
        Ok((copied, history))
    })();
    if same_directory(&stage, &stage_info) {
        let _ = fs::remove_dir_all(&stage);
    }
    let (copied, history) = result?;

    let destination_available = destination_ready()
        && same_directory(&destination, &copied)
        && valid_copy(&destination, &record)
        && (!is_managed_location(&destination)
            || check_managed_location(&destination, &record).is_ok());
    // Once the app record points at the verified copy, a cleanup
    // failure leaves an extra source copy and never rolls back the switch.
    let source_removed = destination_available
        && same_directory(&source, &original)
        && history.retire()
        && fs::remove_dir_all(&source).is_ok();
    write_json(&json!({
        "ok": true, "prefix_dir": destination, "source_removed": source_removed,
        "source_dir": source,
    }))
}

#[cfg(not(target_os = "macos"))]
pub fn cmd_move_prefix(
    _data_dir: &Path,
    _instance_id: &str,
    _directory: Option<&Path>,
    _library_id: Option<&str>,
) -> Result<()> {
    bail!("Moving a Windows environment requires macOS and APFS.")
}

pub(crate) fn valid_library_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

#[cfg(target_os = "macos")]
fn require_apfs(path: &Path) -> Result<()> {
    use std::{
        ffi::{CStr, CString},
        os::unix::ffi::OsStrExt,
    };
    let path = CString::new(path.as_os_str().as_bytes())?;
    let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(path.as_ptr(), &mut stat) } != 0 {
        return Err(std::io::Error::last_os_error()).context("Check destination filesystem");
    }
    anyhow::ensure!(
        unsafe { CStr::from_ptr(stat.f_fstypename.as_ptr()) }.to_bytes() == b"apfs",
        "Choose an APFS volume for the Windows environment. An exFAT drive can store game files."
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn reserve_stage(parent: &Path) -> Result<PathBuf> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let template = parent.join(".exevery-prefix-move.XXXXXX");
    let mut bytes = CString::new(template.as_os_str().as_bytes())?.into_bytes_with_nul();
    if unsafe { libc::mkdtemp(bytes.as_mut_ptr().cast()) }.is_null() {
        return Err(std::io::Error::last_os_error()).context("Create temporary copy directory");
    }
    bytes.pop();
    Ok(PathBuf::from(std::ffi::OsStr::from_bytes(&bytes)))
}

#[cfg(target_os = "macos")]
pub(crate) fn copy_verified(source: &Path, target: &Path) -> Result<()> {
    run_copy_tool(
        Command::new("/usr/bin/ditto").arg(source).arg(target),
        "Copy Windows environment",
    )?;
    let mut contents = source.as_os_str().to_owned();
    contents.push("/");
    let report = run_copy_tool(
        Command::new("/usr/bin/rsync")
            .args([
                "--recursive",
                "--links",
                "--checksum",
                "--dry-run",
                "--delete",
                "--itemize-changes",
            ])
            .arg(contents)
            .arg(target),
        "Verify Windows environment copy",
    )?;
    anyhow::ensure!(
        report.stdout.is_empty(),
        "The Windows environment copy did not match the source."
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn run_copy_tool(command: &mut Command, step: &str) -> Result<std::process::Output> {
    let output = command.output().with_context(|| step.to_owned())?;
    anyhow::ensure!(
        output.status.success(),
        "{step}: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(output)
}

#[cfg(target_os = "macos")]
pub(crate) fn rebase_internal_links(
    stage: &Path,
    source_paths: [&Path; 3],
    depth: usize,
) -> Result<()> {
    for entry in fs::read_dir(stage)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            let path = entry.path();
            let link = fs::read_link(&path)?;
            if let Some(target) = source_paths
                .iter()
                .find_map(|source| link.strip_prefix(source).ok())
            {
                let mut relative = PathBuf::new();
                for _ in 0..depth {
                    relative.push("..");
                }
                relative.push(target);
                if relative.as_os_str().is_empty() {
                    relative.push(".");
                }
                fs::remove_file(&path)?;
                std::os::unix::fs::symlink(relative, &path)?;
            }
        } else if kind.is_dir() {
            rebase_internal_links(&entry.path(), source_paths, depth + 1)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn rename_exclusive(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
