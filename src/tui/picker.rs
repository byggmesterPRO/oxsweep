//! "Open folder" box: type or browse to another directory to scan.

use std::path::{Path, PathBuf, is_separator};
use std::{fs, path};

#[derive(Debug, Clone)]
pub struct Picker {
    /// Typed path: the folder being listed, then an optional name filter.
    pub input: String,
    /// Subfolders of the typed folder that match the filter.
    pub entries: Vec<String>,
    pub selected: Option<usize>,
    pub error: Option<String>,
    /// Folder that relative input is resolved against.
    base: PathBuf,
}

impl Picker {
    pub fn new(current: &Path) -> Self {
        let mut picker = Self {
            input: String::new(),
            entries: Vec::new(),
            selected: None,
            error: None,
            base: current.to_path_buf(),
        };
        picker.set_input(with_separator(current.to_path_buf()));
        picker
    }

    fn set_input(&mut self, input: String) {
        self.input = input;
        self.selected = None;
        self.error = None;
        let (dir, filter) = self.split();
        let filter = filter.to_lowercase();
        self.entries = if self.input.is_empty() {
            drives()
        } else {
            fs::read_dir(self.base.join(dir))
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|name| name.to_lowercase().starts_with(&filter))
                .collect()
        };
        self.entries.sort_by_cached_key(|name| name.to_lowercase());
    }

    /// Splits the input after its last separator.
    fn split(&self) -> (&str, &str) {
        let end = self.input.rfind(is_separator).map_or(0, |i| i + 1);
        self.input.split_at(end)
    }

    fn highlighted(&self) -> Option<PathBuf> {
        let name = self.entries.get(self.selected?)?;
        Some(self.base.join(self.split().0).join(name))
    }

    pub fn push(&mut self, c: char) {
        let mut input = std::mem::take(&mut self.input);
        // Quotes come along with "Copy as path" in Windows Explorer.
        if c != '"' {
            input.push(c);
        }
        self.set_input(input);
    }

    pub fn pop(&mut self) {
        let mut input = std::mem::take(&mut self.input);
        input.pop();
        self.set_input(input);
    }

    pub fn move_selection(&mut self, delta: isize) {
        let next = self.selected.map_or(-1, |i| i as isize) + delta;
        let last = self.entries.len() as isize - 1;
        self.selected = (next >= 0 && last >= 0).then(|| next.min(last) as usize);
    }

    pub fn open_highlighted(&mut self) {
        if let Some(dir) = self.highlighted() {
            self.set_input(with_separator(dir));
        }
    }

    /// Goes to the parent folder; above a drive root this lists the drives.
    pub fn up(&mut self) {
        if self.input.is_empty() {
            return;
        }
        let dir = self.base.join(self.split().0);
        let parent = match dir.parent() {
            Some(parent) => with_separator(parent.to_path_buf()),
            None if cfg!(windows) => String::new(),
            None => with_separator(dir),
        };
        self.set_input(parent);
    }

    /// The folder to scan: the highlighted one, else the typed path.
    pub fn target(&mut self) -> Option<PathBuf> {
        let dir = match self.highlighted() {
            Some(dir) => dir,
            None if self.input.is_empty() => return None,
            None => self.base.join(&self.input),
        };
        match path::absolute(&dir) {
            Ok(dir) if dir.is_dir() => Some(dir),
            _ => {
                self.error = Some(format!("Not a folder: {}", dir.display()));
                None
            }
        }
    }
}

fn with_separator(mut dir: PathBuf) -> String {
    dir.push("");
    dir.display().to_string()
}

/// Drive roots on Windows; other systems have a single root and never ask.
fn drives() -> Vec<String> {
    ('A'..='Z')
        .map(|letter| format!("{letter}:\\"))
        .filter(|drive| cfg!(windows) && Path::new(drive).exists())
        .collect()
}
