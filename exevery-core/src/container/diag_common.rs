use super::*;

pub const DEFAULT_DIAGNOSE_MAX_LINES: usize = 20_000;

pub(super) const MAX_DIAGNOSE_LOG_READ_BYTES: u64 = 64 * 1024 * 1024;
pub(super) const MAX_DIAGNOSIS_ENTRIES: usize = 200;
pub(super) const MAX_DIAGNOSIS_SAMPLES: usize = 20;

/// Canonical form of `path` when it resolves (symlinks included) inside one of `roots`.
pub(super) fn confine_to_roots(path: &Path, roots: &[&Path]) -> Option<PathBuf> {
    let real = fs::canonicalize(path).ok()?;
    roots
        .iter()
        .filter_map(|r| fs::canonicalize(r).ok())
        .any(|r| real.starts_with(&r))
        .then_some(real)
}

pub(super) fn truncate_for_report(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim_end();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}
