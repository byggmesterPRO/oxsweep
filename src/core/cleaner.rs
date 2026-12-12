//! Deletion engine: OS Trash by default, permanent removal on request.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;

use super::tree::DirectoryTree;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DeleteMode {
    /// Move to the OS Trash / Recycle Bin (reversible).
    Trash,
    /// `remove_dir_all` / `remove_file` (irreversible).
    Permanent,
}

#[derive(Debug, Error)]
pub enum CleanError {
    #[error("refusing to delete protected path {0}")]
    Protected(PathBuf),
    #[error("move to trash failed: {0}")]
    Trash(#[from] trash::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Default, Serialize)]
pub struct CleanReport {
    /// Removed paths with the on-disk bytes each freed.
    pub removed: Vec<(PathBuf, u64)>,
    pub freed: u64,
    pub failed: Vec<(PathBuf, String)>,
}

/// Deletes one path. Filesystem roots and the home directory are refused.
pub fn delete_path(path: &Path, mode: DeleteMode) -> Result<(), CleanError> {
    let is_home = dirs::home_dir().is_some_and(|h| h == path);
    if path.parent().is_none() || path.as_os_str().is_empty() || is_home {
        return Err(CleanError::Protected(path.to_path_buf()));
    }
    match mode {
        DeleteMode::Trash => trash::delete(path)?,
        DeleteMode::Permanent => {
            if fs::symlink_metadata(path)?.is_dir() {
                fs::remove_dir_all(path)?;
            } else {
                fs::remove_file(path)?;
            }
        }
    }
    Ok(())
}

/// Deletes `targets` (path, expected size) and detaches them from `tree`, so
/// all totals are correct immediately.
pub fn clean(
    tree: &mut DirectoryTree,
    targets: &[(PathBuf, u64)],
    mode: DeleteMode,
) -> CleanReport {
    let mut report = delete_all(targets, mode, |_, _| {});
    detach(tree, &mut report);
    report
}

/// Deletes `targets` on disk, reporting each path and its index before it
/// starts. Paths nested inside another target are skipped because their parent
/// already covers them. Needs no tree, so it can run on a background thread;
/// follow it with [`detach`].
pub fn delete_all(
    targets: &[(PathBuf, u64)],
    mode: DeleteMode,
    mut on_start: impl FnMut(usize, &Path),
) -> CleanReport {
    let mut sorted: Vec<&(PathBuf, u64)> = targets.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut report = CleanReport::default();
    let mut last: Option<&Path> = None;
    for (index, (path, size)) in sorted.into_iter().enumerate() {
        if last.is_some_and(|l| path.starts_with(l)) {
            continue;
        }
        on_start(index, path);
        match delete_path(path, mode) {
            Ok(()) => {
                report.freed += size;
                report.removed.push((path.clone(), *size));
                last = Some(path);
            }
            Err(e) => report.failed.push((path.clone(), e.to_string())),
        }
    }
    report
}

/// Removes the deleted paths from `tree` and replaces the expected sizes in
/// `report` with the ones the tree measured.
pub fn detach(tree: &mut DirectoryTree, report: &mut CleanReport) {
    report.freed = 0;
    for (path, freed) in &mut report.removed {
        if let Some(measured) = tree.find(path).and_then(|id| tree.remove(id)) {
            *freed = measured;
        }
        report.freed += *freed;
    }
}
