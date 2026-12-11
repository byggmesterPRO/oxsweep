//! Ecosystem rules that recognise build artifact directories.
//!
//! A directory only counts as an artifact when its name matches a rule and the
//! rule's marker is present (e.g. `target/` needs a sibling `Cargo.toml`), so a
//! random folder called `build` or `bin` is never offered for deletion.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use rayon::prelude::*;
use serde::Serialize;

use super::tree::{DirectoryTree, NodeId, ROOT};
use super::{ACTIVE_WINDOW, age};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Ecosystem {
    Rust,
    Node,
    Python,
    Jvm,
    Flutter,
    DotNet,
}

impl Ecosystem {
    pub fn label(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Node => "Node",
            Self::Python => "Python",
            Self::Jvm => "JVM",
            Self::Flutter => "Flutter",
            Self::DotNet => ".NET",
        }
    }
}

enum Marker {
    /// A sibling of the artifact with this exact name.
    Sibling(&'static str),
    /// A sibling whose name ends with this extension.
    SiblingExt(&'static str),
    /// A direct child of the artifact with this name.
    Inside(&'static str),
}

struct Rule {
    dir: &'static str,
    eco: Ecosystem,
    /// Any one marker must match; an empty list always matches.
    markers: &'static [Marker],
}

use Ecosystem::*;
use Marker::*;

const CARGO: &[Marker] = &[Sibling("Cargo.toml")];
const MAVEN: &[Marker] = &[Sibling("pom.xml")];
const NPM: &[Marker] = &[Sibling("package.json")];
const VENV: &[Marker] = &[Inside("pyvenv.cfg")];
const TOX: &[Marker] = &[
    Sibling("tox.ini"),
    Sibling("pyproject.toml"),
    Sibling("setup.cfg"),
];
const GRADLE: &[Marker] = &[
    Sibling("build.gradle"),
    Sibling("build.gradle.kts"),
    Sibling("settings.gradle"),
    Sibling("settings.gradle.kts"),
];
const PUB: &[Marker] = &[Sibling("pubspec.yaml")];
const DOTNET: &[Marker] = &[
    SiblingExt(".csproj"),
    SiblingExt(".fsproj"),
    SiblingExt(".vbproj"),
];

const RULES: &[Rule] = &[
    Rule {
        dir: "target",
        eco: Rust,
        markers: CARGO,
    },
    Rule {
        dir: "target",
        eco: Jvm,
        markers: MAVEN,
    },
    Rule {
        dir: "node_modules",
        eco: Node,
        markers: NPM,
    },
    Rule {
        dir: ".next",
        eco: Node,
        markers: NPM,
    },
    Rule {
        dir: ".nuxt",
        eco: Node,
        markers: NPM,
    },
    Rule {
        dir: ".svelte-kit",
        eco: Node,
        markers: NPM,
    },
    Rule {
        dir: ".turbo",
        eco: Node,
        markers: NPM,
    },
    Rule {
        dir: ".parcel-cache",
        eco: Node,
        markers: NPM,
    },
    Rule {
        dir: ".angular",
        eco: Node,
        markers: NPM,
    },
    Rule {
        dir: ".venv",
        eco: Python,
        markers: VENV,
    },
    Rule {
        dir: "venv",
        eco: Python,
        markers: VENV,
    },
    Rule {
        dir: "__pycache__",
        eco: Python,
        markers: &[],
    },
    Rule {
        dir: ".pytest_cache",
        eco: Python,
        markers: &[],
    },
    Rule {
        dir: ".mypy_cache",
        eco: Python,
        markers: &[],
    },
    Rule {
        dir: ".ruff_cache",
        eco: Python,
        markers: &[],
    },
    Rule {
        dir: ".tox",
        eco: Python,
        markers: TOX,
    },
    Rule {
        dir: "build",
        eco: Jvm,
        markers: GRADLE,
    },
    Rule {
        dir: ".gradle",
        eco: Jvm,
        markers: GRADLE,
    },
    Rule {
        dir: "build",
        eco: Flutter,
        markers: PUB,
    },
    Rule {
        dir: ".dart_tool",
        eco: Flutter,
        markers: PUB,
    },
    Rule {
        dir: "bin",
        eco: DotNet,
        markers: DOTNET,
    },
    Rule {
        dir: "obj",
        eco: DotNet,
        markers: DOTNET,
    },
];

impl Marker {
    fn matches(&self, tree: &DirectoryTree, parent: NodeId, dir: NodeId) -> bool {
        match self {
            Sibling(name) => tree.child_named(parent, name).is_some(),
            SiblingExt(ext) => tree
                .children(parent)
                .any(|c| tree.node(c).name.ends_with(ext)),
            Inside(name) => tree.child_named(dir, name).is_some(),
        }
    }
}

/// Returns the ecosystem if `id` is a recognised artifact directory.
pub fn classify(tree: &DirectoryTree, id: NodeId) -> Option<Ecosystem> {
    let node = tree.node(id);
    let parent = node.parent?;
    if !node.is_dir {
        return None;
    }
    RULES
        .iter()
        .find(|r| {
            r.dir == node.name
                && (r.markers.is_empty() || r.markers.iter().any(|m| m.matches(tree, parent, id)))
        })
        .map(|r| r.eco)
}

#[derive(Debug, Clone, Serialize)]
pub struct Artifact {
    #[serde(skip)]
    pub node: NodeId,
    pub path: PathBuf,
    pub project: PathBuf,
    pub ecosystem: Ecosystem,
    pub kind: String,
    /// On-disk size in bytes.
    pub size: u64,
    pub apparent: u64,
    /// Newest mtime among the project's non-artifact files (sources, manifests).
    #[serde(skip)]
    pub project_mtime: Option<SystemTime>,
}

impl Artifact {
    fn new(tree: &DirectoryTree, id: NodeId, ecosystem: Ecosystem) -> Self {
        let node = tree.node(id);
        let project = node.parent.unwrap_or(ROOT);
        Self {
            node: id,
            path: tree.path(id),
            project: tree.path(project),
            ecosystem,
            kind: node.name.clone(),
            size: node.disk,
            apparent: node.apparent,
            project_mtime: project_mtime(tree, project).or(node.newest),
        }
    }

    pub fn age(&self, now: SystemTime) -> Option<Duration> {
        age(now, self.project_mtime)
    }

    /// Project sources changed within the last 24 hours.
    pub fn is_active(&self, now: SystemTime) -> bool {
        self.age(now).is_some_and(|a| a < ACTIVE_WINDOW)
    }

    pub fn is_stale(&self, now: SystemTime, threshold: Duration) -> bool {
        self.age(now).is_some_and(|a| a >= threshold)
    }
}

/// Newest file mtime in the project, ignoring artifact directories so a fresh
/// `cargo build` does not make an abandoned project look active.
fn project_mtime(tree: &DirectoryTree, project: NodeId) -> Option<SystemTime> {
    tree.children(project)
        .filter(|&c| classify(tree, c).is_none())
        .filter_map(|c| tree.node(c).newest)
        .max()
}

/// Finds every artifact directory in the tree, largest first. Artifacts are not
/// descended into, so nested `node_modules` are reported once.
pub fn detect(tree: &DirectoryTree) -> Vec<Artifact> {
    let mut found = Vec::new();
    let mut stack = vec![ROOT];
    while let Some(id) = stack.pop() {
        for child in tree.children(id) {
            if !tree.node(child).is_dir {
                continue;
            }
            match classify(tree, child) {
                Some(eco) => found.push((child, eco)),
                None => stack.push(child),
            }
        }
    }
    let mut artifacts: Vec<Artifact> = found
        .into_par_iter()
        .map(|(id, eco)| Artifact::new(tree, id, eco))
        .collect();
    artifacts.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    artifacts
}

/// Artifacts at least `older_than` old, skipping `[ACTIVE]` projects unless `include_active`.
pub fn stale_artifacts(
    artifacts: &[Artifact],
    now: SystemTime,
    older_than: Duration,
    include_active: bool,
) -> Vec<&Artifact> {
    artifacts
        .iter()
        .filter(|a| a.is_stale(now, older_than) && (include_active || !a.is_active(now)))
        .collect()
}
