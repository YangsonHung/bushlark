use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use gpui_kit::{App, Global};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq)]
pub enum BlameColor {
    #[default]
    Revision,
    Author,
    Off,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq)]
pub enum BlameName {
    #[default]
    Full,
    First,
    Last,
    Initials,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub chinese: bool,
    pub theme: String,
    pub editor_theme: String,
    pub fonts: [String; 6],
    pub detached: bool,
    pub unified: bool,
    pub wrap: bool,
    pub hide_numbers: bool,
    pub expand_context: bool,
    pub staging: bool,
    pub bottom_log: bool,
    pub flat_files: bool,
    pub hide_hash: bool,
    pub hide_author: bool,
    pub hide_date: bool,
    pub blame_color: BlameColor,
    pub blame_name: BlameName,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Recent {
    pub path: PathBuf,
    pub branch: String,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct RepositoryPrefs {
    pub bookmarks: BTreeSet<String>,
    pub favorites: BTreeSet<String>,
    pub lists: BTreeMap<String, BTreeSet<String>>,
    pub active_list: Option<String>,
    pub default_files: BTreeSet<String>,
    pub messages: Vec<String>,
}

impl RepositoryPrefs {
    pub fn list_for(&self, path: &str) -> Option<&str> {
        self.lists
            .iter()
            .find(|(_, files)| files.contains(path))
            .map(|(name, _)| name.as_str())
    }

    pub fn reconcile_lists(&mut self, files: &[bushlark_core::ChangedFile]) -> bool {
        if self.lists.is_empty() && self.active_list.is_none() && self.default_files.is_empty() {
            return false;
        }
        let tracked = files
            .iter()
            .filter(|file| file.worktree_status != '?')
            .map(|file| file.path.as_str())
            .collect::<BTreeSet<_>>();
        let mut changed = false;
        for paths in self.lists.values_mut().chain([&mut self.default_files]) {
            let previous = paths.len();
            paths.retain(|path| tracked.contains(path.as_str()));
            changed |= previous != paths.len();
        }
        if let Some(active) = &self.active_list {
            if !self.lists.contains_key(active) {
                self.active_list = None;
                self.default_files.clear();
                return true;
            }
            let new = tracked
                .into_iter()
                .filter(|path| !self.default_files.contains(*path) && self.list_for(path).is_none())
                .map(str::to_owned)
                .collect::<Vec<_>>();
            if !new.is_empty() {
                self.lists.get_mut(active).unwrap().extend(new);
                changed = true;
            }
        }
        changed
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub preferences: Preferences,
    pub recent: Vec<Recent>,
    pub repositories: BTreeMap<PathBuf, RepositoryPrefs>,
    #[serde(skip)]
    pub load_error: Option<String>,
}

impl Global for Settings {}

pub fn data_dir() -> PathBuf {
    #[cfg(feature = "driver")]
    if let Some(path) = std::env::var_os("BUSHLARK_TEST_HOME") {
        return path.into();
    }
    PathBuf::from(std::env::var_os("HOME").expect("macOS home directory"))
        .join("Library/Application Support/com.yangsonhung.bushlark")
}

impl Settings {
    pub fn load() -> Self {
        let path = data_dir().join("settings.json");
        match fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data).unwrap_or_else(|e| Self {
                load_error: Some(format!("{}: {e}", path.display())),
                ..Self::default()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => Self {
                load_error: Some(e.to_string()),
                ..Self::default()
            },
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        if let Some(error) = &self.load_error {
            return Err(std::io::Error::other(error.clone()));
        }
        let dir = data_dir();
        fs::create_dir_all(&dir)?;
        let temporary = dir.join(format!("settings-{}.tmp", std::process::id()));
        fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temporary, dir.join("settings.json"))
    }

    pub fn remember(&mut self, path: &Path, branch: String) {
        self.recent.retain(|repo| repo.path != path);
        self.recent.insert(
            0,
            Recent {
                path: path.to_owned(),
                branch,
            },
        );
        self.repositories.entry(path.to_path_buf()).or_default();
    }
}

pub fn prefs(cx: &App) -> &Preferences {
    &cx.global::<Settings>().preferences
}

pub type Translate = fn(&'static str, &'static str) -> &'static str;

pub fn language(cx: &App) -> Translate {
    if prefs(cx).chinese {
        |_, chinese| chinese
    } else {
        |english, _| english
    }
}
