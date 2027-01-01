//! Stage and verify every snapshot before switching the instance record.
//! Only entries belonging to this instance are retired. Unknown files and
//! interrupted backups are never swept up with the old environment.
use super::*;
use crate::container::prefix_move::{copy_verified, rebase_internal_links, rename_exclusive};
use std::os::unix::fs::MetadataExt;

struct Item {
    source: PathBuf,
    original: fs::Metadata,
    staged: PathBuf,
    copied: fs::Metadata,
    destination: PathBuf,
}

fn matches(path: &Path, expected: &fs::Metadata) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.dev() == expected.dev()
            && m.ino() == expected.ino()
            && m.file_type() == expected.file_type()
    })
}

pub(crate) struct Transfer {
    target: PathBuf,
    items: Vec<Item>,
    committed: bool,
}

impl Transfer {
    pub(crate) fn prepare(
        instance: &Path,
        target: PathBuf,
        stage: &Path,
        sources: [&Path; 3],
    ) -> Result<Self> {
        let history = History::open(instance)?;
        history::check_root(&target)?;
        let work = stage.join("history");
        fs::create_dir(&work)?;
        let mut items = Vec::new();
        for root in history.roots() {
            // Older releases kept history on this Mac after moving a prefix.
            // When moving back, those entries are already at their destination.
            if root == target || !is_real_dir(root) {
                continue;
            }
            for entry in fs::read_dir(root)? {
                let entry = entry?;
                let source = entry.path();
                let name = entry.file_name();
                let auto = name == LAST_AUTO;
                let original = fs::symlink_metadata(&source)?;
                if auto {
                    // The active volume's status supersedes a legacy Mac status.
                    if root != history.root && history.root.join(LAST_AUTO).try_exists()? {
                        continue;
                    }
                    anyhow::ensure!(original.is_file(), "{ERR_INVALID}: unsafe snapshot status");
                } else {
                    if name.to_string_lossy().starts_with('.') || !original.is_dir() {
                        continue;
                    }
                    if !fs::symlink_metadata(source.join(SNAPSHOT_META)).is_ok() {
                        continue;
                    }
                    let meta = history.read_meta(&source)?;
                    anyhow::ensure!(
                        history.entry(&meta.id)? == source
                            && is_real_dir(&source.join(SNAPSHOT_PREFIX_DIR)),
                        "{ERR_INVALID}: incomplete snapshot"
                    );
                }
                let destination = target.join(&name);
                let staged = work.join(&name);
                if auto {
                    fs::copy(&source, &staged)?;
                    anyhow::ensure!(
                        fs::read(&source)? == fs::read(&staged)?,
                        "Snapshot status copy failed"
                    );
                } else {
                    copy_verified(&source, &staged)?;
                    let prefix = staged.join(SNAPSHOT_PREFIX_DIR);
                    let mut meta = history.read_meta(&staged)?;
                    meta.verify(&prefix)?;
                    rebase_internal_links(&prefix, sources, 0)?;
                    if meta.tree_digest.is_some() {
                        // Rebasing changes the link destinations in the inventory.
                        meta.tree_digest = Some(inventory(&prefix, &Plan::new(&[]))?.1);
                        write_meta(&staged, &meta)?;
                    }
                }
                let copied = fs::symlink_metadata(&staged)?;
                items.push(Item {
                    source,
                    original,
                    staged,
                    copied,
                    destination,
                });
            }
        }
        Ok(Self {
            target,
            items,
            committed: false,
        })
    }

    pub(crate) fn publish(&self) -> Result<()> {
        if self.items.is_empty() {
            return Ok(());
        }
        if !is_real_dir(&self.target) {
            fs::create_dir(&self.target)?;
        }
        for item in &self.items {
            anyhow::ensure!(
                matches(&item.source, &item.original),
                "Snapshot source changed"
            );
            if item.copied.is_file() && item.destination.try_exists()? {
                // The only loose file is the last-auto status. Replace the
                // older Mac status only after the instance switch succeeds.
                anyhow::ensure!(
                    fs::symlink_metadata(&item.destination)?.is_file(),
                    "Unsafe snapshot status"
                );
                continue;
            }
            rename_exclusive(&item.staged, &item.destination)
                .context("Publish verified snapshot")?;
        }
        anyhow::ensure!(self.ready(), "Snapshot destination changed");
        Ok(())
    }

    fn ready(&self) -> bool {
        self.items.iter().all(|item| {
            matches(&item.destination, &item.copied)
                || (item.copied.is_file() && matches(&item.staged, &item.copied))
        })
    }

    pub(crate) fn commit(&mut self) {
        self.committed = true;
        for item in &self.items {
            if item.copied.is_file()
                && matches(&item.staged, &item.copied)
                && fs::symlink_metadata(&item.destination).is_ok_and(|m| m.is_file())
            {
                let _ = fs::rename(&item.staged, &item.destination);
            }
        }
    }

    pub(crate) fn retire(&self) -> bool {
        if !self.items.iter().all(|item| {
            matches(&item.destination, &item.copied) && matches(&item.source, &item.original)
        }) {
            return false;
        }
        let mut done = true;
        for item in &self.items {
            if remove_tree(&item.source).is_err() {
                done = false;
            }
        }
        done
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        for item in &self.items {
            if matches(&item.destination, &item.copied) {
                let _ = rename_exclusive(&item.destination, &item.staged);
            }
        }
    }
}
