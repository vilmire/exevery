//! The active history lives beside the C: drive, outside the cloned tree.
//! An environment moved by an older version can also have snapshots on the Mac.
use super::*;
use crate::instance::InstanceRecord;
use sha2::{Digest, Sha256};

pub(crate) struct History {
    pub(super) root: PathBuf,
    pub(super) legacy: Option<PathBuf>,
    pub(super) instance_id: String,
}

pub(crate) fn external_history(parent: &Path, record: &InstanceRecord) -> PathBuf {
    // Use the same identity as the prefix owner. A reinstall with the same
    // instance name must never inherit another installation's backups.
    let identity = format!("{}\0{}", record.instance_id, record.created_at);
    parent.join(format!(
        ".exevery-snapshots-{:x}",
        Sha256::digest(identity.as_bytes())
    ))
}

pub(super) fn check_root(root: &Path) -> Result<()> {
    match fs::symlink_metadata(root) {
        Ok(m) if m.is_dir() => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        _ => bail!("{ERR_INVALID}: unsafe snapshot directory"),
    }
}

impl History {
    pub(crate) fn open(instance: &Path) -> Result<Self> {
        let record = crate::instance::read_instance(instance)?;
        let local = instance.join("backups");
        check_root(&local)?;
        let (root, legacy) = if record
            .prefix_path_override
            .as_deref()
            .is_some_and(|p| !p.trim().is_empty())
        {
            let prefix = instance_prefix(instance)?;
            let parent = prefix.parent().context("Missing prefix parent")?;
            let root = external_history(parent, &record);
            check_root(&root)?;
            if is_real_dir(&root) {
                anyhow::ensure!(
                    clone_capable(&prefix, &root),
                    "{ERR_UNSUPPORTED}: snapshot volume changed"
                );
            }
            (root, Some(local))
        } else {
            (local, None)
        };
        Ok(Self {
            root,
            legacy,
            instance_id: instance_id_of(instance),
        })
    }

    pub(super) fn ensure_root(&self) -> Result<()> {
        if !is_real_dir(&self.root) {
            fs::create_dir(&self.root)?;
        }
        Ok(())
    }

    pub(super) fn roots(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(self.root.as_path()).chain(self.legacy.as_deref())
    }

    pub(super) fn entry(&self, id: &str) -> Result<PathBuf> {
        validate_snapshot_id(id)?;
        let mut found = None;
        for root in self.roots() {
            let dir = root.join(id);
            match fs::symlink_metadata(&dir) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
                Ok(m) => anyhow::ensure!(m.is_dir(), "{ERR_INVALID}: invalid snapshot folder"),
            }
            anyhow::ensure!(found.is_none(), "{ERR_INVALID}: duplicate snapshot id");
            self.read_meta(&dir).context("Read snapshot metadata")?;
            found = Some(dir);
        }
        found.with_context(|| format!("{ERR_NOT_FOUND}: no snapshot {id:?} for this app"))
    }

    pub(super) fn read_meta(&self, dir: &Path) -> Result<SnapshotMeta> {
        let path = dir.join(SNAPSHOT_META);
        anyhow::ensure!(
            fs::symlink_metadata(&path)?.is_file(),
            "{ERR_INVALID}: unsafe snapshot metadata"
        );
        let meta: SnapshotMeta = serde_json::from_slice(&fs::read(path)?)?;
        validate_snapshot_id(&meta.id)?;
        // Only version 1 predates the inventory. Never fall back to a
        // counts-only restore if a newer record has lost its digest.
        let valid_inventory = match meta.schema_version {
            1 => meta.sequence.is_none() && meta.tree_digest.is_none(),
            2 => {
                meta.sequence.is_some()
                    && meta.tree_digest.as_ref().is_some_and(|digest| {
                        digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
                    })
            }
            _ => false,
        };
        anyhow::ensure!(valid_inventory, "{ERR_INVALID}: invalid snapshot inventory");
        anyhow::ensure!(
            meta.instance_id == self.instance_id
                && dir.file_name().and_then(|n| n.to_str()) == Some(&meta.id),
            "{ERR_INVALID}: snapshot identity mismatch"
        );
        Ok(meta)
    }

    pub(super) fn metas(&self) -> Result<Vec<SnapshotMeta>> {
        let mut out = Vec::new();
        for root in self.roots() {
            if !is_real_dir(root) {
                continue;
            }
            for entry in fs::read_dir(root)? {
                let entry = entry?;
                if !entry.file_type()?.is_dir()
                    || entry.file_name().to_string_lossy().starts_with('.')
                {
                    continue;
                }
                if let Ok(meta) = self.read_meta(&entry.path()) {
                    out.push(meta);
                }
            }
        }
        out.sort_by(|a, b| b.order().cmp(&a.order()).then_with(|| b.id.cmp(&a.id)));
        Ok(out)
    }

    // Wall time remains available for display, even after a clock correction.
    pub(super) fn next_sequence(&self, now: u64) -> Result<u64> {
        match self.metas()?.first() {
            None => Ok(now),
            Some(last) => Ok(now.max(
                last.order()
                    .checked_add(1)
                    .context("Snapshot sequence exhausted")?,
            )),
        }
    }

    pub(super) fn last_auto(&self) -> Option<serde_json::Value> {
        self.roots().find_map(|dir| {
            let file = dir.join(LAST_AUTO);
            if !fs::symlink_metadata(&file).ok()?.is_file() {
                return None;
            }
            serde_json::from_slice(&fs::read(file).ok()?).ok()
        })
    }
}
