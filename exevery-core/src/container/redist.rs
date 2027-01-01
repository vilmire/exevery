use super::*;

#[derive(Debug, Clone)]
pub struct RedistributablePackSpec {
    pub pack_id: &'static str,
    pub trigger_dlls: &'static [&'static str],
}

/// Which pack a game needs, from the DLLs it imports. Only a DLL that Wine has
/// no builtin for triggers one: Wine's own file is never replaced, so a pack
/// would add nothing to an app that imports msvcr100 or d3dx9_43 alone.
pub const REDISTRIBUTABLE_CATALOG: &[RedistributablePackSpec] = &[
    RedistributablePackSpec {
        pack_id: "vcrun6",
        trigger_dlls: &["mfc42.dll", "mfc42u.dll"],
    },
    RedistributablePackSpec {
        pack_id: "vcrun2005",
        trigger_dlls: crate::redist::VCRUN2005.downloads[0].x86,
    },
    RedistributablePackSpec {
        pack_id: "vcrun2008",
        trigger_dlls: crate::redist::VCRUN2008.downloads[0].x86,
    },
    RedistributablePackSpec {
        pack_id: "vcrun2010",
        trigger_dlls: &["mfc100.dll", "mfc100u.dll", "mfcm100.dll", "mfcm100u.dll"],
    },
    RedistributablePackSpec {
        pack_id: "vcrun2012",
        trigger_dlls: &["mfc110.dll", "mfc110u.dll", "mfcm110.dll", "mfcm110u.dll"],
    },
    RedistributablePackSpec {
        pack_id: "vcrun2013",
        trigger_dlls: &["mfc120.dll", "mfc120u.dll", "mfcm120.dll", "mfcm120u.dll"],
    },
    RedistributablePackSpec {
        pack_id: "vcrun2022",
        trigger_dlls: &["mfc140.dll", "mfc140u.dll", "mfcm140.dll", "mfcm140u.dll"],
    },
    RedistributablePackSpec {
        pack_id: "vb6run",
        trigger_dlls: crate::redist::VB6RUN.downloads[0].x86,
    },
    // Not fetched as a pack: see `crate::dotnet`.
    RedistributablePackSpec {
        pack_id: "dotnet",
        trigger_dlls: &["mscoree.dll"],
    },
];

pub fn redistributable_packs_for_imported_dlls(imported_dlls: &[String]) -> Vec<String> {
    let mut packs = Vec::new();
    for spec in REDISTRIBUTABLE_CATALOG {
        if spec.trigger_dlls.iter().any(|trigger| {
            imported_dlls
                .iter()
                .any(|imp| imp.eq_ignore_ascii_case(trigger))
        }) {
            packs.push(spec.pack_id.to_string());
        }
    }
    packs
}

const PROVISIONED_DEPS_FILE: &str = ".exevery-provisioned-deps.json";

/// What the last launch found and added, in the prefix's
/// `.exevery-provisioned-deps.json`.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct ProvisionedDepsRecord {
    schema_version: u32,
    /// The packs the app needs, also those not downloaded yet.
    provisioned_packs: Vec<String>,
    /// The user's files this prefix got, as `name` (32-bit) or `x64/name`.
    added_user_files: BTreeMap<String, AddedUserFile>,
}

/// Tells a copy this module made from a file the app put in its place, and
/// whether the user has replaced the original since.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct AddedUserFile {
    source: FileStamp,
    copy: FileStamp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct FileStamp {
    len: u64,
    modified_ns: u64,
}

impl FileStamp {
    fn of(path: &Path) -> Option<Self> {
        let meta = fs::symlink_metadata(path).ok()?;
        let modified = meta.modified().ok()?;
        let since_epoch = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(Self {
            len: meta.len(),
            modified_ns: u64::try_from(since_epoch.as_nanos()).ok()?,
        })
    }
}

/// The two Windows system folders of a prefix, to which DLLs are only added:
/// a file that is there, or that Wine has a builtin for, stays.
pub(super) struct SystemFolders<'a> {
    prefix_dir: &'a Path,
    runtime_dir: Option<&'a Path>,
}

impl<'a> SystemFolders<'a> {
    pub(super) fn new(prefix_dir: &'a Path, runtime_dir: Option<&'a Path>) -> Self {
        Self {
            prefix_dir,
            runtime_dir,
        }
    }

    pub(super) fn path(&self, arch: crate::redist::Arch, name: &str) -> PathBuf {
        let folder = match arch {
            crate::redist::Arch::X86 => "syswow64",
            crate::redist::Arch::X64 => "system32",
        };
        self.prefix_dir
            .join("drive_c/windows")
            .join(folder)
            .join(name)
    }

    /// The runtime's builtin of that name, whether or not the prefix has its
    /// copy.
    pub(super) fn builtin(&self, arch: crate::redist::Arch, name: &str) -> Option<PathBuf> {
        let folder = match arch {
            crate::redist::Arch::X86 => "i386-windows",
            crate::redist::Arch::X64 => "aarch64-windows",
        };
        let file = self
            .runtime_dir?
            .join("wine/lib/wine")
            .join(folder)
            .join(name);
        file.is_file().then_some(file)
    }

    /// Whether what Wine has is known: from the runtime, or from a prefix it
    /// has set up.
    fn wine_is_known(&self) -> bool {
        self.runtime_dir.is_some()
            || self
                .path(crate::redist::Arch::X64, "kernel32.dll")
                .is_file()
    }

    /// Adds a Microsoft or user DLL. Returns whether it was copied.
    pub(super) fn add(&self, src: &Path, arch: crate::redist::Arch, name: &str) -> Result<bool> {
        let dst = self.path(arch, name);
        if fs::symlink_metadata(&dst).is_ok() || self.builtin(arch, name).is_some() {
            return Ok(false);
        }
        copy_whole(src, &dst)?;
        Ok(true)
    }
}

/// Copies by rename, so a DLL is there whole or not at all.
pub(super) fn copy_whole(src: &Path, dst: &Path) -> Result<()> {
    let folder = dst.parent().context("a DLL needs a folder")?;
    let name = dst.file_name().unwrap_or_default().to_string_lossy();
    let partial = folder.join(format!(".{name}.partial"));
    let _ = fs::remove_file(&partial);
    fs::create_dir_all(folder)
        .and_then(|()| fs::copy(src, &partial).map(|_| ()))
        .and_then(|()| fs::rename(&partial, dst))
        .inspect_err(|_| {
            let _ = fs::remove_file(&partial);
        })
        .with_context(|| format!("cannot copy {} to {}", src.display(), dst.display()))
}

/// Adds the files of `pack` the prefix lacks, from the first folder that has
/// each; `only` limits it to one DLL. Returns the names copied.
pub(super) fn add_pack_files(
    folders: &SystemFolders,
    config: &ContainerConfig,
    pack: &crate::redist::RedistPack,
    only: Option<&str>,
    failures: &mut Vec<String>,
) -> Vec<String> {
    let mut added = Vec::new();
    let sources = find_redist_pack_source_dirs(folders.prefix_dir, config, pack.pack_id);
    for arch in crate::redist::Arch::ALL {
        for name in pack.downloads.iter().flat_map(|d| d.files(arch)) {
            if only.is_some_and(|only| !only.eq_ignore_ascii_case(name)) {
                continue;
            }
            let Some(src) = sources
                .iter()
                .map(|dir| arch.pack_subdir(dir).join(name))
                .find(|file| file.is_file())
            else {
                continue;
            };
            match folders.add(&src, arch, name) {
                Ok(true) => added.push((*name).to_string()),
                Ok(false) => {}
                Err(error) => failures.push(format!("{error:#}")),
            }
        }
    }
    added
}

/// Gives an app that is about to open the DLLs a real Windows would have: the
/// user's own files, then, while the setting is on, the common runtimes and
/// those the app's programs import. Everything comes from this Mac;
/// `redist ensure` downloads. The caller makes sure the app is not running.
///
/// Returns what could not be done, for the log: the app opens without it.
pub(super) fn provision_windows_runtimes(
    data_dir: &Path,
    prefix_dir: &Path,
    config: &ContainerConfig,
    runtime_dir: Option<&Path>,
    targets: &[String],
) -> Vec<String> {
    let mut failures = Vec::new();
    let folders = SystemFolders::new(prefix_dir, runtime_dir);
    if !folders.wine_is_known() {
        return failures;
    }
    let record_path = prefix_dir.join(PROVISIONED_DEPS_FILE);
    let previous = read_provisioned_deps(prefix_dir).unwrap_or_default();
    let mut record = ProvisionedDepsRecord {
        schema_version: 1,
        ..previous.clone()
    };

    for (arch, name) in crate::redist::user_file_names(data_dir) {
        let label = match arch {
            crate::redist::Arch::X86 => name.clone(),
            crate::redist::Arch::X64 => format!("x64/{name}"),
        };
        let src = arch
            .pack_subdir(&crate::redist::user_dir(data_dir))
            .join(&name);
        let dst = folders.path(arch, &name);
        let source = FileStamp::of(&src);
        // The user replaced a file this prefix got from them.
        let outdated = record.added_user_files.get(&label).is_some_and(|added| {
            Some(&added.source) != source.as_ref()
                && Some(&added.copy) == FileStamp::of(&dst).as_ref()
        });
        let copied = if outdated {
            copy_whole(&src, &dst).map(|()| true)
        } else {
            folders.add(&src, arch, &name)
        };
        match copied {
            Ok(true) => {
                if let (Some(source), Some(copy)) = (source, FileStamp::of(&dst)) {
                    record
                        .added_user_files
                        .insert(label, AddedUserFile { source, copy });
                }
            }
            Ok(false) => {}
            Err(error) => failures.push(format!("{error:#}")),
        }
    }

    if crate::redist::enabled(data_dir) {
        record.provisioned_packs = required_redist_packs_for_targets(prefix_dir, targets);
        let common = crate::redist::COMMON_RUNTIMES.iter();
        let needed = record
            .provisioned_packs
            .iter()
            .filter_map(|id| crate::redist::pack(id));
        for pack in common.chain(needed) {
            add_pack_files(&folders, config, pack, None, &mut failures);
        }
    }

    if record != previous
        && let Err(error) = serde_json::to_vec_pretty(&record)
            .map_err(anyhow::Error::from)
            .and_then(|json| Ok(fs::write(&record_path, json)?))
    {
        failures.push(format!("cannot write {}: {error:#}", record_path.display()));
    }
    failures
}

fn read_provisioned_deps(prefix_dir: &Path) -> Option<ProvisionedDepsRecord> {
    let bytes = fs::read(prefix_dir.join(PROVISIONED_DEPS_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(super) fn find_redist_pack_source_dirs(
    prefix_dir: &Path,
    config: &ContainerConfig,
    pack_id: &str,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let slug = config
        .store_preset
        .as_deref()
        .unwrap_or_default()
        .to_string();

    if let Some(inst_dir) = infer_instance_dir_from_prefix(prefix_dir) {
        dirs.push(inst_dir.join("dependencies").join(pack_id));
        dirs.push(inst_dir.join("profile/dependencies").join(pack_id));
        if let Some(data_dir) = inst_dir.parent().and_then(Path::parent) {
            dirs.push(data_dir.join("redist").join(pack_id));
            if !slug.is_empty() {
                dirs.push(data_dir.join("cache").join(&slug).join(pack_id));
            }
        }
    }

    if let Ok(env_prof) = std::env::var("EXEVERY_PROFILES_DIR") {
        let trimmed = env_prof.trim();
        if !trimmed.is_empty() {
            let prof_dir = PathBuf::from(trimmed);
            dirs.push(prof_dir.join("common/redist").join(pack_id));
        }
    }
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(exe_dir) = cur_exe.parent() {
            for rel in ["../profiles", "../Resources/profiles", "../../profiles"] {
                let prof_dir = exe_dir.join(rel);
                dirs.push(prof_dir.join("common/redist").join(pack_id));
            }
        }
    }

    if let Some(repo_root) = crate::source_root() {
        if !slug.is_empty() {
            dirs.push(
                repo_root
                    .join("profiles")
                    .join(&slug)
                    .join("dependencies")
                    .join(pack_id),
            );
        }
    }

    if let Some(home) = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
    {
        dirs.push(crate::edition::app_folder(&home, "redist").join(pack_id));
    }
    dirs
}

pub(super) const APP_DIR_SCAN_MAX_DEPTH: usize = 3;
pub(super) const APP_DIR_SCAN_MAX_FILES: usize = 1024;
pub(super) const APP_DIR_SCAN_MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// What an earlier scan found in each module, so a launch only reads the
/// modules that changed. Keyed by path, checked by size and modification time.
/// Kept next to the prefix; losing it costs one full scan.
pub(super) const PE_IMPORT_CACHE_FILE: &str = ".redist-needs-cache.json";

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct PeImportCacheEntry {
    len: u64,
    modified_ns: u128,
    packs: Vec<String>,
}

#[derive(Debug, Default)]
pub(super) struct PeImportCache {
    entries: BTreeMap<String, PeImportCacheEntry>,
    seen: BTreeMap<String, PeImportCacheEntry>,
    changed: bool,
}

impl PeImportCache {
    fn load(path: &Path) -> Self {
        let entries = fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            entries,
            ..Self::default()
        }
    }

    fn packs_for(&mut self, path: &Path, meta: &fs::Metadata) -> Option<Vec<String>> {
        let key = path.to_string_lossy().into_owned();
        let len = meta.len();
        let modified_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())?;
        if let Some(hit) = self
            .entries
            .get(&key)
            .or_else(|| self.seen.get(&key))
            .filter(|e| e.len == len && e.modified_ns == modified_ns)
        {
            let hit = hit.clone();
            self.seen.insert(key, hit.clone());
            return Some(hit.packs);
        }
        let bytes = fs::read(path).ok()?;
        let packs = analyze_pe_bytes(path, &bytes).required_redistributable_packs;
        self.seen.insert(
            key,
            PeImportCacheEntry {
                len,
                modified_ns,
                packs: packs.clone(),
            },
        );
        self.changed = true;
        Some(packs)
    }

    /// Keeps only the modules this scan saw, so the file does not grow with
    /// every folder ever scanned.
    fn save(self, path: &Path) {
        if !self.changed && self.seen.len() == self.entries.len() {
            return;
        }
        if let Ok(bytes) = serde_json::to_vec(&self.seen) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, bytes).is_ok() {
                let _ = fs::rename(&tmp, path);
            }
        }
    }
}

pub(super) fn redistributable_packs_in_app_dir_cached(
    dir: &Path,
    cache: &mut PeImportCache,
) -> Vec<String> {
    let mut packs: Vec<String> = Vec::new();
    let mut scanned = 0usize;
    let mut stack: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];
    while let Some((current, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if file_type.is_dir() {
                if depth + 1 < APP_DIR_SCAN_MAX_DEPTH {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let is_module = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| matches!(e.to_ascii_lowercase().as_str(), "dll" | "exe" | "ocx"))
                .unwrap_or(false);
            if !is_module {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() > APP_DIR_SCAN_MAX_FILE_BYTES {
                continue;
            }
            if scanned >= APP_DIR_SCAN_MAX_FILES {
                return packs;
            }
            scanned += 1;
            let Some(found) = cache.packs_for(&path, &meta) else {
                continue;
            };
            for pack in found {
                if !packs.contains(&pack) {
                    packs.push(pack);
                }
            }
        }
    }
    packs
}

/// The packs an app needs, from what its launch targets and the modules beside
/// them import. Reads only; each module is read again only after it changed.
pub(crate) fn required_redist_packs_for_targets(
    prefix_dir: &Path,
    targets: &[String],
) -> Vec<String> {
    let mut required: Vec<String> = Vec::new();
    let mut need = |packs: Vec<String>| {
        for pack in packs {
            if !required.contains(&pack) {
                required.push(pack);
            }
        }
    };
    let inst_dir = infer_instance_dir_from_prefix(prefix_dir);

    // 1. Declarative profile dependencies.
    for profile in ["profile/profile.yaml", "profile.lock.yaml"] {
        let text = inst_dir
            .as_ref()
            .and_then(|dir| fs::read_to_string(dir.join(profile)).ok())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if text.contains("mfc42.dll") || text.contains("vcrun6") {
            need(vec!["vcrun6".to_string()]);
        }
    }

    // 2. The launch targets' own imports, and those of the modules in their
    // folders: a target is often only a starter, and the DLL that needs the
    // runtime is loaded later. A target in C:\windows (notepad, regedit) is
    // Wine's own.
    let windows_dir = prefix_dir.join("drive_c/windows");
    let cache_path = inst_dir.map(|dir| dir.join(PE_IMPORT_CACHE_FILE));
    let mut cache = cache_path
        .as_deref()
        .map(PeImportCache::load)
        .unwrap_or_default();
    let mut scanned: Vec<PathBuf> = Vec::new();
    for target in targets {
        let Some(program) = map_win_path_in_prefix(prefix_dir, target) else {
            continue;
        };
        if program.starts_with(&windows_dir) {
            continue;
        }
        if let Some(meta) = fs::metadata(&program).ok().filter(fs::Metadata::is_file) {
            need(cache.packs_for(&program, &meta).unwrap_or_default());
        }
        if let Some(folder) = program.parent()
            && folder.is_dir()
            && !scanned.iter().any(|dir| dir == folder)
        {
            need(redistributable_packs_in_app_dir_cached(folder, &mut cache));
            scanned.push(folder.to_path_buf());
        }
    }
    if let Some(path) = cache_path.filter(|p| p.parent().is_some_and(Path::is_dir)) {
        cache.save(&path);
    }
    required
}

/// Fetchable packs an installed app needs: what its registered executables
/// and their folders import, plus whatever an earlier launch recorded (a
/// recipe can retarget the launch to an executable no registration names).
/// Reads only; never touches the network.
pub fn redist_packs_needed_by_instance(data_dir: &Path, instance_id: &str) -> Result<Vec<String>> {
    crate::instance::validate_instance_id_shape(instance_id)?;
    let inst_dir = instance_dir(data_dir, instance_id);
    let prefix_dir = prefix_dir_of(&inst_dir);
    let mut targets: Vec<String> = read_registrations(&inst_dir)?
        .map(|store| store.registrations.iter().map(|r| r.path.clone()).collect())
        .unwrap_or_default();
    if let Some(target) = read_compatibility_recipe(&inst_dir)
        .and_then(|r| r.target_exe)
        .filter(|t| !t.trim().is_empty())
    {
        targets.push(target);
    }
    let mut packs = required_redist_packs_for_targets(&prefix_dir, &targets);
    for recorded in recorded_redist_packs(&inst_dir) {
        if !packs.contains(&recorded) {
            packs.push(recorded);
        }
    }
    packs.retain(|p| crate::redist::pack(p).is_some());
    Ok(packs)
}

/// Packs the app's last launch found it needed.
pub fn recorded_redist_packs(inst_dir: &Path) -> Vec<String> {
    read_provisioned_deps(&prefix_dir_of(inst_dir))
        .map(|record| record.provisioned_packs)
        .unwrap_or_default()
}

/// Where the app's Windows files are, without making or checking the folder.
fn prefix_dir_of(inst_dir: &Path) -> PathBuf {
    match read_instance(inst_dir) {
        Ok(record) => engine_prefix_dir(inst_dir, &record),
        Err(_) => inst_dir.join(ARM64_FEX_PREFIX_DIR_NAME),
    }
}
