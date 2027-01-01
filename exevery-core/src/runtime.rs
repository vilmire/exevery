use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{edition, host_metal_policy};

struct RuntimeProgressReader<R> {
    source: R,
    phase: &'static str,
    total: u64,
    read: u64,
    last_report: Instant,
}

impl<R> RuntimeProgressReader<R> {
    fn new(source: R, phase: &'static str, total: u64) -> Self {
        report_runtime_bytes(phase, 0, total);
        Self {
            source,
            phase,
            total,
            read: 0,
            last_report: Instant::now(),
        }
    }
}

impl<R: Read> Read for RuntimeProgressReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = self.source.read(buffer)?;
        if count > 0 {
            self.read += count as u64;
            if self.read == self.total || self.last_report.elapsed() >= Duration::from_millis(250) {
                report_runtime_bytes(self.phase, self.read, self.total);
                self.last_report = Instant::now();
            }
        }
        Ok(count)
    }
}

pub(crate) fn report_runtime_bytes(phase: &str, completed: u64, total: u64) {
    if total > 0 {
        eprintln!(
            "EXEVERY_RUNTIME_PROGRESS {phase} {} {total}",
            completed.min(total)
        );
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalStubBackend {
    pub name: String,
}

impl Default for LocalStubBackend {
    fn default() -> Self {
        Self {
            name: "local-stub".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeManifest {
    pub schema_version: u32,
    pub id: String,
    pub revision: String,
    pub backend: String,
    pub guest: RuntimeGuest,
    pub wine: RuntimeWine,
    pub translation: RuntimeTranslation,
    /// Where this runtime's artifacts can be downloaded from, as a root: each
    /// artifact is fetched from `<root>/<id>/<revision>/<filename>`, the shape
    /// the local cache uses. With no revision in it, the field stays the same
    /// from one revision to the next. `--source-dir`/`--source-url-base`
    /// override it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_base_url: Option<String>,
    #[serde(default)]
    pub artifacts: Vec<RuntimeArtifact>,
    #[serde(default)]
    pub graphics: Option<RuntimeGraphics>,
    #[serde(default)]
    pub markers: Vec<String>,
    #[serde(default)]
    pub workarounds: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeGuest {
    pub os: String,
    pub instance_root: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeWine {
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeTranslation {
    pub engine: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeArtifact {
    pub role: String,
    pub filename: String,
    pub size_bytes: u64,
    pub sha256: String,
    /// Optional compressed transport for this artifact: `prepare` downloads the
    /// .zst file instead and decompresses it. The cached file is the
    /// uncompressed one either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compressed_filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compressed_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compressed_size_bytes: Option<u64>,
    /// True when the runtime writes into this artifact after install, so its
    /// content stops matching `sha256`. The hash then describes the pristine
    /// download only and is checked once, at prepare time.
    ///
    /// Immutable artifacts (the default) are hashed again whenever their mtime
    /// drifts from the verification stamp.
    #[serde(default)]
    pub mutable: bool,
}

/// Outcome of re-checking a cached artifact whose mtime no longer matches its
/// verification stamp.
enum ArtifactDriftCheck {
    /// Content re-hashed and still matches the manifest.
    ContentVerified,
    /// Content re-hashed and no longer matches the manifest.
    ContentMismatch { actual_sha256: String },
    /// Artifact is declared mutable, so drift is expected and re-hashing it
    /// would prove nothing.
    MutableByDesign,
}

/// Decide what an mtime drift means for `artifact`.
///
/// A verification stamp is written from manifest fields, so it proves only that
/// the artifact was hashed once. The file's mtime is what can tell that the
/// bytes changed since, so when it drifts, an immutable artifact is hashed
/// again.
fn check_runtime_artifact_drift(
    artifact: &RuntimeArtifact,
    path: &Path,
) -> Result<ArtifactDriftCheck> {
    if artifact.mutable {
        return Ok(ArtifactDriftCheck::MutableByDesign);
    }
    let actual_sha256 = sha256_file(path)?;
    if actual_sha256 == artifact.sha256.to_ascii_lowercase() {
        Ok(ArtifactDriftCheck::ContentVerified)
    } else {
        Ok(ArtifactDriftCheck::ContentMismatch { actual_sha256 })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RuntimeArtifactVerifiedStamp {
    schema_version: u32,
    role: String,
    filename: String,
    size_bytes: u64,
    sha256: String,
    modified_unix_millis: u64,
    verified_at_unix_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RuntimeCacheArtifactResult {
    role: String,
    filename: String,
    path: String,
    state: String,
    expected_size_bytes: u64,
    expected_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    size_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    partial_size_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    modified_unix_millis: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stamp_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stamp_modified_unix_millis: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RuntimeCacheStatusResult {
    status: String,
    manifest_id: String,
    revision: String,
    cache_dir: String,
    artifacts: Vec<RuntimeCacheArtifactResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resolved: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RuntimeCachePruneRemoval {
    revision: String,
    path: String,
    size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RuntimeCachePruneResult {
    manifest_id: String,
    kept_revision: String,
    cache_dir: String,
    dry_run: bool,
    removed: Vec<RuntimeCachePruneRemoval>,
}

#[derive(Debug, Clone)]
struct RuntimePrepareRequest {
    manifest_path: PathBuf,
    cache_dir: PathBuf,
    source_dir: Option<PathBuf>,
    source_url_base: Option<String>,
    signed_urls: Option<BTreeMap<String, String>>,
    force: bool,
}

/// Default safety buffer (256 MiB) added on top of expected download and
/// decompression sizes when checking filesystem free space via `statvfs`.
pub const DEFAULT_RUNTIME_DISK_SAFETY_BUFFER_BYTES: u64 = 256 * 1024 * 1024;

/// Context passed to a [`RuntimeUrlResolver`] when resolving the download URL
/// for a runtime artifact.
///
/// `attempt` and `resume_from_bytes` let a resolver with short-lived signed
/// URLs give a fresh one when an earlier URL expired mid-transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactResolveContext {
    pub manifest_id: String,
    pub revision: String,
    pub role: String,
    pub filename: String,
    pub is_compressed: bool,
    pub attempt: u32,
    pub resume_from_bytes: u64,
}

/// Abstraction for resolving runtime artifact download URLs.
///
/// The local cache file path is always strictly `<cache_dir>/<id>/<revision>/<filename>`
/// regardless of query strings or presigned parameters on the resolved URL.
pub trait RuntimeUrlResolver {
    fn resolve_artifact_url(&self, ctx: &ArtifactResolveContext) -> Result<String>;
}

impl<F> RuntimeUrlResolver for F
where
    F: Fn(&ArtifactResolveContext) -> Result<String>,
{
    fn resolve_artifact_url(&self, ctx: &ArtifactResolveContext) -> Result<String> {
        self(ctx)
    }
}

/// Configurable download source for runtime artifacts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtifactDownloadSource {
    /// Local filesystem directory containing artifact files.
    LocalDirectory(PathBuf),
    /// Fixed base URL (`<base>/<filename>`), the default behavior used by
    /// `manifest.artifact_base_url` and `--source-url-base`.
    StaticBaseUrl(String),
    /// Per-artifact presigned URLs (keyed by artifact filename or role), with
    /// an optional static base URL fallback.
    SignedUrlMap {
        urls: BTreeMap<String, String>,
        fallback_base_url: Option<String>,
    },
}

impl RuntimeUrlResolver for ArtifactDownloadSource {
    fn resolve_artifact_url(&self, ctx: &ArtifactResolveContext) -> Result<String> {
        match self {
            ArtifactDownloadSource::LocalDirectory(dir) => {
                Ok(format!("file://{}", dir.join(&ctx.filename).display()))
            }
            ArtifactDownloadSource::StaticBaseUrl(base) => {
                Ok(join_runtime_artifact_url(base, &ctx.filename))
            }
            ArtifactDownloadSource::SignedUrlMap {
                urls,
                fallback_base_url,
            } => {
                if let Some(attempt_url) =
                    urls.get(&format!("{}#attempt={}", ctx.filename, ctx.attempt))
                {
                    return Ok(attempt_url.clone());
                }
                if let Some(url) = urls.get(&ctx.filename).or_else(|| urls.get(&ctx.role)) {
                    return Ok(url.clone());
                }
                if let Some(base) = fallback_base_url.as_deref() {
                    return Ok(join_runtime_artifact_url(base, &ctx.filename));
                }
                bail!(
                    "no signed URL or fallback base URL configured for runtime artifact {} ({})",
                    ctx.role,
                    ctx.filename
                )
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeGraphics {
    pub strategy: String,
    pub display: String,
    #[serde(default)]
    pub smoke_timeout_seconds: Option<u32>,
}

pub fn cmd_cache_status(manifest_path: &Path, cache_dir: &Path) -> Result<()> {
    let result = runtime_cache_status(manifest_path, cache_dir)?;
    write_json(&serde_json::to_value(result)?)
}

pub fn cmd_cache_prune(manifest_path: &Path, cache_dir: &Path, dry_run: bool) -> Result<()> {
    let result = prune_runtime_cache(manifest_path, cache_dir, dry_run)?;
    write_json(&serde_json::to_value(result)?)
}

pub fn cmd_prepare(
    manifest_path: &Path,
    cache_dir: &Path,
    source_dir: Option<&Path>,
    source_url_base: Option<&str>,
    force: bool,
) -> Result<()> {
    let signed_urls = load_signed_url_map_from_env()?;
    let result = prepare_runtime_artifacts(RuntimePrepareRequest {
        manifest_path: manifest_path.to_path_buf(),
        cache_dir: cache_dir.to_path_buf(),
        source_dir: source_dir.map(Path::to_path_buf),
        source_url_base: source_url_base.map(str::to_string),
        signed_urls,
        force,
    })?;
    write_json(&serde_json::to_value(result)?)
}

/// A file an install downloads, which the user can also fetch and hand over.
#[derive(Debug, Serialize)]
pub struct NeededFile {
    pub component: &'static str,
    pub name: String,
    pub url: String,
    pub size_bytes: u64,
    #[serde(skip)]
    pub sha256: String,
    pub ready: bool,
    #[serde(skip)]
    pub place: PathBuf,
}

/// What installing the runtime and Microsoft .NET still needs, after taking
/// `add` when it is one of them: known by its sha256, whatever it is called.
/// The file is copied; the user's stays where it is.
pub fn cmd_files(
    manifest_path: &Path,
    cache_dir: &Path,
    data_dir: &Path,
    add: Option<&Path>,
) -> Result<()> {
    let list = || -> Result<Vec<NeededFile>> {
        let manifest = load_manifest(manifest_path)?;
        let dir = cache_dir.join(&manifest.id).join(&manifest.revision);
        let mut files = Vec::new();
        let base = manifest.artifact_base_url.as_deref();
        for artifact in &manifest.artifacts {
            let Some(base) = base else { continue };
            if !is_supported_runtime_artifact_role(&artifact.role) {
                continue;
            }
            let place = dir.join(format!("{}.part", artifact.filename));
            let has = |path: &Path| {
                fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == artifact.size_bytes)
            };
            files.push(NeededFile {
                component: "runtime",
                name: artifact.filename.clone(),
                url: format!("{}/{}", base.trim_end_matches('/'), artifact.filename),
                size_bytes: artifact.size_bytes,
                sha256: artifact.sha256.clone(),
                ready: has(&place)
                    || has(&dir.join(&artifact.filename))
                    || has(&dir.join(".exevery-tmp").join(&artifact.filename)),
                place,
            });
        }
        if crate::dotnet::enabled(data_dir) && !crate::dotnet::base_ready(data_dir) {
            files.extend(crate::dotnet::needed_files(data_dir));
        }
        Ok(files)
    };
    if let Some(path) = add {
        // Its size tells most wrong files apart without reading them.
        let size = fs::metadata(path)
            .with_context(|| format!("cannot read {}", path.display()))?
            .len();
        let mut matching: Vec<_> = list()?
            .into_iter()
            .filter(|file| file.size_bytes == size)
            .collect();
        if !matching.is_empty() {
            let hash = crate::redist::sha256_file(path)?;
            matching.retain(|file| file.sha256.eq_ignore_ascii_case(&hash));
        }
        let Some(file) = matching.pop() else {
            bail!("not_a_needed_file: {} is not needed here", path.display());
        };
        if let Some(dir) = file.place.parent() {
            fs::create_dir_all(dir)?;
        }
        let staged = file.place.with_extension("adding");
        fs::copy(path, &staged).with_context(|| format!("failed to copy {}", path.display()))?;
        fs::rename(&staged, &file.place)?;
    }
    write_json(&serde_json::json!({ "files": list()? }))
}

pub fn cmd_host_metal_activate(
    cache_dir: &Path,
    runtime_id: Option<&str>,
    revision: &str,
    check_only: bool,
) -> Result<()> {
    let line = match runtime_id {
        None => host_metal_policy::ARM64_FEX,
        Some(id) => host_metal_policy::RuntimeLine::for_id(id)
            .with_context(|| format!("unknown host-metal runtime id {id:?}"))?,
    };
    let base = cache_dir.join(line.id);
    let report = host_metal_policy::activate_line_revision(&line, &base, revision, check_only)?;
    write_json(&serde_json::to_value(report)?)
}

pub fn cmd_host_metal_select(data_dir: &Path) -> Result<()> {
    let line = host_metal_policy::ARM64_FEX;
    let explicit = host_install_locations_visible()
        && env::var_os(ARM64_FEX_RUNTIME_DIR_ENV).is_some_and(|v| !v.is_empty());
    let value = match select_arm64_fex_runtime(data_dir) {
        Ok(dir) => serde_json::json!({
            "status": "selected",
            "runtime_id": line.id,
            "default_revision": line.revision,
            "runtime_dir": dir,
            "revision": line.revision,
            "explicit": explicit,
        }),
        Err(err) => serde_json::json!({
            "status": "unavailable",
            "runtime_id": line.id,
            "default_revision": line.revision,
            "message": format!("{err:#}"),
        }),
    };
    write_json(&value)
}

fn runtime_cache_status(
    manifest_path: &Path,
    cache_dir: &Path,
) -> Result<RuntimeCacheStatusResult> {
    let manifest = load_manifest(manifest_path)?;
    validate_manifest_for_cache(&manifest)?;
    require_runtime_artifact_roles(&manifest)?;
    Ok(runtime_cache_status_for_manifest(&manifest, cache_dir))
}

/// Copies the runtime manifest into `<cache_dir>/<id>/<revision>/`, where the
/// cached revision is looked up. Copied as it is rather than written from the
/// parsed form, so it stays byte-identical to what was verified against.
fn write_cached_manifest(
    manifest_path: &Path,
    cache_dir: &Path,
    status: &RuntimeCacheStatusResult,
) -> Result<()> {
    let revision_dir = cache_dir.join(&status.manifest_id).join(&status.revision);
    fs::create_dir_all(&revision_dir)
        .with_context(|| format!("failed to create {}", revision_dir.display()))?;
    let dest = revision_dir.join("runtime-manifest.json");
    fs::copy(manifest_path, &dest).with_context(|| {
        format!(
            "failed to copy {} to {}",
            manifest_path.display(),
            dest.display()
        )
    })?;
    Ok(())
}

fn prune_runtime_cache(
    manifest_path: &Path,
    cache_dir: &Path,
    dry_run: bool,
) -> Result<RuntimeCachePruneResult> {
    let manifest = load_manifest(manifest_path)?;
    let id_dir = cache_dir.join(&manifest.id);
    let mut removed = Vec::new();
    if id_dir.is_dir() {
        let running = running_executables();
        let mut revision_dirs: Vec<PathBuf> = fs::read_dir(&id_dir)
            .with_context(|| format!("failed to read runtime cache dir {}", id_dir.display()))?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| !path.is_symlink() && path.is_dir())
            .collect();
        revision_dirs.sort();
        for revision_dir in revision_dirs {
            let revision_name = revision_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string();
            if revision_name == manifest.revision || revision_name == "current" {
                continue;
            }
            // An app opened before an update still runs from its revision, so
            // that one stays until the next prune.
            let real = revision_dir.canonicalize().unwrap_or(revision_dir.clone());
            if running.iter().any(|exe| exe.starts_with(&real)) {
                eprintln!("note: runtime revision {revision_name} is in use and stays");
                continue;
            }
            let size_bytes = directory_size_bytes(&revision_dir).unwrap_or(0);
            if !dry_run {
                fs::remove_dir_all(&revision_dir).with_context(|| {
                    format!(
                        "failed to remove stale runtime cache revision {}",
                        revision_dir.display()
                    )
                })?;
            }
            removed.push(RuntimeCachePruneRemoval {
                revision: revision_name,
                path: revision_dir.to_string_lossy().to_string(),
                size_bytes,
            });
        }
    }
    Ok(RuntimeCachePruneResult {
        manifest_id: manifest.id,
        kept_revision: manifest.revision,
        cache_dir: cache_dir.to_string_lossy().to_string(),
        dry_run,
        removed,
    })
}

fn directory_size_bytes(dir: &Path) -> Result<u64> {
    let mut total = 0u64;
    for entry in fs::read_dir(dir).with_context(|| format!("failed to read {}", dir.display()))? {
        let entry = entry?;
        let metadata = entry.metadata()?;
        if metadata.is_dir() {
            total += directory_size_bytes(&entry.path())?;
        } else {
            total += metadata.len();
        }
    }
    Ok(total)
}

#[cfg(debug_assertions)]
fn load_signed_url_map_from_env() -> Result<Option<BTreeMap<String, String>>> {
    let Some(raw) = env::var_os("EXEVERY_RUNTIME_SIGNED_URLS_JSON")
        .and_then(|v| v.into_string().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    let text = if raw.starts_with('{') {
        raw
    } else {
        fs::read_to_string(&raw).with_context(|| {
            format!("failed to read EXEVERY_RUNTIME_SIGNED_URLS_JSON from {raw}")
        })?
    };
    let map = serde_json::from_str(&text)
        .context("EXEVERY_RUNTIME_SIGNED_URLS_JSON is not a map of file names to addresses")?;
    Ok(Some(map))
}

#[cfg(not(debug_assertions))]
fn load_signed_url_map_from_env() -> Result<Option<BTreeMap<String, String>>> {
    Ok(None)
}

/// A byte count in both GB and MB, for disk-space errors.
pub fn format_disk_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if bytes >= 1024 * 1024 * 1024 {
        format!("{gb:.2} GB ({mb:.0} MB)")
    } else {
        format!("{mb:.1} MB ({gb:.2} GB)")
    }
}

fn find_existing_ancestor(path: &Path) -> PathBuf {
    for ancestor in path.ancestors() {
        if ancestor.exists() {
            return ancestor.to_path_buf();
        }
    }
    PathBuf::from(".")
}

/// Query available non-superuser disk bytes (`f_bavail * f_frsize`) on the
/// filesystem hosting `path` using POSIX `libc::statvfs`.
#[cfg(unix)]
pub fn query_available_disk_bytes(path: &Path) -> Result<u64> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};

    let target = find_existing_ancestor(path);
    let c_path = CString::new(target.as_os_str().as_bytes())
        .with_context(|| format!("invalid filesystem path for statvfs: {}", target.display()))?;
    let mut stat = MaybeUninit::<libc::statvfs>::uninit();
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), stat.as_mut_ptr()) };
    if rc != 0 {
        return Err(std::io::Error::last_os_error()).with_context(|| {
            format!(
                "statvfs failed while checking free disk space for {}",
                target.display()
            )
        });
    }
    let stat = unsafe { stat.assume_init() };
    let block_size = if stat.f_frsize > 0 {
        stat.f_frsize as u128
    } else {
        stat.f_bsize as u128
    };
    let available = (stat.f_bavail as u128).saturating_mul(block_size);
    Ok(u64::try_from(available).unwrap_or(u64::MAX))
}

#[cfg(not(unix))]
pub fn query_available_disk_bytes(_path: &Path) -> Result<u64> {
    Ok(u64::MAX)
}

/// Verify that `available_bytes` on `target_path` is at least `required_bytes`.
/// Emits a structured `insufficient_disk_space` error with required vs available
/// space formatted in GB/MB and the target path.
pub fn verify_sufficient_disk_space(
    target_path: &Path,
    required_bytes: u64,
    available_bytes: u64,
    operation: &str,
) -> Result<()> {
    if available_bytes < required_bytes {
        let deficit = required_bytes.saturating_sub(available_bytes);
        bail!(
            "insufficient_disk_space: Not enough free disk space at {} to {}: required {}, available {} (need {} more free space).",
            target_path.display(),
            operation,
            format_disk_bytes(required_bytes),
            format_disk_bytes(available_bytes),
            format_disk_bytes(deficit)
        );
    }
    Ok(())
}

/// Calculate the required free disk space before downloading a runtime artifact:
/// `remaining_download_bytes + uncompressed_target_bytes (when compressed) + safety_buffer`.
pub fn required_disk_bytes_before_download(
    remaining_download_bytes: u64,
    uncompressed_target_bytes: Option<u64>,
    safety_buffer_bytes: u64,
) -> u64 {
    remaining_download_bytes
        .saturating_add(uncompressed_target_bytes.unwrap_or(0))
        .saturating_add(safety_buffer_bytes)
}

/// Calculate the required free disk space before decompressing a runtime artifact:
/// `uncompressed_size_bytes + safety_buffer`.
pub fn required_disk_bytes_before_decompress(
    uncompressed_size_bytes: u64,
    safety_buffer_bytes: u64,
) -> u64 {
    uncompressed_size_bytes.saturating_add(safety_buffer_bytes)
}

fn ensure_disk_space_before_download(
    target_dir: &Path,
    remaining_download_bytes: u64,
    uncompressed_target_bytes: Option<u64>,
    label: &str,
) -> Result<()> {
    let safety_buffer = DEFAULT_RUNTIME_DISK_SAFETY_BUFFER_BYTES;
    let required = required_disk_bytes_before_download(
        remaining_download_bytes,
        uncompressed_target_bytes,
        safety_buffer,
    );
    let available = query_available_disk_bytes(target_dir)?;
    verify_sufficient_disk_space(
        target_dir,
        required,
        available,
        &format!("download {label}"),
    )
}

fn ensure_disk_space_before_decompress(
    target_dir: &Path,
    uncompressed_size_bytes: u64,
    label: &str,
) -> Result<()> {
    let safety_buffer = DEFAULT_RUNTIME_DISK_SAFETY_BUFFER_BYTES;
    let required = required_disk_bytes_before_decompress(uncompressed_size_bytes, safety_buffer);
    let available = query_available_disk_bytes(target_dir)?;
    verify_sufficient_disk_space(
        target_dir,
        required,
        available,
        &format!("decompress {label}"),
    )
}

fn is_insufficient_disk_space_error(error: &anyhow::Error) -> bool {
    error
        .chain()
        .any(|cause| cause.to_string().contains("insufficient_disk_space"))
}

fn strip_url_query_and_fragment(raw: &str) -> &str {
    let without_fragment = raw.split('#').next().unwrap_or(raw);
    without_fragment
        .split('?')
        .next()
        .unwrap_or(without_fragment)
}

fn build_artifact_download_source(
    request: &RuntimePrepareRequest,
    manifest: &RuntimeManifest,
) -> Result<ArtifactDownloadSource> {
    if request.source_dir.is_some() && request.source_url_base.is_some() {
        bail!("pass at most one of --source-dir or --source-url-base");
    }
    if let Some(dir) = &request.source_dir {
        return Ok(ArtifactDownloadSource::LocalDirectory(dir.clone()));
    }
    let fallback_base_url = request.source_url_base.clone().or_else(|| {
        manifest
            .artifact_base_url
            .as_deref()
            .map(|root| runtime_artifact_source_url_base(root, &manifest.id, &manifest.revision))
    });
    if let Some(urls) = &request.signed_urls {
        if !urls.is_empty() {
            return Ok(ArtifactDownloadSource::SignedUrlMap {
                urls: urls.clone(),
                fallback_base_url,
            });
        }
    }
    if request.source_url_base.is_none() {
        let filenames = manifest
            .artifacts
            .iter()
            .flat_map(|a| std::iter::once(a.filename.clone()).chain(a.compressed_filename.clone()))
            .collect();
        let urls = edition::runtime_artifact_urls(&edition::RuntimeArtifacts {
            runtime_id: &manifest.id,
            revision: &manifest.revision,
            filenames,
            base_url: manifest.artifact_base_url.as_deref(),
        })?;
        if let Some(urls) = urls {
            return Ok(ArtifactDownloadSource::SignedUrlMap {
                urls,
                fallback_base_url,
            });
        }
    }
    if let Some(base) = fallback_base_url {
        return Ok(ArtifactDownloadSource::StaticBaseUrl(base));
    }
    bail!(
        "no artifact source: pass --source-dir or --source-url-base, or give the \
         manifest an artifact_base_url so it can say where its artifacts live"
    )
}

fn finalize_host_metal_runtime_revision(
    manifest: &RuntimeManifest,
    cache_dir: &Path,
    verified_file_list: Option<&[u8]>,
) {
    if manifest.backend != "host-metal-v1" {
        return;
    }
    let runtime_id_dir = cache_dir.join(&manifest.id);
    let manifest_cache_dir = runtime_id_dir.join(&manifest.revision);
    let receipt_path = manifest_cache_dir.join("runtime-receipt.json");
    if !receipt_path.exists() {
        let receipt_json = serde_json::json!({
            "schema_version": 1,
            "runtime_id": manifest.id,
            "revision": manifest.revision,
            "backend": manifest.backend,
            "status": "ready"
        });
        if let Ok(bytes) = serde_json::to_vec_pretty(&receipt_json) {
            let _ = fs::write(&receipt_path, bytes);
        }
    }
    // `current` names the line's running revision only, switched to once
    // every file it lists has been verified; a failed verification leaves
    // `current` where it was.
    if let Some(line) = host_metal_policy::RuntimeLine::for_id(&manifest.id)
        && manifest.revision == line.revision
    {
        eprintln!("EXEVERY_RUNTIME_PROGRESS runtime_activating");
        let mut last_report = Instant::now();
        if let Err(err) = host_metal_policy::activate_line_revision_reporting(
            &line,
            &runtime_id_dir,
            &manifest.revision,
            false,
            verified_file_list,
            |completed, total| {
                if completed == 0
                    || completed == total
                    || last_report.elapsed() >= Duration::from_millis(250)
                {
                    report_runtime_bytes("runtime_activating", completed, total);
                    last_report = Instant::now();
                }
            },
        ) {
            eprintln!(
                "note: {} was prepared but not activated: {err:#}",
                manifest.revision
            );
        }
    }
}

/// Only the running host-metal revision is prepared: no other one runs, so
/// installing it would waste the download.
fn check_host_metal_prepare_policy(manifest: &RuntimeManifest) -> Result<()> {
    if manifest.id == host_metal_policy::FORMER_RUNTIME_ID {
        bail!(
            "{} is a runtime this version no longer has; it runs only {}",
            manifest.id,
            host_metal_policy::ARM64_FEX_RUNTIME_ID
        );
    }
    let Some(line) = host_metal_policy::RuntimeLine::for_id(&manifest.id) else {
        return Ok(());
    };
    if manifest.revision == line.revision {
        return Ok(());
    }
    bail!(
        "{} runtime {} is not prepared: only {} runs",
        line.id,
        manifest.revision,
        line.revision
    )
}

/// One preparation of a runtime line at a time, across processes. The lock goes
/// with the returned file, also when its process is killed.
fn lock_runtime_prepare(runtime_id_dir: &Path) -> Result<fs::File> {
    use std::os::fd::AsRawFd;
    let path = runtime_id_dir.join(".prepare.lock");
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("failed to open {}", path.display()))?;
    loop {
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } == 0 {
            return Ok(file);
        }
        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::Interrupted {
            return Err(error).with_context(|| format!("failed to lock {}", path.display()));
        }
    }
}

/// The executables of every process this user can see.
fn running_executables() -> Vec<PathBuf> {
    let mut pids = vec![0 as libc::pid_t; 16384];
    let bytes = std::mem::size_of_val(pids.as_slice()) as libc::c_int;
    // SAFETY: the buffer is as long as it says.
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    pids.truncate(count.max(0) as usize);
    let mut buffer = vec![0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    pids.into_iter()
        .filter_map(|pid| {
            // SAFETY: as above.
            let length =
                unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
            let path = buffer.get(..usize::try_from(length).ok().filter(|n| *n > 0)?)?;
            Some(PathBuf::from(String::from_utf8_lossy(path).into_owned()))
        })
        .collect()
}

fn prepare_runtime_artifacts(request: RuntimePrepareRequest) -> Result<RuntimeCacheStatusResult> {
    let manifest = load_manifest(&request.manifest_path)?;
    check_host_metal_prepare_policy(&manifest)?;
    validate_manifest_for_cache(&manifest)?;
    require_runtime_artifact_roles(&manifest)?;
    let manifest_cache_dir = runtime_manifest_cache_dir(&manifest, &request.cache_dir);
    fs::create_dir_all(&manifest_cache_dir).with_context(|| {
        format!(
            "failed to create runtime cache dir {}",
            manifest_cache_dir.display()
        )
    })?;
    // Held to the end: the app prepares the runtime by itself when it opens, so
    // a game started meanwhile waits here and then finds it ready, instead of
    // writing the same partial download.
    let _lock = lock_runtime_prepare(&request.cache_dir.join(&manifest.id))?;
    if !request.force {
        let existing = runtime_cache_status_for_manifest(&manifest, &request.cache_dir);
        if existing.status == "ready" {
            if let Err(error) =
                write_cached_manifest(&request.manifest_path, &request.cache_dir, &existing)
            {
                eprintln!(
                    "note: could not cache the runtime manifest beside its artifacts: {error:#}"
                );
            }
            finalize_host_metal_runtime_revision(&manifest, &request.cache_dir, None);
            return Ok(existing);
        }
    }

    let source = build_artifact_download_source(&request, &manifest)?;
    prepare_runtime_artifacts_with_resolver(&request, &manifest, &manifest_cache_dir, &source)
}

fn prepare_runtime_artifacts_with_resolver<R: RuntimeUrlResolver + ?Sized>(
    request: &RuntimePrepareRequest,
    manifest: &RuntimeManifest,
    manifest_cache_dir: &Path,
    resolver: &R,
) -> Result<RuntimeCacheStatusResult> {
    let tmp_dir = manifest_cache_dir.join(".exevery-tmp");
    let mut total_remaining_download_bytes = 0_u64;
    let mut peak_decompress_target_bytes = 0_u64;
    let mut has_pending_artifacts = false;
    let mut verified_file_list = None;

    for artifact in &manifest.artifacts {
        if !is_supported_runtime_artifact_role(&artifact.role) {
            continue;
        }
        let dest = manifest_cache_dir.join(&artifact.filename);
        let state = runtime_cache_artifact_state(artifact, &dest)?;
        if state.state == "ready" {
            continue;
        }
        if state.state == "invalid" && !request.force {
            if state.reason.as_deref() == Some("archive_not_extracted") && dest.exists() {
                continue;
            }
            bail!(
                "runtime cached artifact {} is invalid at {}; use --force to replace invalid cached artifact",
                artifact.role,
                dest.display()
            );
        }
        has_pending_artifacts = true;
        if let Some(comp_size) = artifact.compressed_size_bytes {
            total_remaining_download_bytes =
                total_remaining_download_bytes.saturating_add(comp_size);
            peak_decompress_target_bytes = peak_decompress_target_bytes.max(artifact.size_bytes);
        } else {
            let partial = fs::metadata(tmp_dir.join(&artifact.filename))
                .map(|m| m.len())
                .unwrap_or(0);
            total_remaining_download_bytes = total_remaining_download_bytes
                .saturating_add(artifact.size_bytes.saturating_sub(partial));
        }
    }

    if has_pending_artifacts {
        ensure_disk_space_before_download(
            manifest_cache_dir,
            total_remaining_download_bytes,
            if peak_decompress_target_bytes > 0 {
                Some(peak_decompress_target_bytes)
            } else {
                None
            },
            &format!("runtime {} ({})", manifest.id, manifest.revision),
        )?;
    }

    for artifact in &manifest.artifacts {
        if !is_supported_runtime_artifact_role(&artifact.role) {
            continue;
        }
        let dest = manifest_cache_dir.join(&artifact.filename);
        let state = runtime_cache_artifact_state(artifact, &dest)?;
        let capture_file_list = manifest.id == host_metal_policy::ARM64_FEX_RUNTIME_ID
            && artifact.role == "wine-runtime"
            && artifact.filename.ends_with(".tar.zst");
        if state.state == "ready" {
            continue;
        }
        if state.state == "invalid" && !request.force {
            if state.reason.as_deref() == Some("archive_not_extracted") && dest.exists() {
                eprintln!("EXEVERY_RUNTIME_PROGRESS runtime_verifying");
                let file_list =
                    validate_runtime_artifact_file_full(artifact, &dest, capture_file_list)?;
                if file_list.is_some() {
                    verified_file_list = file_list;
                }
                extract_runtime_archive_artifact(artifact, &dest, manifest_cache_dir)?;
                continue;
            }
            bail!(
                "runtime cached artifact {} is invalid at {}; use --force to replace invalid cached artifact",
                artifact.role,
                dest.display()
            );
        }
        fs::create_dir_all(&tmp_dir).with_context(|| {
            format!(
                "failed to create runtime temp cache dir {}",
                tmp_dir.display()
            )
        })?;
        // Local cache path is strictly `<cache_dir>/<id>/<revision>/<filename>`
        // (and `.exevery-tmp/<filename>` during staging) regardless of any query
        // strings on signed download URLs.
        let tmp = tmp_dir.join(&artifact.filename);
        // Adopt any pre-seeded `<filename>.part` file in `manifest_cache_dir` or `request.cache_dir`
        // into `.exevery-tmp/<filename>` so `curl --continue-at -` resumes via HTTP Range.
        for candidate_part in [
            manifest_cache_dir.join(format!("{}.part", artifact.filename)),
            request
                .cache_dir
                .join(format!("{}.part", artifact.filename)),
        ] {
            if candidate_part.exists() {
                let _ = fs::rename(&candidate_part, &tmp)
                    .or_else(|_| fs::copy(&candidate_part, &tmp).map(|_| ()));
                let _ = fs::remove_file(&candidate_part);
                break;
            }
        }
        let probe_ctx = ArtifactResolveContext {
            manifest_id: manifest.id.clone(),
            revision: manifest.revision.clone(),
            role: artifact.role.clone(),
            filename: artifact.filename.clone(),
            is_compressed: false,
            attempt: 1,
            resume_from_bytes: 0,
        };
        let resumable = resolver
            .resolve_artifact_url(&probe_ctx)
            .map(|url| url.starts_with("http://") || url.starts_with("https://"))
            .unwrap_or(false);
        if tmp.exists() && !resumable {
            fs::remove_file(&tmp).with_context(|| {
                format!("failed to remove stale temp artifact {}", tmp.display())
            })?;
        }
        eprintln!("EXEVERY_RUNTIME_PROGRESS runtime_downloading");
        materialize_runtime_artifact_source(manifest, resolver, artifact, &tmp)?;
        // sha256 is what guards a resumed transfer. A partial that was stale is
        // dropped here, or the next run would resume the same bad file.
        eprintln!("EXEVERY_RUNTIME_PROGRESS runtime_verifying");
        let file_list = match validate_runtime_artifact_file_full(artifact, &tmp, capture_file_list)
        {
            Ok(list) => list,
            Err(error) => {
                let _ = fs::remove_file(&tmp);
                return Err(error.context(format!(
                    "downloaded runtime artifact {} failed verification; the partial \
                     file was discarded so the next attempt starts clean",
                    artifact.role
                )));
            }
        };
        if file_list.is_some() {
            verified_file_list = file_list;
        }
        fs::rename(&tmp, &dest).with_context(|| {
            format!(
                "failed to install runtime artifact {} to {}",
                artifact.role,
                dest.display()
            )
        })?;
        write_runtime_artifact_stamp(artifact, &dest)?;
        if is_extractable_archive_artifact(artifact) {
            extract_runtime_archive_artifact(artifact, &dest, manifest_cache_dir)?;
        }
    }

    let status = runtime_cache_status_for_manifest(manifest, &request.cache_dir);
    if status.status != "ready" {
        bail!(
            "runtime cache prepare did not reach ready status: {}",
            status.status
        );
    }

    if let Err(error) = write_cached_manifest(&request.manifest_path, &request.cache_dir, &status) {
        eprintln!("note: could not cache the runtime manifest beside its artifacts: {error:#}");
    }

    match prune_runtime_cache(&request.manifest_path, &request.cache_dir, false) {
        Ok(pruned) => {
            for removal in &pruned.removed {
                eprintln!(
                    "note: removed superseded runtime revision {} ({:.2} GiB)",
                    removal.revision,
                    removal.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
                );
            }
        }
        Err(error) => {
            eprintln!("note: could not prune superseded runtime revisions: {error:#}");
        }
    }

    finalize_host_metal_runtime_revision(
        manifest,
        &request.cache_dir,
        verified_file_list.as_deref(),
    );

    Ok(status)
}

fn materialize_runtime_artifact_source<R: RuntimeUrlResolver + ?Sized>(
    manifest: &RuntimeManifest,
    resolver: &R,
    artifact: &RuntimeArtifact,
    tmp: &Path,
) -> Result<()> {
    // Prefer the compressed transport when the manifest has one.
    if artifact.compressed_filename.is_some() {
        if materialize_compressed_artifact(manifest, resolver, artifact, tmp)? {
            return Ok(());
        }
    }

    let partial_bytes = fs::metadata(tmp).map(|m| m.len()).unwrap_or(0);
    let remaining_bytes = artifact.size_bytes.saturating_sub(partial_bytes);
    let target_dir = tmp.parent().unwrap_or_else(|| Path::new("."));
    ensure_disk_space_before_download(
        target_dir,
        remaining_bytes,
        None,
        &format!("runtime artifact {}", artifact.role),
    )?;

    let ctx = ArtifactResolveContext {
        manifest_id: manifest.id.clone(),
        revision: manifest.revision.clone(),
        role: artifact.role.clone(),
        filename: artifact.filename.clone(),
        is_compressed: false,
        attempt: 1,
        resume_from_bytes: partial_bytes,
    };
    let source_url = resolver.resolve_artifact_url(&ctx)?;
    if let Some(raw_path) = source_url.strip_prefix("file://") {
        let source = PathBuf::from(strip_url_query_and_fragment(raw_path));
        ensure_runtime_artifact_filename(artifact, &source)?;
        fs::copy(&source, tmp).with_context(|| {
            format!(
                "failed to copy runtime artifact {} from {} to {}",
                artifact.role,
                source.display(),
                tmp.display()
            )
        })?;
        return Ok(());
    }
    if source_url.starts_with("https://") || source_url.starts_with("http://") {
        download_runtime_artifact_with_resolver(
            manifest,
            resolver,
            artifact,
            false,
            &artifact.filename,
            artifact.size_bytes,
            None,
            tmp,
            &format!("runtime artifact {}", artifact.role),
        )?;
        return Ok(());
    }
    bail!(
        "unsupported runtime artifact source URL scheme for {}: {}",
        artifact.role,
        source_url
    )
}

fn download_runtime_artifact_with_resolver<R: RuntimeUrlResolver + ?Sized>(
    manifest: &RuntimeManifest,
    resolver: &R,
    artifact: &RuntimeArtifact,
    is_compressed: bool,
    filename: &str,
    expected_download_bytes: u64,
    uncompressed_target_bytes: Option<u64>,
    dest: &Path,
    label: &str,
) -> Result<()> {
    let target_dir = dest.parent().unwrap_or_else(|| Path::new("."));
    let max_attempts = 2_u32;
    let mut last_error: Option<anyhow::Error> = None;

    for attempt in 1..=max_attempts {
        let resume_from_bytes = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
        let remaining_bytes = expected_download_bytes.saturating_sub(resume_from_bytes);
        ensure_disk_space_before_download(
            target_dir,
            remaining_bytes,
            uncompressed_target_bytes,
            label,
        )?;

        let ctx = ArtifactResolveContext {
            manifest_id: manifest.id.clone(),
            revision: manifest.revision.clone(),
            role: artifact.role.clone(),
            filename: filename.to_string(),
            is_compressed,
            attempt,
            resume_from_bytes,
        };
        let url = resolver.resolve_artifact_url(&ctx)?;
        match download_runtime_artifact(&url, dest, label, expected_download_bytes) {
            Ok(()) => return Ok(()),
            Err(error) => {
                if error.is::<crate::download::MissingDownload>() {
                    return Err(error);
                }
                if is_insufficient_disk_space_error(&error)
                    || crate::download::is_cancelled_error(&error)
                {
                    return Err(error);
                }
                last_error = Some(error);
            }
        }
    }

    Err(last_error.unwrap_or_else(|| anyhow::anyhow!("failed to download {label}")))
}

/// Download `url` to `dest`, resuming a partial file if one is already there.
/// The caller verifies the sha256 and discards the partial when it is wrong.
fn download_runtime_artifact(url: &str, dest: &Path, label: &str, total: u64) -> Result<()> {
    let target_dir = dest.parent().unwrap_or_else(|| Path::new("."));
    ensure_disk_space_before_download(target_dir, 0, None, label)?;
    // All of it is here already, handed over by the user or left by a download
    // that was stopped at its very end.
    if fs::metadata(dest).is_ok_and(|m| m.len() == total) {
        return Ok(());
    }
    let result = crate::download::fetch(url, dest, |bytes| {
        report_runtime_bytes("runtime_downloading", bytes, total)
    });
    match result {
        Err(error) if !crate::download::is_cancelled_error(&error) => {
            Err(error.context(format!("failed to download {label} from {url}")))
        }
        other => other,
    }
}

/// Tries the compressed file the manifest names. Ok(true) on success, Ok(false)
/// if it is not usable, so the caller falls back to the uncompressed file, and
/// Err on hard failures (not enough disk space, a corrupted .zst).
fn materialize_compressed_artifact<R: RuntimeUrlResolver + ?Sized>(
    manifest: &RuntimeManifest,
    resolver: &R,
    artifact: &RuntimeArtifact,
    tmp: &Path,
) -> Result<bool> {
    let compressed_filename = artifact
        .compressed_filename
        .as_ref()
        .expect("compressed_filename presence is checked by caller");
    let compressed_size = artifact
        .compressed_size_bytes
        .context("manifest must declare compressed_size_bytes alongside compressed_filename")?;
    let compressed_sha256 = artifact
        .compressed_sha256
        .as_deref()
        .context("manifest must declare compressed_sha256 alongside compressed_filename")?;

    let target_dir = tmp.parent().unwrap_or_else(|| Path::new("."));
    ensure_disk_space_before_download(
        target_dir,
        compressed_size,
        Some(artifact.size_bytes),
        &format!("compressed runtime artifact {}", artifact.role),
    )?;

    // Next to the uncompressed temporary file, so a partial is cleaned up with
    // it.
    let compressed_tmp = tmp.with_file_name(format!(
        "{}.compressed-source",
        tmp.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("artifact")
    ));
    if compressed_tmp.exists() {
        fs::remove_file(&compressed_tmp).ok();
    }

    let ctx = ArtifactResolveContext {
        manifest_id: manifest.id.clone(),
        revision: manifest.revision.clone(),
        role: artifact.role.clone(),
        filename: compressed_filename.clone(),
        is_compressed: true,
        attempt: 1,
        resume_from_bytes: 0,
    };
    let Ok(url) = resolver.resolve_artifact_url(&ctx) else {
        return Ok(false);
    };

    if let Some(raw_path) = url.strip_prefix("file://") {
        let source = PathBuf::from(strip_url_query_and_fragment(raw_path));
        if !source.exists() {
            return Ok(false);
        }
        fs::copy(&source, &compressed_tmp).with_context(|| {
            format!(
                "failed to copy compressed runtime artifact {} from {} to {}",
                artifact.role,
                source.display(),
                compressed_tmp.display()
            )
        })?;
    } else if url.starts_with("http://") || url.starts_with("https://") {
        if let Err(err) = download_runtime_artifact_with_resolver(
            manifest,
            resolver,
            artifact,
            true,
            compressed_filename,
            compressed_size,
            Some(artifact.size_bytes),
            &compressed_tmp,
            &format!("compressed runtime artifact {}", artifact.role),
        ) {
            if is_insufficient_disk_space_error(&err) || crate::download::is_cancelled_error(&err) {
                return Err(err);
            }
            // Fall back to the uncompressed file. The partial .zst is dropped,
            // as nothing would resume it.
            let _ = fs::remove_file(&compressed_tmp);
            return Ok(false);
        }
    } else {
        return Ok(false);
    }

    // Verified before the cost of decompressing it. A mismatch means corruption
    // or a stale server copy and fails, so the user gets a clear error.
    let compressed_actual_size = fs::metadata(&compressed_tmp)
        .with_context(|| {
            format!(
                "failed to stat downloaded compressed artifact {}",
                compressed_tmp.display()
            )
        })?
        .len();
    if compressed_actual_size != compressed_size {
        bail!(
            "compressed runtime artifact {} size mismatch: expected {} bytes but downloaded {} bytes",
            artifact.role,
            compressed_size,
            compressed_actual_size
        );
    }
    let compressed_actual_sha256 = sha256_file(&compressed_tmp).with_context(|| {
        format!(
            "failed to hash downloaded compressed artifact {}",
            compressed_tmp.display()
        )
    })?;
    if compressed_actual_sha256.to_ascii_lowercase() != compressed_sha256.to_ascii_lowercase() {
        bail!(
            "compressed runtime artifact {} sha256 mismatch: manifest declares {} but downloaded payload is {}",
            artifact.role,
            compressed_sha256,
            compressed_actual_sha256
        );
    }

    // Check available disk space on the destination directory filesystem before
    // decompressing so a multi-gigabyte image does not fill the volume mid-stream.
    ensure_disk_space_before_decompress(
        target_dir,
        artifact.size_bytes,
        &format!("runtime artifact {}", artifact.role),
    )?;

    // libzstd is linked in: macOS has no `zstd` program to run.
    let compressed_source = fs::File::open(&compressed_tmp).with_context(|| {
        format!(
            "failed to open downloaded compressed artifact {} for decompression",
            compressed_tmp.display()
        )
    })?;
    let decompressed_dest = fs::File::create(tmp).with_context(|| {
        format!(
            "failed to create decompression destination {} for runtime artifact {}",
            tmp.display(),
            artifact.role
        )
    })?;
    zstd::stream::copy_decode(compressed_source, decompressed_dest).with_context(|| {
        format!(
            "zstd decompression failed for runtime artifact {}",
            artifact.role
        )
    })?;
    fs::remove_file(&compressed_tmp).ok();
    Ok(true)
}

/// Expands a manifest's `artifact_base_url` root into the base the download
/// uses, `<root>/<id>/<revision>`. It mirrors the cache layout, so a server can
/// hold a plain copy of a prepared cache directory.
fn runtime_artifact_source_url_base(root: &str, id: &str, revision: &str) -> String {
    let trimmed = root.trim_end_matches('/');
    let id_rev_suffix = format!("/{id}/{revision}");
    let rev_suffix = format!("/{revision}");
    let v_rev_suffix = format!("/v{revision}");
    if trimmed.ends_with(&id_rev_suffix)
        || trimmed.ends_with(&rev_suffix)
        || trimmed.ends_with(&v_rev_suffix)
    {
        return trimmed.to_string();
    }
    if trimmed.ends_with("/app") || trimmed.ends_with("/v1/releases/download") {
        return format!("{trimmed}/{revision}");
    }
    format!("{trimmed}/{id}/{revision}")
}

pub fn is_host_metal_runtime_dir_ready(dir: &Path) -> bool {
    dir.join("wine/bin/wine64").is_file()
        || dir.join("wine/bin/wine").is_file()
        || dir.join("bin/wine64").is_file()
        || dir.join("bin/wine").is_file()
}

/// Whether host-wide install locations (anything not derived from the caller's
/// data dir: the runtime env overrides, `$HOME`'s Application Support tree, the
/// installed app bundles) take part in runtime lookup. Unit tests see none of
/// them, so a result never depends on what the Mac has installed.
pub(crate) fn host_install_locations_visible() -> bool {
    !cfg!(test)
}

/// The host-wide runtime locations [`select_arm64_fex_runtime`] consults
/// after the caller's data dir.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HostRuntimeLocations {
    /// `EXEVERY_RUNTIME_CACHE_DIR`: a cache root searched before the data dir.
    pub runtime_cache_dir: Option<PathBuf>,
    /// `HOME`: the runtimes in the app's own folder there are searched last.
    pub home: Option<PathBuf>,
}

impl HostRuntimeLocations {
    /// The locations named by the process environment, or none at all where
    /// [`host_install_locations_visible`] is false.
    pub(crate) fn ambient() -> Self {
        if !host_install_locations_visible() {
            return Self::default();
        }
        let non_empty = |key: &str| {
            env::var_os(key)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        Self {
            runtime_cache_dir: non_empty("EXEVERY_RUNTIME_CACHE_DIR"),
            home: non_empty("HOME"),
        }
    }
}

fn host_metal_runtime_roots(data_dir: &Path, host: &HostRuntimeLocations) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(cache_dir) = &host.runtime_cache_dir {
        roots.push(cache_dir.clone());
    }
    roots.push(data_dir.join("runtimes"));
    if data_dir.file_name().and_then(|n| n.to_str()) == Some("data") {
        if let Some(parent) = data_dir.parent() {
            roots.push(parent.join("runtimes"));
        }
    }
    if let Some(home) = &host.home {
        roots.push(crate::edition::app_folder(home, "runtimes"));
    }
    roots
}

/// Where [`select_arm64_fex_runtime`] would find the bundle, unverified: for
/// what an interface shows, never for running it (verifying hashes its files).
pub(crate) fn arm64_fex_bundle_dir(data_dir: &Path) -> Option<PathBuf> {
    let host = HostRuntimeLocations::ambient();
    if host_install_locations_visible()
        && let Some(exact) = env::var_os(ARM64_FEX_RUNTIME_DIR_ENV).filter(|v| !v.is_empty())
    {
        return Some(PathBuf::from(exact));
    }
    let line = host_metal_policy::ARM64_FEX;
    host_metal_runtime_roots(data_dir, &host)
        .into_iter()
        .map(|root| root.join(line.id).join(line.revision))
        .find(|dir| dir.join(host_metal_policy::ACTIVATION_STAMP).is_file())
}

/// `EXEVERY_ARM64_FEX_RUNTIME_DIR`: an exact ARM64 + FEX bundle directory,
/// validated as a verified bundle of that line.
pub const ARM64_FEX_RUNTIME_DIR_ENV: &str = "EXEVERY_ARM64_FEX_RUNTIME_DIR";

/// The ARM64 bundle last verified in this process, and when: a launch asks for
/// it several times, and each verification hashes the bundle's files.
static ARM64_BUNDLE_VERIFIED: std::sync::OnceLock<
    std::sync::Mutex<Option<(PathBuf, std::time::Instant)>>,
> = std::sync::OnceLock::new();
/// How long that verification stands: a launch, not a runtime update.
const ARM64_BUNDLE_REVERIFY_AFTER: std::time::Duration = std::time::Duration::from_secs(10);

fn note_arm64_bundle_verified(dir: &Path) {
    let last = ARM64_BUNDLE_VERIFIED.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut guard) = last.lock() {
        *guard = Some((dir.to_path_buf(), std::time::Instant::now()));
    }
}

pub fn validate_arm64_fex_runtime_dir(dir: &Path) -> Result<()> {
    const REUSE: std::time::Duration = ARM64_BUNDLE_REVERIFY_AFTER;
    let last = ARM64_BUNDLE_VERIFIED.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(guard) = last.lock()
        && let Some((d, at)) = guard.as_ref()
        && d == dir
        && at.elapsed() < REUSE
    {
        return Ok(());
    }
    let line = host_metal_policy::ARM64_FEX;
    host_metal_policy::check_activated_bundle_once_for(&line, dir, line.revision)?;
    note_arm64_bundle_verified(dir);
    Ok(())
}

/// The verified ARM64 + FEX bundle a launch uses: an exact directory from
/// [`ARM64_FEX_RUNTIME_DIR_ENV`], else
/// `<root>/<ARM64_FEX_RUNTIME_ID>/<ARM64_FEX_REVISION>` under the runtime
/// roots.
pub fn select_arm64_fex_runtime(data_dir: &Path) -> Result<PathBuf> {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    // Selecting verifies the bundle, which hashes its files, and a launch asks
    // several times. A selection is reused for a few seconds within one
    // process: long enough for a launch, too short for a runtime update.
    type Cached = Option<(PathBuf, Option<PathBuf>, PathBuf, Instant)>;
    static LAST: OnceLock<Mutex<Cached>> = OnceLock::new();
    const REUSE: Duration = Duration::from_secs(10);
    let host = HostRuntimeLocations::ambient();
    let exact = host_install_locations_visible()
        .then(|| env::var_os(ARM64_FEX_RUNTIME_DIR_ENV))
        .flatten()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let last = LAST.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = last.lock()
        && let Some((d, e, dir, at)) = guard.as_ref()
        && d == data_dir
        && *e == exact
        && at.elapsed() < REUSE
        && dir.join(host_metal_policy::ACTIVATION_STAMP).is_file()
    {
        return Ok(dir.clone());
    }
    let dir = select_arm64_fex_runtime_in(data_dir, &host, exact.as_deref())?;
    // What selection verified need not be verified again by the launch.
    note_arm64_bundle_verified(&dir);
    if let Ok(mut guard) = last.lock() {
        *guard = Some((data_dir.to_path_buf(), exact, dir.clone(), Instant::now()));
    }
    Ok(dir)
}

pub(crate) fn select_arm64_fex_runtime_in(
    data_dir: &Path,
    host: &HostRuntimeLocations,
    exact: Option<&Path>,
) -> Result<PathBuf> {
    let line = host_metal_policy::ARM64_FEX;
    if let Some(dir) = exact {
        validate_arm64_fex_runtime_dir(dir).with_context(|| {
            format!(
                "{ARM64_FEX_RUNTIME_DIR_ENV}={} is not a verified {} bundle",
                dir.display(),
                line.id
            )
        })?;
        return Ok(dir.to_path_buf());
    }
    let mut first_reason: Option<String> = None;
    for root in host_metal_runtime_roots(data_dir, host) {
        let base = root.join(line.id);
        match host_metal_policy::select_line_in_base(&line, &base) {
            Ok(dir) => return Ok(dir),
            Err(err) => {
                if first_reason.is_none() && fs::symlink_metadata(base.join(line.revision)).is_ok()
                {
                    first_reason = Some(format!("{err:#}"));
                }
            }
        }
    }
    bail!(
        "{}",
        line.unavailable_message(
            first_reason
                .as_deref()
                .unwrap_or("not found in any runtime cache")
        )
    )
}

/// The verified ARM64 + FEX bundle, if one is installed (no download).
pub fn resolve_ready_host_metal_runtime_dir(data_dir: &Path) -> Option<PathBuf> {
    select_arm64_fex_runtime(data_dir).ok()
}

pub fn discover_arm64_fex_manifest_path(extra_search_roots: &[&Path]) -> Option<PathBuf> {
    discover_line_manifest_path(
        host_metal_policy::ARM64_FEX_RUNTIME_ID,
        "EXEVERY_ARM64_FEX_RUNTIME_MANIFEST",
        extra_search_roots,
    )
}

fn discover_line_manifest_path(
    runtime_id: &str,
    override_env: &str,
    extra_search_roots: &[&Path],
) -> Option<PathBuf> {
    if let Some(override_path) = env::var_os(override_env)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
    {
        if override_path.is_file() {
            return Some(override_path);
        }
    }

    let rel_owned = format!("runtimes/{runtime_id}/runtime-manifest.example.json");
    let rel = rel_owned.as_str();
    for root in extra_search_roots {
        for ancestor in root.ancestors().take(5) {
            let cand = ancestor.join(rel);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    // Only the caller’s own manifest belongs in an isolated lookup.
    if !host_install_locations_visible() {
        return None;
    }

    if let Ok(exe) = env::current_exe() {
        for ancestor in exe.ancestors().take(4) {
            let res_cand = ancestor.join("Resources").join(rel);
            if res_cand.is_file() {
                return Some(res_cand);
            }
        }
    }

    let workspace_cand = crate::source_root().map(|p| p.join(rel));
    if let Some(cand) = workspace_cand {
        if cand.is_file() {
            return Some(cand);
        }
    }

    if let Ok(exe) = env::current_exe() {
        for ancestor in exe.ancestors().take(6) {
            let cand = ancestor.join(rel);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// Selects the ARM64 + FEX line's verified bundle and, when there is none,
/// downloads and activates the revision the bundled ARM64 manifest describes —
/// only if that is exactly [`host_metal_policy::ARM64_FEX_REVISION`].
pub fn ensure_arm64_fex_runtime_prepared(
    data_dir: &Path,
    extra_search_roots: &[&Path],
) -> Result<PathBuf> {
    let selection_error = match select_arm64_fex_runtime(data_dir) {
        Ok(dir) => return Ok(dir),
        Err(err) => err,
    };
    if host_install_locations_visible()
        && env::var_os(ARM64_FEX_RUNTIME_DIR_ENV).is_some_and(|v| !v.is_empty())
    {
        return Err(selection_error);
    }
    let Some(manifest_path) = discover_arm64_fex_manifest_path(extra_search_roots) else {
        return Err(selection_error);
    };
    let manifest = load_manifest(&manifest_path)?;
    if manifest.id != host_metal_policy::ARM64_FEX_RUNTIME_ID
        || manifest.revision != host_metal_policy::ARM64_FEX_REVISION
    {
        return Err(selection_error).with_context(|| {
            format!(
                "the bundled manifest {} describes {} {}, not {}; it is not prepared in its place",
                manifest_path.display(),
                manifest.id,
                manifest.revision,
                host_metal_policy::ARM64_FEX_REVISION
            )
        });
    }
    let host = HostRuntimeLocations::ambient();
    let cache_dir = if let Some(env_cache) = &host.runtime_cache_dir {
        env_cache.clone()
    } else if data_dir.file_name().and_then(|n| n.to_str()) == Some("data") {
        data_dir.parent().unwrap_or(data_dir).join("runtimes")
    } else {
        data_dir.join("runtimes")
    };
    prepare_runtime_artifacts(RuntimePrepareRequest {
        manifest_path,
        cache_dir: cache_dir.clone(),
        source_dir: env::var_os("EXEVERY_RUNTIME_SOURCE_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from),
        source_url_base: None,
        signed_urls: load_signed_url_map_from_env()?,
        force: false,
    })?;
    let prepared_host = HostRuntimeLocations {
        runtime_cache_dir: Some(cache_dir),
        ..host
    };
    select_arm64_fex_runtime_in(data_dir, &prepared_host, None)
}

fn join_runtime_artifact_url(base: &str, filename: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), filename)
}

/// The cache directory of a manifest's revision, `<cache_dir>/<id>/<revision>`.
/// The artifacts and their `.exevery-verified` stamps live there.
fn runtime_manifest_cache_dir(manifest: &RuntimeManifest, cache_dir: &Path) -> PathBuf {
    cache_dir.join(&manifest.id).join(&manifest.revision)
}

fn runtime_cache_status_for_manifest(
    manifest: &RuntimeManifest,
    cache_dir: &Path,
) -> RuntimeCacheStatusResult {
    let manifest_cache_dir = runtime_manifest_cache_dir(manifest, cache_dir);
    let artifacts = manifest
        .artifacts
        .iter()
        .filter(|artifact| is_supported_runtime_artifact_role(&artifact.role))
        .map(|artifact| {
            let path = manifest_cache_dir.join(&artifact.filename);
            runtime_cache_artifact_state(artifact, &path).unwrap_or_else(|error| {
                RuntimeCacheArtifactResult {
                    role: artifact.role.clone(),
                    filename: artifact.filename.clone(),
                    path: path.to_string_lossy().to_string(),
                    state: "invalid".to_string(),
                    expected_size_bytes: artifact.size_bytes,
                    expected_sha256: artifact.sha256.to_ascii_lowercase(),
                    size_bytes: None,
                    partial_size_bytes: None,
                    sha256: None,
                    modified_unix_millis: None,
                    stamp_path: runtime_artifact_stamp_path(artifact, &path)
                        .ok()
                        .map(|path| path.to_string_lossy().to_string()),
                    stamp_modified_unix_millis: None,
                    reason: Some("status_error".to_string()),
                    message: Some(error.to_string()),
                }
            })
        })
        .collect::<Vec<_>>();
    let status = if artifacts.iter().all(|artifact| artifact.state == "ready") {
        "ready"
    } else if artifacts.iter().any(|artifact| artifact.state == "invalid") {
        "invalid"
    } else {
        "missing"
    }
    .to_string();
    let resolved = if status == "ready" {
        Some(
            artifacts
                .iter()
                .map(|artifact| (artifact.role.clone(), artifact.path.clone()))
                .collect(),
        )
    } else {
        None
    };

    RuntimeCacheStatusResult {
        status,
        manifest_id: manifest.id.clone(),
        revision: manifest.revision.clone(),
        cache_dir: manifest_cache_dir.to_string_lossy().to_string(),
        artifacts,
        resolved,
    }
}

fn runtime_cache_artifact_state(
    artifact: &RuntimeArtifact,
    path: &Path,
) -> Result<RuntimeCacheArtifactResult> {
    let stamp_path = runtime_artifact_stamp_path(artifact, path)?;
    let stamp_path_display = stamp_path.to_string_lossy().to_string();
    if !path.exists() {
        let partial_size_bytes = path.parent().and_then(|dir| {
            let tmp_dir = dir.join(".exevery-tmp");
            let raw_tmp = tmp_dir.join(&artifact.filename);
            let comp_tmp = tmp_dir.join(format!("{}.compressed-source", artifact.filename));
            fs::metadata(&raw_tmp)
                .ok()
                .map(|m| m.len())
                .or_else(|| fs::metadata(&comp_tmp).ok().map(|m| m.len()))
                .filter(|&len| len > 0)
        });
        return Ok(RuntimeCacheArtifactResult {
            role: artifact.role.clone(),
            filename: artifact.filename.clone(),
            path: path.to_string_lossy().to_string(),
            state: "missing".to_string(),
            expected_size_bytes: artifact.size_bytes,
            expected_sha256: artifact.sha256.to_ascii_lowercase(),
            size_bytes: None,
            partial_size_bytes,
            sha256: None,
            modified_unix_millis: None,
            stamp_path: Some(stamp_path_display),
            stamp_modified_unix_millis: None,
            reason: Some("artifact_missing".to_string()),
            message: Some(format!(
                "artifact file is missing at {}; prepare the runtime cache from a trusted source",
                path.display()
            )),
        });
    }

    let metadata = fs::metadata(path)
        .with_context(|| format!("failed to stat runtime artifact {}", path.display()))?;
    let actual_mtime = metadata_modified_unix_millis(&metadata)?;
    let mut result = RuntimeCacheArtifactResult {
        role: artifact.role.clone(),
        filename: artifact.filename.clone(),
        path: path.to_string_lossy().to_string(),
        state: "ready".to_string(),
        expected_size_bytes: artifact.size_bytes,
        expected_sha256: artifact.sha256.to_ascii_lowercase(),
        size_bytes: Some(metadata.len()),
        partial_size_bytes: None,
        sha256: None,
        modified_unix_millis: Some(actual_mtime),
        stamp_path: Some(stamp_path_display.clone()),
        stamp_modified_unix_millis: None,
        reason: None,
        message: None,
    };
    if metadata.len() != artifact.size_bytes {
        result.state = "invalid".to_string();
        result.reason = Some("size_mismatch".to_string());
        result.message = Some(format!(
            "{} artifact size mismatch at {}: expected {} bytes but found {} bytes; restore or replace the cached artifact",
            artifact.role,
            path.display(),
            artifact.size_bytes,
            metadata.len()
        ));
        return Ok(result);
    }

    if !stamp_path.exists() {
        result.state = "invalid".to_string();
        result.reason = Some("stamp_missing".to_string());
        result.message = Some(format!(
            "verification stamp is missing at {}; run runtime prepare/repair before launching",
            stamp_path.display()
        ));
        return Ok(result);
    }

    let stamp_text = match fs::read_to_string(&stamp_path) {
        Ok(text) => text,
        Err(error) => {
            result.state = "invalid".to_string();
            result.reason = Some("stamp_unreadable".to_string());
            result.message = Some(format!(
                "verification stamp at {} could not be read: {}; run runtime prepare/repair before launching",
                stamp_path.display(),
                error
            ));
            return Ok(result);
        }
    };
    let stamp: RuntimeArtifactVerifiedStamp = match serde_json::from_str(&stamp_text) {
        Ok(stamp) => stamp,
        Err(error) => {
            result.state = "invalid".to_string();
            result.reason = Some("stamp_invalid_json".to_string());
            result.message = Some(format!(
                "verification stamp at {} is not valid JSON: {}; run runtime prepare/repair before launching",
                stamp_path.display(),
                error
            ));
            return Ok(result);
        }
    };
    result.sha256 = Some(stamp.sha256.clone());
    result.stamp_modified_unix_millis = Some(stamp.modified_unix_millis);

    let expected_sha256 = artifact.sha256.to_ascii_lowercase();
    if stamp.schema_version != 1 {
        result.state = "invalid".to_string();
        result.reason = Some("stamp_schema_mismatch".to_string());
        result.message = Some(format!(
            "verification stamp schema mismatch at {}: expected 1 but found {}; run runtime prepare/repair before launching",
            stamp_path.display(),
            stamp.schema_version
        ));
        return Ok(result);
    }
    if stamp.role != artifact.role {
        result.state = "invalid".to_string();
        result.reason = Some("stamp_role_mismatch".to_string());
        result.message = Some(format!(
            "verification stamp role mismatch at {}: expected {} but found {}; run runtime prepare/repair before launching",
            stamp_path.display(),
            artifact.role,
            stamp.role
        ));
        return Ok(result);
    }
    if stamp.filename != artifact.filename {
        result.state = "invalid".to_string();
        result.reason = Some("stamp_filename_mismatch".to_string());
        result.message = Some(format!(
            "verification stamp filename mismatch at {}: expected {} but found {}; run runtime prepare/repair before launching",
            stamp_path.display(),
            artifact.filename,
            stamp.filename
        ));
        return Ok(result);
    }
    if stamp.size_bytes != artifact.size_bytes {
        result.state = "invalid".to_string();
        result.reason = Some("stamp_size_mismatch".to_string());
        result.message = Some(format!(
            "verification stamp size mismatch at {}: expected {} bytes but stamp records {} bytes; run runtime prepare/repair before launching",
            stamp_path.display(),
            artifact.size_bytes,
            stamp.size_bytes
        ));
        return Ok(result);
    }
    if stamp.sha256 != expected_sha256 {
        result.state = "invalid".to_string();
        result.reason = Some("stamp_sha256_mismatch".to_string());
        result.message = Some(format!(
            "verification stamp sha256 mismatch at {}: expected {} but stamp records {}; run runtime prepare/repair before launching",
            stamp_path.display(),
            expected_sha256,
            stamp.sha256
        ));
        return Ok(result);
    }
    if is_extractable_archive_artifact(artifact) {
        let extract_marker = runtime_artifact_extract_marker_path(artifact, path)?;
        let extracted_ready = if artifact.role == "wine-runtime" {
            path.parent()
                .map(is_host_metal_runtime_dir_ready)
                .unwrap_or(true)
        } else {
            true
        };
        if !extract_marker.exists() || !extracted_ready {
            result.state = "invalid".to_string();
            result.reason = Some("archive_not_extracted".to_string());
            result.message = Some(format!(
                "archive artifact {} at {} has not been extracted (missing marker {}); run runtime prepare before launching",
                artifact.role,
                path.display(),
                extract_marker.display()
            ));
            return Ok(result);
        }
    }
    if stamp.modified_unix_millis != actual_mtime {
        match check_runtime_artifact_drift(artifact, path)? {
            ArtifactDriftCheck::ContentVerified => {
                result.sha256 = Some(expected_sha256);
                result.reason = Some("content_reverified_after_mtime_drift".to_string());
                result.message = Some(format!(
                    "verification stamp mtime differs at {}: stamp {} vs file {}; \
                     the artifact was re-hashed and still matches the manifest",
                    stamp_path.display(),
                    stamp.modified_unix_millis,
                    actual_mtime
                ));
            }
            ArtifactDriftCheck::ContentMismatch { actual_sha256 } => {
                result.state = "invalid".to_string();
                result.sha256 = Some(actual_sha256.clone());
                result.reason = Some("content_sha256_mismatch".to_string());
                result.message = Some(format!(
                    "artifact at {} changed since it was verified: manifest sha256 {} but the \
                     cached file now hashes to {}; re-run runtime prepare from a trusted source",
                    path.display(),
                    expected_sha256,
                    actual_sha256
                ));
            }
            ArtifactDriftCheck::MutableByDesign => {
                // Reported as ready: a mutable artifact that no longer matches
                // its manifest sha256 is as declared. No sha256 is given, as
                // the manifest's no longer holds.
                result.sha256 = None;
                result.reason = Some("mutable_artifact_modified".to_string());
                result.message = Some(format!(
                    "artifact at {} is declared mutable, so the runtime has written to it since \
                     install and manifest sha256 {} describes the pristine download only",
                    path.display(),
                    expected_sha256
                ));
            }
        }
    }
    Ok(result)
}

fn require_runtime_artifact_roles(manifest: &RuntimeManifest) -> Result<()> {
    let roles = manifest
        .artifacts
        .iter()
        .map(|artifact| artifact.role.as_str())
        .collect::<BTreeSet<_>>();
    if manifest.backend == "host-metal-v1" && manifest.id == host_metal_policy::ARM64_FEX_RUNTIME_ID
    {
        // The ARM64 engine's graphics (DXMT, mtld3d) are inside its Wine tree.
        if !roles.contains("wine-runtime") {
            bail!(
                "{} runtime manifest artifacts must include a sha256 entry for wine-runtime",
                host_metal_policy::ARM64_FEX_RUNTIME_ID
            );
        }
        return Ok(());
    }
    if manifest.backend == "host-metal-v1" {
        if !(roles.contains("wine-runtime") && roles.contains("renderers")) {
            bail!(
                "host-metal-v1 runtime manifest artifacts must include sha256 entries for wine-runtime and renderers"
            );
        }
        return Ok(());
    }
    bail!(
        "runtime manifest backend {} is not host-metal-v1",
        manifest.backend
    );
}

fn is_supported_runtime_artifact_role(role: &str) -> bool {
    matches!(role, "wine-runtime" | "renderers")
}

fn is_extractable_archive_artifact(artifact: &RuntimeArtifact) -> bool {
    artifact.filename.ends_with(".tar.zst")
        || artifact.filename.ends_with(".tar.gz")
        || artifact.filename.ends_with(".tgz")
        || artifact.filename.ends_with(".tar")
        || matches!(artifact.role.as_str(), "wine-runtime" | "renderers")
}

fn runtime_artifact_extract_marker_path(
    artifact: &RuntimeArtifact,
    path: &Path,
) -> Result<PathBuf> {
    let parent = path
        .parent()
        .with_context(|| format!("runtime artifact {} path has no parent", artifact.role))?;
    Ok(parent.join(".exevery-verified").join(format!(
        "{}-{}.extracted.json",
        artifact.role, artifact.filename
    )))
}

struct TempFileCleanupGuard(Option<PathBuf>);

impl Drop for TempFileCleanupGuard {
    fn drop(&mut self) {
        if let Some(ref path) = self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

fn validate_tar_entry_path(entry_path: &str, role: &str) -> Result<usize> {
    let trimmed = entry_path.trim_matches(['\r', '\n']);
    if trimmed.is_empty() {
        bail!("tar archive for runtime artifact {role} contains an empty entry path");
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        bail!(
            "tar archive for runtime artifact {role} contains unsafe absolute entry path '{trimmed}'"
        );
    }
    let mut normal_components = Vec::new();
    for comp in trimmed.split(['/', '\\']) {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            bail!(
                "tar archive for runtime artifact {role} contains path traversal component '..' in entry '{trimmed}'"
            );
        }
        normal_components.push(comp);
    }
    // Depth of the entry's parent directory below the archive root.
    let parent_depth = if trimmed.ends_with('/') {
        normal_components.len()
    } else {
        normal_components.len().saturating_sub(1)
    };
    Ok(parent_depth)
}

fn validate_tar_link_target(
    entry_path: &str,
    link_target: &str,
    is_hardlink: bool,
    role: &str,
) -> Result<()> {
    let parent_depth = validate_tar_entry_path(entry_path, role)?;
    let target = link_target.trim_matches(['\r', '\n']);
    if target.is_empty() {
        bail!(
            "tar archive for runtime artifact {role} contains empty link target for '{entry_path}'"
        );
    }
    if target.starts_with('/') || target.starts_with('\\') {
        bail!(
            "tar archive for runtime artifact {role} contains absolute link target '{target}' in '{entry_path}'"
        );
    }
    // Hardlink targets are relative to the archive root, symlink targets to the
    // entry's parent directory.
    let mut depth: isize = if is_hardlink {
        0
    } else {
        parent_depth as isize
    };
    for comp in target.split(['/', '\\']) {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            depth -= 1;
            if depth < 0 {
                bail!(
                    "tar archive for runtime artifact {role} contains escaping link '{entry_path} -> {target}'"
                );
            }
        } else {
            depth += 1;
        }
    }
    Ok(())
}

/// The possible entry names in the left-hand side of a `tar -tv` line (mode,
/// owner, size and date, then the name). Names may contain spaces, as in
/// `StarCraft II.app`, so every `tar -t` name the line ends with (after
/// whitespace) is a candidate, plus the last whitespace-separated word. The
/// caller checks the link against every candidate and refuses the archive if
/// any of them escapes, so a crafted extra name can only make the check
/// stricter.
fn tar_verbose_entry_names<'a>(lhs: &'a str, entry_names: &[String]) -> Vec<&'a str> {
    let lhs = lhs.trim_end();
    let mut out: Vec<&'a str> = Vec::new();
    for name in entry_names {
        let name = name.trim_end_matches('/');
        if name.is_empty() || !lhs.ends_with(name) {
            continue;
        }
        let start = lhs.len() - name.len();
        if start > 0 && lhs[..start].ends_with(char::is_whitespace) {
            out.push(&lhs[start..]);
        }
    }
    if let Some(last) = lhs.split_whitespace().last() {
        out.push(last);
    }
    out
}

/// A link passes only if it stays inside the archive for every candidate name.
/// With no listed name matching, the last word alone decides.
fn validate_tar_verbose_link(
    lhs: &str,
    entry_names: &[String],
    link_target: &str,
    is_hardlink: bool,
    role: &str,
) -> Result<()> {
    let candidates = tar_verbose_entry_names(lhs, entry_names);
    let listed: Vec<&str> = candidates
        .iter()
        .copied()
        .filter(|c| entry_names.iter().any(|n| n.trim_end_matches('/') == *c))
        .collect();
    let to_check = if listed.is_empty() {
        candidates
    } else {
        listed
    };
    for name in to_check {
        validate_tar_link_target(name, link_target, is_hardlink, role)?;
    }
    Ok(())
}

fn validate_tar_archive_before_extract(tar_bin: &str, tar_input: &Path, role: &str) -> Result<()> {
    // Entry names, from `tar -tf`.
    let tf_out = Command::new(tar_bin)
        .env("LC_ALL", "C")
        .arg("-tf")
        .arg(tar_input)
        .output()
        .with_context(|| {
            format!(
                "failed to invoke {tar_bin} -tf to inspect runtime artifact {role} at {}",
                tar_input.display()
            )
        })?;
    if !tf_out.status.success() {
        bail!(
            "tar -tf inspection failed (exit {:?}) for runtime artifact {role} at {}",
            tf_out.status.code(),
            tar_input.display()
        );
    }
    let mut entry_names: Vec<String> = Vec::new();
    for line in String::from_utf8_lossy(&tf_out.stdout).lines() {
        let name = line.trim_matches(['\r', '\n']);
        if !name.trim().is_empty() {
            validate_tar_entry_path(name, role)?;
            entry_names.push(name.to_string());
        }
    }

    // Symlink (`l`) and hardlink (`h`) targets, from `tar -tvf`.
    let tvf_out = Command::new(tar_bin)
        .env("LC_ALL", "C")
        .arg("-tvf")
        .arg(tar_input)
        .output()
        .with_context(|| {
            format!(
                "failed to invoke {tar_bin} -tvf to inspect runtime artifact {role} at {}",
                tar_input.display()
            )
        })?;
    if !tvf_out.status.success() {
        bail!(
            "tar -tvf inspection failed (exit {:?}) for runtime artifact {role} at {}",
            tvf_out.status.code(),
            tar_input.display()
        );
    }
    for line in String::from_utf8_lossy(&tvf_out.stdout).lines() {
        let trimmed = line.trim_start();
        let Some(first_char) = trimmed.chars().next() else {
            continue;
        };
        if first_char == 'l' {
            if let Some((lhs, link_target)) = trimmed.rsplit_once(" -> ") {
                validate_tar_verbose_link(lhs, &entry_names, link_target, false, role)?;
            }
        } else if first_char == 'h' || trimmed.contains(" link to ") {
            if let Some((lhs, link_target)) = trimmed.rsplit_once(" link to ") {
                validate_tar_verbose_link(lhs, &entry_names, link_target, true, role)?;
            }
        }
    }

    Ok(())
}

fn extract_runtime_archive_artifact(
    artifact: &RuntimeArtifact,
    archive_path: &Path,
    dest_dir: &Path,
) -> Result<()> {
    let tmp_dir = dest_dir.join(".exevery-tmp");
    fs::create_dir_all(&tmp_dir)
        .with_context(|| format!("failed to create temp dir {}", tmp_dir.display()))?;

    let is_zst = artifact.filename.ends_with(".tar.zst") || {
        use std::io::Read as _;
        let mut magic = [0u8; 4];
        fs::File::open(archive_path)
            .and_then(|mut f| f.read_exact(&mut magic))
            .map(|_| magic == [0x28, 0xb5, 0x2f, 0xfd])
            .unwrap_or(false)
    };

    let mut _cleanup_guard = TempFileCleanupGuard(None);
    let tar_to_extract = if is_zst {
        // These archives may omit their expanded size in the frame header. Count
        // the decoded stream without writing it so a full volume fails before
        // either the temporary tar or the extracted runtime can consume it.
        let archive = fs::File::open(archive_path)?;
        let archive_size = archive.metadata()?.len();
        let source = RuntimeProgressReader::new(archive, "runtime_checking_space", archive_size);
        let mut decoder = zstd::stream::read::Decoder::new(source)?;
        let expanded_bytes = std::io::copy(&mut decoder, &mut std::io::sink())
            .with_context(|| format!("failed to read archive {}", archive_path.display()))?;
        ensure_disk_space_before_decompress(
            dest_dir,
            expanded_bytes.saturating_mul(2),
            &artifact.role,
        )?;
        let tar_tmp = tmp_dir.join(format!("{}.decompressed.tar", artifact.filename));
        _cleanup_guard.0 = Some(tar_tmp.clone());
        let src_file = fs::File::open(archive_path).with_context(|| {
            format!(
                "failed to open archive {} for zstd decompression",
                archive_path.display()
            )
        })?;
        let dst_file = fs::File::create(&tar_tmp)
            .with_context(|| format!("failed to create decompressed tar {}", tar_tmp.display()))?;
        let decoder = zstd::stream::read::Decoder::new(src_file)?;
        let mut decoded = RuntimeProgressReader::new(decoder, "runtime_unpacking", expanded_bytes);
        let mut destination = std::io::BufWriter::with_capacity(128 * 1024, dst_file);
        std::io::copy(&mut decoded, &mut destination)
            .and_then(|_| destination.flush())
            .with_context(|| {
                format!(
                    "failed to zstd-decompress archive artifact {} at {}",
                    artifact.role,
                    archive_path.display()
                )
            })?;
        Some(tar_tmp)
    } else {
        None
    };

    let tar_input = tar_to_extract.as_deref().unwrap_or(archive_path);
    let tar_bin = if Path::new("/usr/bin/tar").exists() {
        "/usr/bin/tar"
    } else {
        "tar"
    };

    eprintln!("EXEVERY_RUNTIME_PROGRESS runtime_checking_archive");
    validate_tar_archive_before_extract(tar_bin, tar_input, &artifact.role)?;
    ensure_disk_space_before_decompress(dest_dir, fs::metadata(tar_input)?.len(), &artifact.role)?;

    let input = fs::File::open(tar_input)?;
    let mut source =
        RuntimeProgressReader::new(input, "runtime_extracting", fs::metadata(tar_input)?.len());
    let mut child = Command::new(tar_bin)
        .arg("-xf")
        .arg("-")
        .arg("-C")
        .arg(dest_dir)
        .stdin(Stdio::piped())
        .spawn()
        .with_context(|| {
            format!(
                "failed to invoke {tar_bin} to extract runtime artifact {} from {}",
                artifact.role,
                tar_input.display()
            )
        })?;
    let copied = std::io::copy(
        &mut source,
        &mut child.stdin.take().expect("piped tar input"),
    );
    let status = child.wait()?;
    drop(_cleanup_guard);
    if !status.success() {
        bail!(
            "tar extraction failed (exit {:?}) for runtime artifact {} at {}",
            status.code(),
            artifact.role,
            archive_path.display()
        );
    }
    copied.context("failed to stream the validated runtime archive into tar")?;

    if artifact.role == "wine-runtime" {
        let wow64cpu = dest_dir.join("wine/lib/wine/x86_64-windows/wow64cpu.dll");
        let fex_dll = dest_dir.join("fex/wow64fex.dll");
        let wine_fex_dll = dest_dir.join("wine/lib/wine/x86_64-windows/wow64fex.dll");
        if wow64cpu.is_file() {
            if let Some(parent) = fex_dll.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if !fex_dll.is_file() {
                let _ = fs::copy(&wow64cpu, &fex_dll);
            }
            if !wine_fex_dll.is_file() {
                let _ = fs::copy(&wow64cpu, &wine_fex_dll);
            }
        }
    }

    let marker_path = runtime_artifact_extract_marker_path(artifact, archive_path)?;
    if let Some(parent) = marker_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let marker_json = serde_json::json!({
        "schema_version": 1,
        "role": artifact.role,
        "filename": artifact.filename,
        "sha256": artifact.sha256.to_ascii_lowercase(),
    });
    fs::write(&marker_path, serde_json::to_string_pretty(&marker_json)?).with_context(|| {
        format!(
            "failed to write extraction marker {}",
            marker_path.display()
        )
    })?;
    Ok(())
}

/// Returns true when `path` points to a file that must never be collected into
/// a diagnostics bundle: entitlement / license files, registry hives (`*.reg`),
/// crash dumps (`*.dmp`, which hold a process's memory) and personal files
/// under `drive_c/users/*/{Documents,Desktop,Pictures,Music,Videos,Downloads}`.
pub fn is_excluded_diagnostic_path(path: &Path) -> bool {
    let s = path.to_string_lossy().replace('\\', "/");
    let lower = s.to_ascii_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    if file_name.starts_with("entitlement") && file_name.ends_with(".json") {
        return true;
    }
    if file_name.ends_with(".reg") || file_name.ends_with(".dmp") || file_name.ends_with(".mdmp") {
        return true;
    }
    let users_dir = lower
        .find("drive_c/users/")
        .map(|idx| idx + "drive_c/users/".len())
        .or_else(|| lower.find(":/users/").map(|idx| idx + ":/users/".len()));
    if let Some(start) = users_dir {
        let after = &lower[start..];
        if let Some(slash) = after.find('/') {
            let tail = &after[slash + 1..];
            let folder = tail.split('/').next().unwrap_or("");
            if matches!(
                folder,
                "documents" | "desktop" | "pictures" | "music" | "videos" | "downloads"
            ) {
                return true;
            }
        }
    }
    false
}

fn load_manifest(manifest_path: &Path) -> Result<RuntimeManifest> {
    let text = fs::read_to_string(manifest_path)
        .with_context(|| format!("failed to read {}", manifest_path.display()))?;
    serde_json::from_str(&text)
        .with_context(|| format!("failed to parse {}", manifest_path.display()))
}

fn validate_manifest_for_cache(manifest: &RuntimeManifest) -> Result<()> {
    validate_manifest_common(manifest)?;
    if manifest.backend != "host-metal-v1" {
        bail!("runtime manifest backend must be host-metal-v1");
    }
    Ok(())
}

fn validate_manifest_common(manifest: &RuntimeManifest) -> Result<()> {
    if manifest.schema_version != 1 {
        bail!("runtime manifest schema_version must be 1");
    }
    require_nonempty("runtime manifest id", &manifest.id)?;
    require_nonempty("runtime manifest revision", &manifest.revision)?;
    require_nonempty("runtime manifest backend", &manifest.backend)?;
    require_nonempty("runtime manifest guest.os", &manifest.guest.os)?;
    require_nonempty(
        "runtime manifest guest.instance_root",
        &manifest.guest.instance_root,
    )?;
    require_nonempty("runtime manifest wine.command", &manifest.wine.command)?;
    require_nonempty(
        "runtime manifest translation.engine",
        &manifest.translation.engine,
    )?;
    require_nonempty(
        "runtime manifest translation.version",
        &manifest.translation.version,
    )?;
    for artifact in &manifest.artifacts {
        require_nonempty("runtime artifact role", &artifact.role)?;
        require_nonempty("runtime artifact filename", &artifact.filename)?;
        require_sha256_hex(&artifact.role, &artifact.sha256)?;
    }
    validate_graphics_contract(manifest)
}

fn validate_graphics_contract(manifest: &RuntimeManifest) -> Result<()> {
    let Some(graphics) = &manifest.graphics else {
        return Ok(());
    };
    require_nonempty("runtime manifest graphics.strategy", &graphics.strategy)?;
    if graphics.strategy != "metal" {
        bail!("host-metal-v1 runtime manifest graphics.strategy must be metal");
    }
    Ok(())
}

fn validate_runtime_artifact_file_full(
    artifact: &RuntimeArtifact,
    path: &Path,
    capture_file_list: bool,
) -> Result<Option<Vec<u8>>> {
    ensure_runtime_artifact_filename(artifact, path)?;
    let metadata = ensure_runtime_artifact_size(artifact, path)?;
    let mut file = fs::File::open(path)?;
    let before = file.metadata()?;
    let actual = sha256_reader(RuntimeProgressReader::new(
        &mut file,
        "runtime_verifying",
        metadata.len(),
    ))?;
    if actual != artifact.sha256.to_ascii_lowercase() {
        bail!(
            "runtime artifact {} sha256 mismatch: manifest {} but got {}",
            artifact.role,
            artifact.sha256,
            actual
        );
    }
    if !capture_file_list {
        return Ok(None);
    }
    // Read the trusted file list from the same descriptor we just hashed,
    // before moving the archive out of staging. The activation verifier still
    // checks the extracted list and every listed file against these bytes.
    file.rewind()?;
    let file_list = host_metal_policy::read_archived_runtime_file_list(&file, path)?;
    let after = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (before.ctime(), before.ctime_nsec()) != (after.ctime(), after.ctime_nsec()) {
            bail!(
                "runtime artifact changed during verification: {}",
                path.display()
            );
        }
    }
    if before.len() != after.len() || before.modified()? != after.modified()? {
        bail!(
            "runtime artifact changed during verification: {}",
            path.display()
        );
    }
    Ok(file_list)
}

fn ensure_runtime_artifact_filename(artifact: &RuntimeArtifact, path: &Path) -> Result<()> {
    if let Some(file_name) = path.file_name().and_then(|name| name.to_str()) {
        if file_name != artifact.filename {
            bail!(
                "runtime artifact {} filename mismatch: manifest {} but got {}",
                artifact.role,
                artifact.filename,
                file_name
            );
        }
    } else {
        bail!("runtime artifact {} path has no filename", artifact.role);
    }
    Ok(())
}

fn ensure_runtime_artifact_size(artifact: &RuntimeArtifact, path: &Path) -> Result<fs::Metadata> {
    let metadata = fs::metadata(path)
        .with_context(|| format!("failed to stat runtime artifact {}", path.display()))?;
    if metadata.len() != artifact.size_bytes {
        bail!(
            "runtime artifact {} size mismatch: manifest {} but got {}",
            artifact.role,
            artifact.size_bytes,
            metadata.len()
        );
    }
    Ok(metadata)
}

fn runtime_artifact_stamp_path(artifact: &RuntimeArtifact, path: &Path) -> Result<PathBuf> {
    let parent = path
        .parent()
        .with_context(|| format!("runtime artifact {} path has no parent", artifact.role))?;
    Ok(parent
        .join(".exevery-verified")
        .join(format!("{}-{}.json", artifact.role, artifact.filename)))
}

fn write_runtime_artifact_stamp(artifact: &RuntimeArtifact, path: &Path) -> Result<()> {
    let metadata = fs::metadata(path)
        .with_context(|| format!("failed to stat runtime artifact {}", path.display()))?;
    write_runtime_artifact_stamp_with_metadata(artifact, path, &metadata)
}

fn write_runtime_artifact_stamp_with_metadata(
    artifact: &RuntimeArtifact,
    path: &Path,
    metadata: &fs::Metadata,
) -> Result<()> {
    let stamp_path = runtime_artifact_stamp_path(artifact, path)?;
    if let Some(parent) = stamp_path.parent() {
        fs::create_dir_all(parent).with_context(|| {
            format!(
                "failed to create runtime artifact stamp dir {}",
                parent.display()
            )
        })?;
    }
    let stamp = RuntimeArtifactVerifiedStamp {
        schema_version: 1,
        role: artifact.role.clone(),
        filename: artifact.filename.clone(),
        size_bytes: artifact.size_bytes,
        sha256: artifact.sha256.to_ascii_lowercase(),
        modified_unix_millis: metadata_modified_unix_millis(metadata)?,
        verified_at_unix_seconds: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("system clock is before unix epoch")?
            .as_secs(),
    };
    let text = serde_json::to_string_pretty(&stamp)?;
    fs::write(&stamp_path, format!("{text}\n")).with_context(|| {
        format!(
            "failed to write runtime artifact stamp {}",
            stamp_path.display()
        )
    })?;
    Ok(())
}

fn metadata_modified_unix_millis(metadata: &fs::Metadata) -> Result<u64> {
    let millis = metadata
        .modified()
        .context("failed to read runtime artifact modified time")?
        .duration_since(UNIX_EPOCH)
        .context("runtime artifact modified time is before unix epoch")?
        .as_millis();
    u64::try_from(millis).context("runtime artifact modified time is too large")
}

fn sha256_file(path: &Path) -> Result<String> {
    let file = fs::File::open(path)
        .with_context(|| format!("failed to open runtime artifact {}", path.display()))?;
    sha256_reader(file)
        .with_context(|| format!("failed to read runtime artifact {}", path.display()))
}

fn sha256_reader(mut source: impl Read) -> Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let n = source.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn require_sha256_hex(role: &str, value: &str) -> Result<()> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("runtime artifact {role} sha256 must be 64 lowercase or uppercase hex characters");
    }
    Ok(())
}

pub(crate) fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    // On APFS, clonefile() clones a whole tree at once and shares its blocks.
    // It needs a destination that does not exist; where it fails (another
    // volume, not APFS), the files are copied one by one.
    if !to.exists() && try_clone_directory(from, to).is_ok() {
        return Ok(());
    }
    copy_dir_recursive(from, to)
}

#[cfg(target_os = "macos")]
fn try_clone_directory(from: &Path, to: &Path) -> Result<()> {
    // clonefile() requires that the destination does not exist.
    clone_file(from, to).map(|_| ())
}

#[cfg(not(target_os = "macos"))]
fn try_clone_directory(_from: &Path, _to: &Path) -> Result<()> {
    bail!("directory clonefile only available on macOS")
}

fn copy_dir_recursive(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to).with_context(|| format!("failed to create {}", to.display()))?;
    for entry in fs::read_dir(from).with_context(|| format!("failed to read {}", from.display()))? {
        let entry = entry?;
        let src = entry.path();
        let dest = to.join(entry.file_name());
        let file_type = fs::symlink_metadata(&src)
            .with_context(|| format!("failed to stat {}", src.display()))?
            .file_type();
        if file_type.is_symlink() {
            copy_symlink(&src, &dest)?;
        } else if file_type.is_dir() {
            copy_dir_recursive(&src, &dest)?;
        } else if file_type.is_file() {
            clone_or_copy_file(&src, &dest).with_context(|| {
                format!(
                    "failed to clone/copy {} to {}",
                    src.display(),
                    dest.display()
                )
            })?;
        }
    }
    Ok(())
}

fn clone_or_copy_file(from: &Path, to: &Path) -> Result<u64> {
    clone_file(from, to).or_else(|_| {
        fs::copy(from, to)
            .with_context(|| format!("failed to copy {} to {}", from.display(), to.display()))
    })
}

#[cfg(target_os = "macos")]
fn clone_file(from: &Path, to: &Path) -> Result<u64> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};

    unsafe extern "C" {
        fn clonefile(
            src: *const std::os::raw::c_char,
            dst: *const std::os::raw::c_char,
            flags: u32,
        ) -> std::os::raw::c_int;
    }

    let src = CString::new(from.as_os_str().as_bytes())
        .with_context(|| format!("invalid source path {}", from.display()))?;
    let dst = CString::new(to.as_os_str().as_bytes())
        .with_context(|| format!("invalid destination path {}", to.display()))?;
    let result = unsafe { clonefile(src.as_ptr(), dst.as_ptr(), 0) };
    if result == 0 {
        Ok(fs::metadata(from)
            .with_context(|| format!("failed to stat {}", from.display()))?
            .len())
    } else {
        Err(std::io::Error::last_os_error())
            .with_context(|| format!("failed to clone {} to {}", from.display(), to.display()))
    }
}

#[cfg(not(target_os = "macos"))]
fn clone_file(_from: &Path, _to: &Path) -> Result<u64> {
    bail!("clonefile is only available on macOS")
}

#[cfg(unix)]
fn copy_symlink(from: &Path, to: &Path) -> Result<()> {
    use std::os::unix::fs::symlink;
    let target = fs::read_link(from)
        .with_context(|| format!("failed to read symlink {}", from.display()))?;
    if to.exists() || fs::symlink_metadata(to).is_ok() {
        fs::remove_file(to).with_context(|| format!("failed to remove {}", to.display()))?;
    }
    symlink(&target, to).with_context(|| {
        format!(
            "failed to copy symlink {} -> {} to {}",
            from.display(),
            target.display(),
            to.display()
        )
    })
}

#[cfg(not(unix))]
fn copy_symlink(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to)
        .with_context(|| format!("failed to copy {} to {}", from.display(), to.display()))?;
    Ok(())
}

fn require_nonempty(field: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        bail!("{field} is required");
    }
    Ok(())
}

fn write_json(value: &serde_json::Value) -> Result<()> {
    serde_json::to_writer(std::io::stdout(), value)?;
    println!();
    Ok(())
}
