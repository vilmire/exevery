//! The Windows environments, for a program built on this core: its settings in
//! their records, and how controllers and keys are written for the runtime.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde_json::{Map, Value};

use crate::{container, instance, registration};

pub use crate::container::game_recipe::{
    program_in_folder, program_ini_filenames, program_ini_keys, program_route_stamp,
};
pub use crate::container::{ContainerConfig, controller, normalize_display_resolution_limit};
pub use crate::edition::KeyRegistry;
pub use crate::json_file::edit_json_object;

/// Keys by name, and the codes the runtime knows them by.
pub mod keys {
    pub use crate::container::{
        MAC_COMMAND_KEY_CHOICES, MAC_OPTION_KEY_CHOICES,
        key_map::{
            QMK_ALIASES, WIN_KEY_NONE, WIN_KEYS, WinKey, canonical, modifier_registry, win_key,
        },
    };
}

/// One environment: its folder and its record.
pub struct Environment {
    data_dir: PathBuf,
    dir: PathBuf,
    original: ContainerConfig,
    record: instance::InstanceRecord,
}

impl Environment {
    pub fn open(data_dir: &Path, id: &str) -> Result<Self> {
        let dir = instance::instance_dir(data_dir, id);
        let record = instance::read_instance(&dir)?;
        Ok(Self {
            data_dir: data_dir.into(),
            dir,
            original: record.container_config.clone(),
            record,
        })
    }

    /// Every one that can be read, in the order of their folders.
    pub fn all(data_dir: &Path) -> Vec<Self> {
        let Ok(entries) = std::fs::read_dir(data_dir.join("instances")) else {
            return Vec::new();
        };
        let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        dirs.sort();
        dirs.into_iter()
            .filter_map(|dir| {
                let record = instance::read_instance(&dir).ok()?;
                Some(Self {
                    data_dir: data_dir.into(),
                    original: record.container_config.clone(),
                    record,
                    dir,
                })
            })
            .collect()
    }

    fn directories(data_dir: &Path) -> Result<Vec<PathBuf>> {
        let entries = match fs::read_dir(data_dir.join("instances")) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut dirs = Vec::new();
        for entry in entries {
            let dir = entry?.path();
            if dir.metadata()?.is_dir() && dir.join("instance.json").try_exists()? {
                dirs.push(dir);
            }
        }
        dirs.sort();
        Ok(dirs)
    }

    /// A list used for reviewing shared changes must not omit unreadable records.
    pub fn all_checked(data_dir: &Path) -> Result<Vec<Self>> {
        Self::directories(data_dir)?
            .iter()
            .map(|dir| {
                let id = dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .context("Invalid environment folder")?;
                let environment = Self::open(data_dir, id)?;
                ensure!(environment.id() == id, "Environment changed");
                Ok(environment)
            })
            .collect()
    }

    /// Edit an existing shared settings file and the extra settings that
    /// reference it. The caller holds the shared file's writer lock throughout.
    pub fn edit_shared_settings<T>(
        data_dir: &Path,
        path: &Path,
        change: impl FnOnce(&mut [Self], &mut Map<String, Value>) -> Result<T>,
    ) -> Result<T> {
        let dirs = Self::directories(data_dir)?;
        let mut locks = Vec::new();
        for dir in &dirs {
            let id = dir
                .file_name()
                .and_then(|s| s.to_str())
                .context("Invalid environment folder")?;
            locks.push(instance::InstanceActionLock::acquire(dir, id)?);
        }
        let mut environments = Self::all_checked(data_dir)?;
        ensure!(
            environments.iter().map(|env| &env.dir).eq(&dirs),
            "Environments changed"
        );
        let before = fs::read(path)?;
        let mut shared: Map<String, Value> = serde_json::from_slice(&before)?;
        let original = shared.clone();
        let answer = change(&mut environments, &mut shared)?;
        let mut edits = Vec::new();
        for env in environments {
            let extra = &env.config().extra;
            if extra == &env.original.extra {
                continue;
            }
            let file = env.dir.join("instance.json");
            let bytes = fs::read(&file)?;
            let mut record: Value = serde_json::from_slice(&bytes)?;
            let current: instance::InstanceRecord = serde_json::from_value(record.clone())?;
            ensure!(
                current.instance_id == env.id()
                    && current.created_at == env.created_at()
                    && current.status == env.record.status
                    && current.container_config.extra == env.original.extra,
                "Environment changed"
            );
            let fields = record["container_config"]
                .as_object_mut()
                .context("Invalid settings")?;
            for key in env.original.extra.keys() {
                if !extra.contains_key(key) {
                    fields.remove(key);
                }
            }
            fields.extend(extra.clone());
            record["updated_at"] = Value::String(instance::now_string());
            edits.push((file, bytes, serde_json::to_vec_pretty(&record)?));
        }
        ensure!(Self::directories(data_dir)? == dirs, "Environments changed");
        if shared != original {
            edits.push((
                path.to_path_buf(),
                before,
                serde_json::to_vec_pretty(&shared)?,
            ));
        }
        crate::json_file::publish_group(edits)?;
        Ok(answer)
    }

    pub fn created_at(&self) -> &str {
        &self.record.created_at
    }

    pub fn id(&self) -> &str {
        &self.record.instance_id
    }

    pub fn is_running(&self) -> bool {
        self.record.status == "running"
    }

    pub fn config(&self) -> &ContainerConfig {
        &self.record.container_config
    }

    pub fn config_mut(&mut self) -> &mut ContainerConfig {
        &mut self.record.container_config
    }

    pub fn save(&mut self) -> Result<()> {
        let _lock = instance::InstanceActionLock::acquire(&self.dir, self.id())?;
        let mut latest = instance::read_instance(&self.dir)?;
        ensure!(
            latest.instance_id == self.id() && latest.created_at == self.created_at(),
            "Environment changed"
        );
        // A controller or keyboard editor may have stayed open during other edits.
        let original = serde_json::to_value(&self.original)?;
        let edited = serde_json::to_value(self.config())?;
        let mut current = serde_json::to_value(&latest.container_config)?;
        let fields = current.as_object_mut().unwrap();
        for key in original
            .as_object()
            .unwrap()
            .keys()
            .chain(edited.as_object().unwrap().keys())
        {
            if original.get(key) == edited.get(key) || fields.get(key) == edited.get(key) {
                continue;
            }
            anyhow::ensure!(
                fields.get(key) == original.get(key),
                "Setting {key} changed. Reload before saving."
            );
            if let Some(value) = edited.get(key) {
                fields.insert(key.clone(), value.clone());
            } else {
                fields.remove(key);
            }
        }
        latest.container_config = serde_json::from_value(current)?;
        latest.updated_at = instance::now_string();
        instance::write_instance(&self.dir, &latest)?;
        self.original = latest.container_config.clone();
        self.record = latest;
        Ok(())
    }

    /// Inspect runtime state without creating a prefix on a disconnected drive.
    pub fn prefix_path(&self) -> PathBuf {
        container::engine_prefix_dir(&self.dir, &self.record)
    }

    pub fn prefix_dir(&self) -> Result<PathBuf> {
        container::resolve_container_prefix_dir(&self.dir, &self.record)
    }

    /// The programs known in it, by [`program_name`].
    pub fn programs(&self) -> Vec<String> {
        let Ok(Some(store)) = registration::read_registrations(&self.dir) else {
            return Vec::new();
        };
        store
            .registrations
            .iter()
            .filter_map(|r| program_name(&r.path))
            .collect()
    }

    /// The programs whose windows are a launcher's in it.
    pub fn launcher_programs(&self) -> Vec<String> {
        controller::launcher_programs(&self.data_dir, &self.dir, self.config())
    }

    /// Writes how controllers act in it, for what runs in it now.
    pub fn write_controller_conf(&self) -> Result<()> {
        controller::write_conf(&controller::ControllerTarget {
            data_dir: &self.data_dir,
            inst_dir: &self.dir,
            prefix_dir: &self.prefix_dir()?,
            config: self.config(),
        })
        .map(|_| ())
    }
}

/// The programs whose windows are the launcher's in the environment `target` is of.
pub fn launcher_programs(target: &controller::ControllerTarget) -> Vec<String> {
    controller::launcher_programs(target.data_dir, target.inst_dir, target.config)
}

/// The name a program's own settings are kept under: its file name in lower
/// case. None for what is no .exe.
pub fn program_name(exe_or_path: &str) -> Option<String> {
    container::key_map::game_layout_key(exe_or_path)
}

/// When a process started, or none when it has ended.
pub fn process_start_secs(pid: u32) -> Option<u64> {
    instance::process_start_secs(pid)
}

/// A command's answer.
pub fn write_json(value: &serde_json::Value) -> Result<()> {
    instance::write_json(value)
}

/// Resolve program files under the same lock order as per-program settings.
/// Keep the session lock until a reviewed edit finishes.
pub fn with_program_files<T>(
    data: &Path,
    id: &str,
    idle: bool,
    operation: impl FnOnce(&Environment, &[u8]) -> Result<T>,
) -> Result<T> {
    ensure!(
        !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\', '\0']),
        "Invalid environment"
    );
    let dir = instance::instance_dir(data, id);
    let _action = instance::InstanceActionLock::acquire(&dir, id)?;
    let path = instance::registrations_path(&dir);
    let _registration = crate::json_file::lock(&path)?;
    let environment = Environment::open(data, id)?;
    ensure!(environment.id() == id, "Wrong environment");
    let _session = idle
        .then(|| instance::idle_session_guard(&dir))
        .transpose()?;
    operation(&environment, &fs::read(path)?)
}

/// Change only reviewed live controls. The regular in-game settings import
/// remembers edits. A different current value means the user has taken over.
pub fn change_live_display(prefix: &Path, edits: &[(&str, &str, &str)]) -> Result<bool> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let path = container::stats_overlay_conf_path(prefix);
    let folder = path.parent().context("No display settings")?;
    ensure!(
        folder.symlink_metadata()?.is_dir(),
        "Invalid display folder"
    );
    let _lock = container::lock_overlay(prefix)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= 1024 * 1024,
        "Invalid display settings"
    );
    let mut original = String::new();
    file.take(1024 * 1024 + 1).read_to_string(&mut original)?;
    ensure!(original.len() <= 1024 * 1024, "Invalid display settings");
    let mut next = original.clone();
    let mut seen = std::collections::BTreeSet::new();
    for &(key, from, to) in edits {
        let choices: &[&str] = match key {
            "frame_generation" => &["0", "1", "2", "3", "4"],
            "metalfx_scale" => &container::METALFX_SCALES,
            _ => anyhow::bail!("Unknown live setting"),
        };
        ensure!(
            choices.contains(&from) && choices.contains(&to) && seen.insert(key),
            "Invalid live setting"
        );
        let mut rows = original
            .lines()
            .filter_map(|row| row.split_once('='))
            .filter(|(name, _)| *name == key);
        let (_, current) = rows.next().context("Missing live setting")?;
        ensure!(rows.next().is_none(), "Duplicate live setting");
        if current != from {
            continue;
        }
        next = next
            .split_inclusive('\n')
            .map(|row| {
                if row.trim_end_matches(['\r', '\n']) == format!("{key}={from}") {
                    row.replacen(&format!("{key}={from}"), &format!("{key}={to}"), 1)
                } else {
                    row.to_owned()
                }
            })
            .collect();
    }
    if original == next {
        return Ok(false);
    }
    crate::json_file::PendingFile::prepare(&path, next.as_bytes())?.publish()?;
    Ok(true)
}

/// Registration and settings operations used by editions. Files are still
/// validated, locked and published by the same transaction in the core.
pub mod settings {
    pub use crate::container::commands::import_stats_overlay_conf;
    pub use crate::container::game_recipe::{
        Change, Changes, History, Plan, ProgramEdits, append_flags, apply_settings, check_ini,
        checksum, component_files, component_plan, digest, display, flag_family, flag_id,
        has_alias, ini_field, issue, layout_paths, local_file, location, overlay_targets,
        pinned_flags, plan as review_program, proposed, publish_files, read_file, recipe_key,
        restore_scope, target_id, target_stamp, unique_names, update_removed_keys,
    };
    pub use crate::container::launch::{
        forward_registration_to_live_session, launch_recipe_for_registration,
    };
    pub use crate::container::launch_env::{
        program_rules, refresh_game_only_env_in_compatdb, stats_overlay_conf_path,
    };
    pub use crate::container::prefix_move::rename_exclusive;
    pub use crate::container::{ARM64_FEX_PREFIX_DIR_NAME, LifecycleGuard};
    pub use crate::container::{GraphicsBackend, create_container, resolve_container_prefix_dir};
    pub use crate::instance::{
        InstanceActionLock, InstanceRecord, instance_dir, read_instance, registrations_path,
    };
    pub use crate::json_file::{PendingFile, lock};
    pub use crate::redist::{Arch, user_dll_arch};
    pub use crate::redist::{VB6RUN, cache_dir};
    pub use crate::registration::{
        ExecutableRegistration, RegistrationStore, read_registrations, write_registrations,
    };
}
