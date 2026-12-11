//! Arena-based directory tree with live recursive totals.
//!
//! Nodes are appended while the scanner streams entries; every insert
//! propagates size, item count and newest mtime up to the root, so the tree is
//! consistent at any moment and never needs a separate aggregation pass.

use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

pub type NodeId = usize;

/// Id of the scan root.
pub const ROOT: NodeId = 0;

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub is_dir: bool,
    /// Recursive apparent size: sum of file lengths.
    pub apparent: u64,
    /// Recursive allocated size on disk (equals apparent where the OS reports no blocks).
    pub disk: u64,
    /// Recursive number of descendants (files and directories).
    pub items: u64,
    /// This entry's own modification time.
    pub mtime: Option<SystemTime>,
    /// Newest file modification time in this subtree.
    pub newest: Option<SystemTime>,
    pub removed: bool,
}

#[derive(Debug, Clone)]
pub struct DirectoryTree {
    root: PathBuf,
    nodes: Vec<Node>,
}

impl DirectoryTree {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let name = root.to_string_lossy().into_owned();
        Self {
            root,
            nodes: vec![Node {
                name,
                parent: None,
                children: Vec::new(),
                is_dir: true,
                apparent: 0,
                disk: 0,
                items: 0,
                mtime: None,
                newest: None,
                removed: false,
            }],
        }
    }

    pub fn root_path(&self) -> &Path {
        &self.root
    }

    /// Number of nodes ever inserted, including the root and removed nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// True when the root has no entries.
    pub fn is_empty(&self) -> bool {
        self.nodes[ROOT].children.is_empty()
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }

    /// Appends an entry under `parent` and propagates its totals to every ancestor.
    pub fn add(
        &mut self,
        parent: NodeId,
        name: String,
        is_dir: bool,
        apparent: u64,
        disk: u64,
        mtime: Option<SystemTime>,
    ) -> NodeId {
        let id = self.nodes.len();
        let newest = if is_dir { None } else { mtime };
        self.nodes.push(Node {
            name,
            parent: Some(parent),
            children: Vec::new(),
            is_dir,
            apparent,
            disk,
            items: 0,
            mtime,
            newest,
            removed: false,
        });
        self.nodes[parent].children.push(id);
        let mut cur = Some(parent);
        while let Some(p) = cur {
            let n = &mut self.nodes[p];
            n.apparent += apparent;
            n.disk += disk;
            n.items += 1;
            n.newest = n.newest.max(newest);
            cur = n.parent;
        }
        id
    }

    /// Live children of `id`.
    pub fn children(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes[id]
            .children
            .iter()
            .copied()
            .filter(|&c| !self.nodes[c].removed)
    }

    pub fn child_named(&self, id: NodeId, name: &str) -> Option<NodeId> {
        self.children(id).find(|&c| self.nodes[c].name == name)
    }

    /// Absolute path of a node.
    pub fn path(&self, id: NodeId) -> PathBuf {
        let mut parts = Vec::new();
        let mut cur = id;
        while let Some(parent) = self.nodes[cur].parent {
            parts.push(self.nodes[cur].name.as_str());
            cur = parent;
        }
        let mut path = self.root.clone();
        path.extend(parts.iter().rev());
        path
    }

    /// Looks up a live node by absolute path.
    pub fn find(&self, path: &Path) -> Option<NodeId> {
        let rel = path.strip_prefix(&self.root).ok()?;
        let mut cur = ROOT;
        for comp in rel.components() {
            match comp {
                Component::Normal(name) => cur = self.child_named(cur, &name.to_string_lossy())?,
                Component::CurDir => {}
                _ => return None,
            }
        }
        Some(cur)
    }

    /// True if neither the node nor any ancestor has been removed.
    pub fn is_live(&self, id: NodeId) -> bool {
        let mut cur = Some(id);
        while let Some(c) = cur {
            if self.nodes[c].removed {
                return false;
            }
            cur = self.nodes[c].parent;
        }
        true
    }

    /// Detaches a subtree and subtracts its totals from every ancestor.
    /// Returns the freed on-disk size, or `None` for the root or an already removed node.
    pub fn remove(&mut self, id: NodeId) -> Option<u64> {
        if id == ROOT || !self.is_live(id) {
            return None;
        }
        let node = &mut self.nodes[id];
        node.removed = true;
        let (apparent, disk, items) = (node.apparent, node.disk, node.items + 1);
        let parent = node.parent?;
        self.nodes[parent].children.retain(|&c| c != id);
        // shortcut: ancestors keep their previous `newest` mtime; a rescan refreshes it.
        let mut cur = Some(parent);
        while let Some(p) = cur {
            let n = &mut self.nodes[p];
            n.apparent = n.apparent.saturating_sub(apparent);
            n.disk = n.disk.saturating_sub(disk);
            n.items = n.items.saturating_sub(items);
            cur = n.parent;
        }
        Some(disk)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_propagate_and_remove_subtracts() {
        let mut t = DirectoryTree::new("/r");
        let a = t.add(ROOT, "a".into(), true, 0, 0, None);
        let f = t.add(a, "f".into(), false, 10, 4096, None);
        t.add(ROOT, "g".into(), false, 5, 4096, None);
        assert_eq!(t.node(ROOT).apparent, 15);
        assert_eq!(t.node(ROOT).items, 3);
        assert_eq!(t.find(Path::new("/r/a/f")), Some(f));
        assert_eq!(t.path(f), PathBuf::from("/r/a/f"));
        assert_eq!(t.remove(a), Some(4096));
        assert_eq!(t.node(ROOT).apparent, 5);
        assert_eq!(t.node(ROOT).items, 1);
        assert!(!t.is_live(f));
        assert_eq!(t.find(Path::new("/r/a/f")), None);
        assert_eq!(t.remove(ROOT), None);
    }
}
