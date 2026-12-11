//! Discovery of global developer and AI caches.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct CacheEntry {
    pub name: String,
    pub path: PathBuf,
    /// On-disk size in bytes.
    pub size: u64,
    pub apparent: u64,
    pub items: u64,
    #[serde(skip)]
    pub newest: Option<SystemTime>,
}

/// Known cache locations that exist on this machine, deduplicated.
pub fn candidates() -> Vec<(&'static str, PathBuf)> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let cache = dirs::cache_dir().unwrap_or_else(|| home.join(".cache"));
    candidates_in(&home, &cache)
        .into_iter()
        .filter(|(_, p)| p.is_dir())
        .collect()
}

/// Candidate cache paths for a given home and platform cache directory.
/// `cache` is `~/.cache` on Linux, `~/Library/Caches` on macOS and
/// `%LOCALAPPDATA%` on Windows; tools that hard-code `~/.cache` are listed too.
pub fn candidates_in(home: &Path, cache: &Path) -> Vec<(&'static str, PathBuf)> {
    let env_or = |var: &str, default: PathBuf| {
        std::env::var_os(var)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or(default)
    };
    let xdg = home.join(".cache");
    let cargo = env_or("CARGO_HOME", home.join(".cargo"));
    let gopath = env_or("GOPATH", home.join("go"));
    let hf = env_or("HF_HOME", xdg.join("huggingface"));

    let list = vec![
        ("Cargo registry cache", cargo.join("registry").join("cache")),
        ("Cargo registry sources", cargo.join("registry").join("src")),
        ("Cargo git checkouts", cargo.join("git").join("checkouts")),
        ("npm cache", home.join(".npm").join("_cacache")),
        ("npm cache", cache.join("npm-cache")),
        ("pnpm store", home.join(".pnpm-store")),
        ("pnpm store", home.join(".local/share/pnpm/store")),
        ("pnpm store", home.join("Library/pnpm/store")),
        ("pnpm store", cache.join("pnpm").join("store")),
        ("Yarn cache", cache.join("yarn")),
        ("Yarn cache", cache.join("Yarn").join("Cache")),
        ("pip cache", cache.join("pip")),
        ("pip cache", xdg.join("pip")),
        ("uv cache", cache.join("uv")),
        ("uv cache", xdg.join("uv")),
        ("Gradle caches", home.join(".gradle").join("caches")),
        ("Maven repository", home.join(".m2").join("repository")),
        (
            "Go module cache",
            gopath.join("pkg").join("mod").join("cache"),
        ),
        ("Go build cache", cache.join("go-build")),
        ("Hugging Face hub", hf.join("hub")),
        ("PyTorch hub", xdg.join("torch")),
        ("Playwright browsers", cache.join("ms-playwright")),
        ("Playwright browsers", xdg.join("ms-playwright")),
    ];
    let mut seen = HashSet::new();
    list.into_iter()
        .filter(|(_, p)| seen.insert(p.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_are_unique_and_rooted() {
        let home = Path::new("/home/u");
        let list = candidates_in(home, &home.join(".cache"));
        let unique: HashSet<_> = list.iter().map(|(_, p)| p).collect();
        assert_eq!(unique.len(), list.len());
        assert!(list.iter().any(|(n, _)| *n == "uv cache"));
    }
}
