//! Capture names, types, sizes and link destinations during the space check.
//! Bound extra reads on automatic backups to small user files and root settings.
use super::*;
use sha2::{Digest, Sha256};
use std::{io::Read, os::unix::fs::OpenOptionsExt};

struct Inventory {
    stats: Stats,
    hash: Sha256,
    remaining: u64,
}

impl Inventory {
    fn path(&mut self, path: &Path) {
        let bytes = path.as_os_str().as_encoded_bytes();
        self.hash.update((bytes.len() as u64).to_le_bytes());
        self.hash.update(bytes);
    }

    fn visit(&mut self, dir: &Path, rel: &Path, plan: &Plan) -> Result<()> {
        let mut entries = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_cached_key(|entry| entry.file_name());
        for entry in entries {
            let child = rel.join(entry.file_name());
            if plan.excluded.contains(&child) {
                continue;
            }
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)?;
            if meta.is_symlink() {
                self.stats.symlinks += 1;
                self.hash.update(b"L");
                self.path(&child);
                self.path(&fs::read_link(path)?);
            } else if meta.is_dir() {
                self.stats.dirs += 1;
                self.hash.update(b"D");
                self.path(&child);
                self.visit(&path, &child, plan)?;
            } else if meta.is_file() {
                self.stats.files += 1;
                self.stats.bytes += meta.len();
                self.hash.update(b"F");
                self.path(&child);
                self.hash.update(meta.len().to_le_bytes());
                if (rel.as_os_str().is_empty() || rel.starts_with("drive_c/users"))
                    && meta.len() <= self.remaining.min(256 * 1024)
                    && meta.len() != 0
                {
                    let mut input = fs::OpenOptions::new()
                        .read(true)
                        .custom_flags(libc::O_NOFOLLOW)
                        .open(path)?;
                    let mut buf = vec![0; meta.len() as usize];
                    input.read_exact(&mut buf)?;
                    self.hash.update(buf);
                    self.remaining -= meta.len();
                }
            }
        }
        Ok(())
    }
}

pub(super) fn inventory(prefix: &Path, plan: &Plan) -> Result<(Stats, String)> {
    let mut tree = Inventory {
        stats: Stats::default(),
        hash: Sha256::new(),
        remaining: 16 * 1024 * 1024,
    };
    tree.visit(prefix, Path::new(""), plan)?;
    Ok((tree.stats, format!("{:x}", tree.hash.finalize())))
}

impl SnapshotMeta {
    pub(super) fn order(&self) -> u64 {
        self.sequence.unwrap_or(self.created_at_unix)
    }

    pub(super) fn verify(&self, prefix: &Path) -> Result<Stats> {
        let (stats, digest) = inventory(prefix, &Plan::new(&[]))?;
        anyhow::ensure!(
            self.file_count == stats.files
                && self.dir_count == stats.dirs
                && self.symlink_count == stats.symlinks
                && self.bytes == stats.bytes
                && self.tree_digest.as_ref().is_none_or(|d| d == &digest),
            "{ERR_INVALID}: snapshot content changed"
        );
        Ok(stats)
    }
}
