//! The one host-metal runtime revision the product runs ([`ARM64_FEX`]).
//!
//! - A runtime is used only when it is a *verified durable bundle*: a real
//!   (non-symlink) `<id>/<revision>/` directory whose `runtime-manifest.json`
//!   and `wine/runtime.json` name that revision, with an activation stamp
//!   written by [`activate_line_revision`] after every file listed in
//!   `wine/runtime.json` matched its recorded size and sha256.
//! - When it is missing or unverified, selection fails with a message saying
//!   what to do. There is nothing to fall back to.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// The runtime id older apps may name. Their profile snapshots count as
/// host-metal profiles; the runtime itself is refused rather than prepared.
pub const FORMER_RUNTIME_ID: &str = "exevery-macos-host-metal-fex-wine-v1";

/// Written into a bundle once its contents were verified.
pub const ACTIVATION_STAMP: &str = ".exevery-runtime-activation.json";

/// Written into a prefix created on a known runtime revision.
pub const PREFIX_RUNTIME_RECORD: &str = ".exevery-host-metal-runtime.json";

/// The runtime: ARM64-native Wine + FEX.
pub const ARM64_FEX_RUNTIME_ID: &str = "exevery-macos-arm64-fex-wine-v1";

/// The one revision of [`ARM64_FEX_RUNTIME_ID`] that runs.
pub const ARM64_FEX_REVISION: &str = "2027.01.02-arm64-fex-r99";

/// A runtime line: an id and the one revision of it that runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeLine {
    pub id: &'static str,
    pub revision: &'static str,
}

/// The ARM64 + FEX line, the only one.
pub const ARM64_FEX: RuntimeLine = RuntimeLine {
    id: ARM64_FEX_RUNTIME_ID,
    revision: ARM64_FEX_REVISION,
};

impl RuntimeLine {
    /// The line a runtime id names, if it is one of ours.
    pub fn for_id(id: &str) -> Option<Self> {
        [ARM64_FEX].into_iter().find(|l| l.id == id)
    }

    /// Whether `revision` is this line's current revision or an earlier one.
    fn knows(&self, revision: &str) -> bool {
        revision == self.revision
            || matches!(
                (revision_number(revision), revision_number(self.revision)),
                (Some(theirs), Some(ours)) if theirs <= ours
            )
    }

    /// Whether `revision` is a revision of this line from before the current one.
    pub fn is_earlier(&self, revision: &str) -> bool {
        matches!(
            (revision_number(revision), revision_number(self.revision)),
            (Some(theirs), Some(ours)) if theirs < ours
        )
    }

    /// The actionable failure for "this line's runtime is not usable".
    pub fn unavailable_message(&self, why: &str) -> String {
        format!(
            "The Windows runtime {} is not ready ({why}). Install it from the app's library, or run `exevery-core runtime prepare`.",
            self.revision,
        )
    }
}

/// The number a revision ends in: 99 of `2027.01.02-arm64-fex-r99`.
fn revision_number(revision: &str) -> Option<u32> {
    revision.rsplit_once("-arm64-fex-r")?.1.parse().ok()
}

const CURRENT_LINK: &str = "current";
const CURRENT_SWITCH_TMP: &str = ".current.exevery-switch-tmp";

#[derive(Debug, Deserialize)]
struct ManifestIdentity {
    id: Option<String>,
    revision: Option<String>,
    backend: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RuntimeJsonFile {
    sha256: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct RuntimeJson {
    schema_version: u32,
    runtime_id: String,
    revision: String,
    apple_gptk_redistributables_included: bool,
    files: std::collections::BTreeMap<String, RuntimeJsonFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActivatedFileStat {
    pub size: u64,
    pub modified_unix_nanos: u64,
    pub inode: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActivationStamp {
    pub schema_version: u32,
    pub runtime_id: String,
    pub revision: String,
    /// sha256 of `wine/runtime.json` at verification time.
    pub runtime_json_sha256: String,
    pub files_verified: usize,
    pub bytes_verified: u64,
    #[serde(default)]
    pub files: std::collections::BTreeMap<String, ActivatedFileStat>,
}

fn file_stat(meta: &fs::Metadata) -> ActivatedFileStat {
    let modified_unix_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt;
        meta.ino()
    };
    #[cfg(not(unix))]
    let inode = 0;
    ActivatedFileStat {
        size: meta.len(),
        modified_unix_nanos,
        inode,
    }
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

/// Ensures every symlink inside `dir` uses a relative target and resolves to an
/// existing path inside the canonical `dir` root (rejecting symlink cycles,
/// broken links, and symlinks escaping outside the bundle).
pub fn verify_bundle_symlinks_contained(dir: &Path) -> Result<()> {
    if !is_real_dir(dir) {
        bail!("{} is not a real directory", dir.display());
    }
    let canon_dir =
        fs::canonicalize(dir).with_context(|| format!("canonicalize {}", dir.display()))?;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let entries = fs::read_dir(&cur).with_context(|| format!("read_dir {}", cur.display()))?;
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            let meta =
                fs::symlink_metadata(&path).with_context(|| format!("stat {}", path.display()))?;
            let ft = meta.file_type();
            if ft.is_symlink() {
                let target = fs::read_link(&path)
                    .with_context(|| format!("read_link {}", path.display()))?;
                if target.is_absolute() {
                    bail!(
                        "bundle symlink {} points to absolute path {}",
                        path.display(),
                        target.display()
                    );
                }
                let resolved = fs::canonicalize(&path).with_context(|| {
                    format!(
                        "bundle symlink {} -> {} cannot be resolved",
                        path.display(),
                        target.display()
                    )
                })?;
                if !resolved.starts_with(&canon_dir) {
                    bail!(
                        "bundle symlink {} escapes bundle root {} (resolves to {})",
                        path.display(),
                        canon_dir.display(),
                        resolved.display()
                    );
                }
            } else if ft.is_dir() {
                stack.push(path);
            }
        }
    }
    Ok(())
}

fn has_wine_binary(dir: &Path) -> bool {
    let Ok(canon_dir) = fs::canonicalize(dir) else {
        return false;
    };
    ["wine/bin/wine64", "wine/bin/wine", "bin/wine64", "bin/wine"]
        .iter()
        .any(|rel| {
            let candidate = dir.join(rel);
            fs::canonicalize(&candidate).is_ok_and(|resolved| {
                resolved.starts_with(&canon_dir)
                    && fs::symlink_metadata(&resolved).is_ok_and(|m| m.file_type().is_file())
            })
        })
}

fn read_runtime_json(dir: &Path) -> Result<RuntimeJson> {
    let path = dir.join("wine/runtime.json");
    let bytes = read_runtime_json_bytes(&path)?;
    serde_json::from_slice(&bytes).with_context(|| format!("unreadable {}", path.display()))
}

fn read_runtime_json_bytes(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path).with_context(|| format!("missing {}", path.display()))?;
    if !meta.file_type().is_file() {
        bail!("{} is not a regular file", path.display());
    }
    fs::read(path).with_context(|| format!("read {}", path.display()))
}

/// Whether `dir` is a real directory whose manifest and file list name this
/// line and revision.
pub fn check_bundle_identity_for(line: &RuntimeLine, dir: &Path, revision: &str) -> Result<()> {
    let runtime_id = line.id;
    if !is_real_dir(dir) {
        bail!(
            "{} is not a real directory (a symlinked or missing bundle is not accepted)",
            dir.display()
        );
    }
    if dir.file_name().and_then(|n| n.to_str()) != Some(revision) {
        bail!("{} is not named {revision}", dir.display());
    }
    let wine_dir = dir.join("wine");
    if !is_real_dir(&wine_dir) {
        bail!(
            "{}/wine is not a real directory (a symlinked or missing wine tree is not accepted)",
            dir.display()
        );
    }
    let canon_dir =
        fs::canonicalize(dir).with_context(|| format!("canonicalize {}", dir.display()))?;
    let canon_wine_dir = fs::canonicalize(&wine_dir)
        .with_context(|| format!("canonicalize {}", wine_dir.display()))?;
    if canon_wine_dir != canon_dir.join("wine") {
        bail!(
            "{}/wine resolves outside bundle root {}",
            dir.display(),
            canon_dir.display()
        );
    }
    let manifest_path = dir.join("runtime-manifest.json");
    let manifest_meta = fs::symlink_metadata(&manifest_path)
        .with_context(|| format!("missing {}", manifest_path.display()))?;
    if !manifest_meta.file_type().is_file() {
        bail!("{} is not a regular file", manifest_path.display());
    }
    let manifest: ManifestIdentity = serde_json::from_str(
        &fs::read_to_string(&manifest_path)
            .with_context(|| format!("missing {}", manifest_path.display()))?,
    )
    .with_context(|| format!("unreadable {}", manifest_path.display()))?;
    if manifest.id.as_deref() != Some(runtime_id)
        || manifest.revision.as_deref() != Some(revision)
        || manifest.backend.as_deref() != Some("host-metal-v1")
    {
        bail!(
            "{} does not declare {runtime_id} revision {revision} on backend host-metal-v1",
            manifest_path.display()
        );
    }
    let runtime_json = read_runtime_json(dir)?;
    if runtime_json.schema_version != 2
        || runtime_json.runtime_id != runtime_id
        || runtime_json.revision != revision
    {
        bail!(
            "{}/wine/runtime.json does not describe {runtime_id} revision {revision} (schema 2)",
            dir.display()
        );
    }
    if runtime_json.apple_gptk_redistributables_included {
        bail!(
            "{}/wine/runtime.json declares Apple GPTK redistributables",
            dir.display()
        );
    }
    if runtime_json.files.is_empty() {
        bail!("{}/wine/runtime.json lists no files", dir.display());
    }
    verify_bundle_symlinks_contained(dir)?;
    if !has_wine_binary(dir) {
        bail!("{} has no Wine binary", dir.display());
    }
    verify_renderer_dll_architectures(dir)?;
    Ok(())
}

/// Every `.dll` under `renderers/<name>/x86_64-windows` must be an x86-64 PE,
/// every one under `renderers/<name>/i386-windows` an i386 PE, and every one
/// directly in `renderers/<name>/` an x86-64 PE: those flat copies are the x64
/// set, and renderer placement uses them as the `x86_64-windows` source when a
/// renderer has no arch subdirectory.
///
/// `wine/runtime.json` lists only the `wine/` tree, so nothing hashes
/// `renderers/`. This is a structural check and no substitute: a file of the
/// same architecture passes it. It catches 32-bit DLLs written over the x64
/// ones through a prefix's symlinks; such a bundle is refused.
pub fn verify_renderer_dll_architectures(dir: &Path) -> Result<()> {
    let renderers = dir.join("renderers");
    let Ok(entries) = fs::read_dir(&renderers) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        if !is_real_dir(&entry.path()) {
            continue;
        }
        for (arch_sub, machine) in [
            ("x86_64-windows", crate::container::PE_MACHINE_AMD64),
            ("i386-windows", crate::container::PE_MACHINE_I386),
            ("", crate::container::PE_MACHINE_AMD64),
        ] {
            let arch_dir = entry.path().join(arch_sub);
            let arch_sub = if arch_sub.is_empty() {
                "the renderer's flat (x64) root"
            } else {
                arch_sub
            };
            let Ok(files) = fs::read_dir(&arch_dir) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                let is_dll = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("dll"));
                if !is_dll || !path.is_file() {
                    continue;
                }
                let actual = crate::container::read_pe_machine(&path);
                if actual != Some(machine) {
                    bail!(
                        "renderer DLL {} is {} but sits in {arch_sub} (expected PE machine 0x{machine:04x}); the runtime's renderers are corrupt — reinstall the runtime",
                        path.display(),
                        actual.map_or_else(
                            || "not a PE image".to_string(),
                            |m| format!("PE machine 0x{m:04x}")
                        ),
                    );
                }
            }
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct ManifestArtifacts {
    #[serde(default)]
    artifacts: Vec<ManifestArtifact>,
}

#[derive(Debug, Deserialize)]
struct ManifestArtifact {
    filename: String,
    sha256: String,
}

/// The file list inside the downloaded Wine artifact.
const RUNTIME_JSON_IN_ARTIFACT: &str = "wine/runtime.json";

/// `wine/runtime.json` must be the one shipped in the verified download the
/// bundle was installed from, while that download is still in the bundle.
///
/// Every other check here trusts `wine/runtime.json`, so a file swapped into
/// the tree would pass once its new hash is written into that list. A published
/// revision is immutable: its file list is the one in the artifact whose sha256
/// the manifest names, and anything else is refused. A bundle with no such
/// artifact beside it (a local build activated in place) has nothing to compare
/// with and is judged by its own list.
fn check_runtime_json_matches_download(
    dir: &Path,
    installed: &[u8],
    verified_file_list: Option<&[u8]>,
) -> Result<()> {
    // Prepare already authenticated this list against the manifest's archive
    // hash in the current process. Manual activation still checks the archive.
    if let Some(verified) = verified_file_list {
        if verified != installed {
            bail!(
                "{}/wine/runtime.json is not the file list shipped in the verified runtime archive",
                dir.display()
            );
        }
        return Ok(());
    }
    let manifest_path = dir.join("runtime-manifest.json");
    let manifest: ManifestArtifacts = serde_json::from_str(
        &fs::read_to_string(&manifest_path)
            .with_context(|| format!("missing {}", manifest_path.display()))?,
    )
    .with_context(|| format!("unreadable {}", manifest_path.display()))?;
    for artifact in &manifest.artifacts {
        if !artifact.filename.ends_with(".tar.zst")
            || Path::new(&artifact.filename).components().count() != 1
        {
            continue;
        }
        let path = dir.join(&artifact.filename);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_file() => {}
            _ => continue,
        }
        if !sha256_file(&path)?.eq_ignore_ascii_case(&artifact.sha256) {
            continue;
        }
        let Some(shipped) = read_tar_zst_entry(&path, RUNTIME_JSON_IN_ARTIFACT)? else {
            continue;
        };
        if shipped != installed {
            bail!(
                "{}/wine/runtime.json is not the file list shipped in {} — files in this runtime were replaced after it was installed. Reinstall it with `exevery-core runtime prepare`",
                dir.display(),
                artifact.filename
            );
        }
        return Ok(());
    }
    Ok(())
}

fn tar_text(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

fn tar_size(field: &[u8]) -> Result<u64> {
    if field[0] & 0x80 != 0 {
        // GNU base-256: big-endian, high bit of the first byte is the marker.
        let mut value = u64::from(field[0] & 0x7f);
        for &b in &field[1..] {
            value = value
                .checked_mul(256)
                .and_then(|v| v.checked_add(u64::from(b)))
                .context("tar entry size overflows")?;
        }
        return Ok(value);
    }
    let text = tar_text(field);
    let text = text.trim_matches(|c: char| c == ' ' || c == '\0');
    if text.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(text, 8).with_context(|| format!("bad tar entry size {text:?}"))
}

/// Fills `buf`, or returns false at a clean end of stream.
fn read_tar_block(reader: &mut impl Read, buf: &mut [u8]) -> Result<bool> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = reader.read(&mut buf[filled..])?;
        if n == 0 {
            if filled == 0 {
                return Ok(false);
            }
            bail!("truncated tar archive");
        }
        filled += n;
    }
    Ok(true)
}

/// The contents of one regular file in a `.tar.zst`, read by streaming; no
/// tar crate is needed for a single lookup and nothing is written to disk.
fn read_tar_zst_entry(archive: &Path, wanted: &str) -> Result<Option<Vec<u8>>> {
    let file = fs::File::open(archive).with_context(|| format!("open {}", archive.display()))?;
    read_tar_zst_entry_from(file, archive, wanted)
}

pub(crate) fn read_archived_runtime_file_list(
    file: &fs::File,
    archive: &Path,
) -> Result<Option<Vec<u8>>> {
    read_tar_zst_entry_from(file, archive, RUNTIME_JSON_IN_ARTIFACT)
}

fn read_tar_zst_entry_from(
    file: impl Read,
    archive: &Path,
    wanted: &str,
) -> Result<Option<Vec<u8>>> {
    const MAX_ENTRY: u64 = 64 * 1024 * 1024;
    let mut reader = zstd::stream::read::Decoder::new(file)
        .with_context(|| format!("zstd {}", archive.display()))?;
    let mut header = [0u8; 512];
    let mut next_name: Option<String> = None;
    loop {
        if !read_tar_block(&mut reader, &mut header)? || header.iter().all(|&b| b == 0) {
            return Ok(None);
        }
        let size = tar_size(&header[124..136])?;
        let padded = size.div_ceil(512) * 512;
        let typeflag = header[156];
        if matches!(typeflag, b'L' | b'x') {
            if size > MAX_ENTRY {
                bail!("oversized tar metadata entry in {}", archive.display());
            }
            let mut body = vec![0u8; padded as usize];
            if !read_tar_block(&mut reader, &mut body)? {
                bail!("truncated tar archive {}", archive.display());
            }
            let body = &body[..size as usize];
            if typeflag == b'L' {
                next_name = Some(tar_text(body));
            } else {
                for record in String::from_utf8_lossy(body).split('\n') {
                    if let Some((_, kv)) = record.split_once(' ')
                        && let Some(path) = kv.strip_prefix("path=")
                    {
                        next_name = Some(path.to_string());
                    }
                }
            }
            continue;
        }
        let name = next_name.take().unwrap_or_else(|| {
            let name = tar_text(&header[0..100]);
            let prefix = if &header[257..262] == b"ustar" {
                tar_text(&header[345..500])
            } else {
                String::new()
            };
            if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            }
        });
        if name.trim_start_matches("./") == wanted && matches!(typeflag, b'0' | 0) {
            if size > MAX_ENTRY {
                bail!("{wanted} in {} is implausibly large", archive.display());
            }
            let mut body = vec![0u8; padded as usize];
            if !read_tar_block(&mut reader, &mut body)? {
                bail!("truncated tar archive {}", archive.display());
            }
            body.truncate(size as usize);
            return Ok(Some(body));
        }
        let skipped = std::io::copy(&mut (&mut reader).take(padded), &mut std::io::sink())?;
        if skipped != padded {
            bail!("truncated tar archive {}", archive.display());
        }
    }
}

fn verify_bundle_contents_for(
    line: &RuntimeLine,
    dir: &Path,
    revision: &str,
    verified_file_list: Option<&[u8]>,
    progress: &mut impl FnMut(u64, u64),
) -> Result<ActivationStamp> {
    check_bundle_identity_for(line, dir, revision)?;
    let file_list_path = dir.join("wine/runtime.json");
    let installed_file_list = read_runtime_json_bytes(&file_list_path)?;
    check_runtime_json_matches_download(dir, &installed_file_list, verified_file_list)?;
    let runtime_json: RuntimeJson = serde_json::from_slice(&installed_file_list)
        .with_context(|| format!("unreadable {}", file_list_path.display()))?;
    let total_bytes = runtime_json.files.values().try_fold(0_u64, |total, file| {
        total
            .checked_add(file.size)
            .context("runtime file sizes overflow")
    })?;
    progress(0, total_bytes);
    let wine_dir = dir.join("wine");
    let canon_wine_dir = fs::canonicalize(&wine_dir)
        .with_context(|| format!("canonicalize {}", wine_dir.display()))?;
    let mut bytes_verified = 0u64;
    let mut files = std::collections::BTreeMap::new();
    for (rel, expected) in &runtime_json.files {
        if Path::new(rel)
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            bail!("wine/runtime.json lists an unsafe path {rel:?}");
        }
        let path = wine_dir.join(rel);
        let meta = fs::symlink_metadata(&path)
            .with_context(|| format!("listed file missing: wine/{rel}"))?;
        if !meta.file_type().is_file() {
            bail!("listed file is not a regular file: wine/{rel}");
        }
        let canon_path =
            fs::canonicalize(&path).with_context(|| format!("canonicalize wine/{rel}"))?;
        if !canon_path.starts_with(&canon_wine_dir) {
            bail!("listed file escapes wine tree: wine/{rel}");
        }
        if meta.len() != expected.size {
            bail!(
                "size mismatch for wine/{rel}: {} != {}",
                meta.len(),
                expected.size
            );
        }
        let actual = sha256_file(&path)?;
        if !actual.eq_ignore_ascii_case(&expected.sha256) {
            bail!("sha256 mismatch for wine/{rel}");
        }
        bytes_verified += meta.len();
        progress(bytes_verified, total_bytes);
        files.insert(rel.clone(), file_stat(&meta));
    }
    Ok(ActivationStamp {
        schema_version: 1,
        runtime_id: line.id.to_string(),
        revision: revision.to_string(),
        runtime_json_sha256: format!("{:x}", Sha256::digest(&installed_file_list)),
        files_verified: runtime_json.files.len(),
        bytes_verified,
        files,
    })
}

/// Whether `EXEVERY_DEV_UNVERIFIED_RUNTIME=1` is set, for trying a locally
/// modified runtime during development. [`check_activated_bundle_for`] then
/// still checks the bundle's identity but skips the stamp and the contents, and
/// prints a warning. Nothing in the app, a profile or a runtime sets it.
pub(crate) fn dev_unverified_runtime_allowed() -> bool {
    std::env::var("EXEVERY_DEV_UNVERIFIED_RUNTIME").as_deref() == Ok("1")
}

/// [`check_activated_bundle_for`], once per process for a bundle that passed.
///
/// One launch asks for the runtime in several places, and each check stats
/// every file of the bundle, about a second apiece. A bundle changed after the
/// check is caught by the next process, which is every launch. A failure is
/// never remembered.
pub fn check_activated_bundle_once_for(
    line: &RuntimeLine,
    dir: &Path,
    revision: &str,
) -> Result<()> {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static PASSED: OnceLock<Mutex<HashSet<(PathBuf, String)>>> = OnceLock::new();
    // Unit tests change a bundle and check it again in one process.
    if cfg!(test) {
        return check_activated_bundle_for(line, dir, revision);
    }
    // `current` and the revision's own directory are one bundle.
    let key = (
        fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()),
        revision.to_string(),
    );
    let passed = PASSED.get_or_init(|| Mutex::new(HashSet::new()));
    if passed.lock().is_ok_and(|set| set.contains(&key)) {
        return Ok(());
    }
    check_activated_bundle_for(line, dir, revision)?;
    if let Ok(mut set) = passed.lock() {
        set.insert(key);
    }
    Ok(())
}

pub fn check_activated_bundle_for(line: &RuntimeLine, dir: &Path, revision: &str) -> Result<()> {
    check_bundle_identity_for(line, dir, revision)?;
    if dev_unverified_runtime_allowed() {
        eprintln!(
            "EXEVERY WARNING: EXEVERY_DEV_UNVERIFIED_RUNTIME=1: {} is used without verification.\n\
             EXEVERY WARNING: Changed or damaged files are not detected. Unset the variable to\n\
             EXEVERY WARNING: verify the runtime again.",
            dir.display(),
        );
        return Ok(());
    }
    let stamp_path = dir.join(ACTIVATION_STAMP);
    let stamp_meta = fs::symlink_metadata(&stamp_path).with_context(|| {
        format!(
            "{} has not been verified and activated (no {ACTIVATION_STAMP})",
            dir.display()
        )
    })?;
    if !stamp_meta.file_type().is_file() {
        bail!("{} is not a regular file", stamp_path.display());
    }
    let stamp: ActivationStamp =
        serde_json::from_str(&fs::read_to_string(&stamp_path).with_context(|| {
            format!(
                "{} has not been verified and activated (no {ACTIVATION_STAMP})",
                dir.display()
            )
        })?)
        .with_context(|| format!("unreadable {}", stamp_path.display()))?;
    if stamp.runtime_id != line.id || stamp.revision != revision {
        bail!(
            "{} names a different runtime revision",
            stamp_path.display()
        );
    }
    if stamp.runtime_json_sha256 != sha256_file(&dir.join("wine/runtime.json"))? {
        bail!(
            "{}/wine/runtime.json changed since activation; re-verify",
            dir.display()
        );
    }
    let runtime_json = read_runtime_json(dir)?;
    if stamp.files_verified != runtime_json.files.len() {
        bail!(
            "{} files_verified ({}) does not match wine/runtime.json ({}); re-verify",
            stamp_path.display(),
            stamp.files_verified,
            runtime_json.files.len()
        );
    }
    let wine_dir = dir.join("wine");
    let canon_wine_dir = fs::canonicalize(&wine_dir)
        .with_context(|| format!("canonicalize {}", wine_dir.display()))?;
    let mut total_bytes = 0u64;
    for (rel, expected) in &runtime_json.files {
        if Path::new(rel)
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            bail!("wine/runtime.json lists an unsafe path {rel:?}");
        }
        let path = wine_dir.join(rel);
        let meta = fs::symlink_metadata(&path)
            .with_context(|| format!("listed file missing after activation: wine/{rel}"))?;
        if !meta.file_type().is_file() {
            bail!("listed file is not a regular file: wine/{rel}");
        }
        let canon_path =
            fs::canonicalize(&path).with_context(|| format!("canonicalize wine/{rel}"))?;
        if !canon_path.starts_with(&canon_wine_dir) {
            bail!("listed file escapes wine tree: wine/{rel}");
        }
        if meta.len() != expected.size {
            bail!(
                "size drift after activation for wine/{rel}: {} != {}",
                meta.len(),
                expected.size
            );
        }
        let cur_stat = file_stat(&meta);
        if stamp.files.get(rel) != Some(&cur_stat) || expected.size <= 65_536 {
            let actual = sha256_file(&path)?;
            if !actual.eq_ignore_ascii_case(&expected.sha256) {
                bail!("content drift after activation for wine/{rel}: sha256 mismatch");
            }
        }
        total_bytes += meta.len();
    }
    if stamp.bytes_verified != total_bytes {
        bail!(
            "{} bytes_verified ({}) does not match listed files ({total_bytes}); re-verify",
            stamp_path.display(),
            stamp.bytes_verified
        );
    }
    Ok(())
}

/// The verified bundle of `line` under `<root>/<line.id>/<line.revision>`.
pub fn select_line_in_base(line: &RuntimeLine, base: &Path) -> Result<PathBuf> {
    let dir = base.join(line.revision);
    check_activated_bundle_once_for(line, &dir, line.revision)?;
    Ok(dir)
}

/// What [`activate_line_revision`] did.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ActivationReport {
    pub runtime_id: String,
    pub revision: String,
    pub runtime_dir: String,
    pub files_verified: usize,
    pub bytes_verified: u64,
    /// What `current` pointed at before, if anything.
    pub previous_current: Option<String>,
    pub current_switched: bool,
}

/// Verifies `revision` of `line` and points `current` at it; with `check_only`,
/// only verifies. `base` is `<runtimes>/<line.id>`.
pub fn activate_line_revision(
    line: &RuntimeLine,
    base: &Path,
    revision: &str,
    check_only: bool,
) -> Result<ActivationReport> {
    activate_line_revision_reporting(line, base, revision, check_only, None, |_, _| {})
}

pub(crate) fn activate_line_revision_reporting(
    line: &RuntimeLine,
    base: &Path,
    revision: &str,
    check_only: bool,
    verified_file_list: Option<&[u8]>,
    mut progress: impl FnMut(u64, u64),
) -> Result<ActivationReport> {
    let current_revision = line.revision;
    if revision != current_revision {
        if line.knows(revision) {
            bail!(
                "{revision} is an older revision and cannot be activated; only {current_revision} runs"
            );
        }
        bail!("unknown revision {revision:?}; only {current_revision} can be activated");
    }
    let dir = base.join(revision);
    let current = base.join(CURRENT_LINK);
    let previous_current = match fs::symlink_metadata(&current) {
        Ok(m) if m.file_type().is_symlink() => {
            Some(fs::read_link(&current)?.to_string_lossy().into_owned())
        }
        Ok(_) => bail!(
            "{} is not a symlink; refusing to replace it",
            current.display()
        ),
        Err(_) => None,
    };
    let stamp =
        verify_bundle_contents_for(line, &dir, revision, verified_file_list, &mut progress)?;
    let mut report = ActivationReport {
        runtime_id: line.id.to_string(),
        revision: revision.to_string(),
        runtime_dir: dir.to_string_lossy().into_owned(),
        files_verified: stamp.files_verified,
        bytes_verified: stamp.bytes_verified,
        previous_current,
        current_switched: false,
    };
    if check_only {
        return Ok(report);
    }

    let stamp_path = dir.join(ACTIVATION_STAMP);
    let stamp_tmp = dir.join(format!("{ACTIVATION_STAMP}.tmp"));
    fs::write(&stamp_tmp, serde_json::to_vec_pretty(&stamp)?)
        .with_context(|| format!("write {}", stamp_tmp.display()))?;
    fs::rename(&stamp_tmp, &stamp_path)
        .with_context(|| format!("install {}", stamp_path.display()))?;

    if report.previous_current.as_deref() == Some(revision) {
        return Ok(report);
    }
    let tmp_link = base.join(CURRENT_SWITCH_TMP);
    let _ = fs::remove_file(&tmp_link);
    #[cfg(unix)]
    std::os::unix::fs::symlink(revision, &tmp_link)
        .with_context(|| format!("create {}", tmp_link.display()))?;
    if let Err(err) = fs::rename(&tmp_link, &current) {
        let _ = fs::remove_file(&tmp_link);
        return Err(err).with_context(|| format!("switch {}", current.display()));
    }
    report.current_switched = true;
    Ok(report)
}

#[derive(Debug, Serialize, Deserialize)]
struct PrefixRuntimeRecord {
    schema_version: u32,
    runtime_id: String,
    revision: String,
}

/// Leading token of the error [`check_prefix_architecture_compatible`] returns.
pub const PREFIX_ARCH_INCOMPATIBLE: &str = "prefix_architecture_incompatible";

/// Refuses a 32-bit (`win32`) Wine prefix. Reads only.
///
/// The host-metal runtime boots every prefix with its 64-bit WoW64 loader.
/// A `win32` prefix keeps i386 DLLs in `system32`, which that loader maps as
/// 64-bit and fails with `c000007b`; nothing healing does to the prefix's
/// files changes that, and disabling Wine's update stamp only hides it. The
/// prefix is refused before any heal or migration touches it, and it is not
/// converted: its hives and `drive_c` stay as they are.
///
/// Either signal is enough: `#arch=win32` in `system.reg`, or a PE32
/// `system32/kernel32.dll`. A new prefix (neither present) and a win64/WoW64
/// prefix pass.
pub fn check_prefix_architecture_compatible(prefix_dir: &Path) -> Result<()> {
    use crate::container::PrefixArch;
    let (tagged, kernel32) = crate::container::prefix_arch_signals(prefix_dir);
    let mut evidence = Vec::new();
    if tagged == Some(PrefixArch::Win32) {
        evidence.push("system.reg declares #arch=win32");
    }
    if kernel32 == Some(PrefixArch::Win32) {
        evidence.push("drive_c/windows/system32/kernel32.dll is a 32-bit (PE32 i386) image");
    }
    if !evidence.is_empty() {
        bail!(
            "{PREFIX_ARCH_INCOMPATIBLE}: prefix {} is a 32-bit Wine prefix ({}); the host-metal runtime runs only 64-bit (WoW64) prefixes. The prefix was not modified; reinstall the app into a new prefix.",
            prefix_dir.display(),
            evidence.join("; ")
        );
    }
    Ok(())
}

/// Records that a prefix belongs to `line`. A new prefix gets a record, a
/// prefix already recorded on this line passes, and anything else (a record of
/// another runtime, a Windows tree without a record, a malformed record) is
/// refused untouched. Prefixes are not portable between engines: an ARM64
/// prefix holds aarch64 system DLLs.
pub fn record_prefix_runtime_for(line: &RuntimeLine, prefix_dir: &Path) -> Result<bool> {
    match read_prefix_record(prefix_dir) {
        Ok(Some(record)) if record.runtime_id == line.id && line.knows(record.revision.trim()) => {
            Ok(false)
        }
        Ok(Some(record)) => bail!(
            "prefix {} belongs to runtime {} {}, not {}; it was not modified",
            prefix_dir.display(),
            record.runtime_id,
            record.revision,
            line.id
        ),
        Ok(None) if !prefix_has_windows_tree(prefix_dir) => {
            write_prefix_record_for(line, prefix_dir)?;
            Ok(true)
        }
        Ok(None) => bail!(
            "prefix {} already holds a Windows tree with no {} record; refusing to adopt it",
            prefix_dir.display(),
            line.id
        ),
        Err(why) => bail!(
            "prefix {} has a malformed runtime association record ({why})",
            prefix_dir.display()
        ),
    }
}

/// Whether a prefix already holds a Windows tree (or registry hives), so it
/// is not a fresh prefix free to take a record.
fn prefix_has_windows_tree(prefix_dir: &Path) -> bool {
    [
        "drive_c/windows",
        "drive_c",
        "dosdevices",
        "system.reg",
        "user.reg",
        "userdef.reg",
        ".update-timestamp",
    ]
    .iter()
    .any(|marker| fs::symlink_metadata(prefix_dir.join(marker)).is_ok())
}

/// The runtime id and revision a prefix's record names, if it has a
/// readable record.
pub fn prefix_runtime_record(prefix_dir: &Path) -> Option<(String, String)> {
    read_prefix_record(prefix_dir)
        .ok()
        .flatten()
        .map(|r| (r.runtime_id, r.revision))
}

fn read_prefix_record(
    prefix_dir: &Path,
) -> std::result::Result<Option<PrefixRuntimeRecord>, String> {
    let record_path = prefix_dir.join(PREFIX_RUNTIME_RECORD);
    let Ok(meta) = fs::symlink_metadata(&record_path) else {
        return Ok(None);
    };
    if !meta.file_type().is_file() {
        return Err(format!("{} is not a regular file", record_path.display()));
    }
    let text = fs::read_to_string(&record_path)
        .map_err(|_| format!("cannot read {}", record_path.display()))?;
    let record: PrefixRuntimeRecord = serde_json::from_str(&text)
        .map_err(|_| format!("invalid JSON in {}", record_path.display()))?;
    if record.schema_version != 1 {
        return Err(format!(
            "{} declares unsupported schema_version={}",
            record_path.display(),
            record.schema_version
        ));
    }
    Ok(Some(record))
}

fn write_prefix_record_for(line: &RuntimeLine, prefix_dir: &Path) -> Result<()> {
    fs::create_dir_all(prefix_dir)?;
    let record = PrefixRuntimeRecord {
        schema_version: 1,
        runtime_id: line.id.to_string(),
        revision: line.revision.to_string(),
    };
    fs::write(
        prefix_dir.join(PREFIX_RUNTIME_RECORD),
        serde_json::to_vec_pretty(&record)?,
    )?;
    Ok(())
}
