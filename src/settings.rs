mod locale;
mod panel;
mod project;

pub use locale::{Locale, Translate};
pub(crate) use panel::{Page, show};
pub use project::ProjectState;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use gpui_kit::component::{WindowExt, notification::Notification};
use gpui_kit::{AnyWindowHandle, App, Global, Window};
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

impl BlameColor {
    pub fn options(tr: Translate) -> [(&'static str, Self); 3] {
        [
            (
                tr("Color by revision order", "按提交顺序着色"),
                Self::Revision,
            ),
            (tr("Color by author", "按作者着色"), Self::Author),
            (tr("Hide colors", "隐藏颜色"), Self::Off),
        ]
    }
}

impl BlameName {
    pub fn options(tr: Translate) -> [(&'static str, Self); 4] {
        [
            (tr("Full name", "全名"), Self::Full),
            (tr("First name", "名"), Self::First),
            (tr("Last name", "姓"), Self::Last),
            (tr("Initials", "姓名首字母"), Self::Initials),
        ]
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[serde(
        alias = "vscode-light",
        alias = "intellij-light",
        alias = "github-light",
        alias = "catppuccin-latte",
        alias = "rose-pine-dawn",
        alias = "solarized-light"
    )]
    Light,
    #[default]
    #[serde(other)]
    Dark,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct ColorOverrides {
    pub accent: Option<u32>,
    pub background: Option<u32>,
    pub foreground: Option<u32>,
    pub added: Option<u32>,
    pub removed: Option<u32>,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OpenProject {
    #[default]
    Ask,
    NewWindow,
    ThisWindow,
}

#[derive(Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Preferences {
    #[serde(alias = "chinese", deserialize_with = "locale::read_locale")]
    pub locale: Locale,
    pub keymap: crate::shortcuts::Preset,
    pub open_project: OpenProject,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_page: Option<panel::Page>,
    pub theme: Appearance,
    pub solid_window: bool,
    dark_colors: ColorOverrides,
    light_colors: ColorOverrides,
    pub fonts: [String; 6],
    pub detached: bool,
    pub unified: bool,
    pub wrap: bool,
    pub hide_numbers: bool,
    pub expand_context: bool,
    pub staging: bool,
    pub bottom_log: bool,
    pub flat_changes: bool,
    pub group_by_stage: bool,
    pub mix_untracked: bool,
    pub preview_diff: bool,
    pub flat_files: bool,
    pub open_files_on_single_click: bool,
    pub hide_project_root_path: bool,
    pub hide_project_file_icons: bool,
    pub sort_project_by_type: bool,
    pub hide_hash: bool,
    pub hide_author: bool,
    pub hide_date: bool,
    pub blame_color: BlameColor,
    pub blame_name: BlameName,
}

impl Preferences {
    pub fn colors(&self, mode: Appearance) -> ColorOverrides {
        match mode {
            Appearance::Dark => self.dark_colors,
            Appearance::Light => self.light_colors,
        }
    }

    pub fn colors_mut(&mut self, mode: Appearance) -> &mut ColorOverrides {
        match mode {
            Appearance::Dark => &mut self.dark_colors,
            Appearance::Light => &mut self.light_colors,
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Recent {
    pub path: PathBuf,
    pub branch: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogAuthor {
    Me,
    Pattern(String),
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct RepositoryPrefs {
    #[serde(flatten)]
    pub project: ProjectState,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub project_pending: bool,
    pub lists: BTreeMap<String, BTreeSet<String>>,
    pub active_list: Option<String>,
    pub default_files: BTreeSet<String>,
    pub messages: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent_authors: Vec<LogAuthor>,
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

struct Preview {
    window: Option<AnyWindowHandle>,
    draft: Preferences,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    preferences: Preferences,
    #[serde(skip)]
    preview: Option<Preview>,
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
    pub fn preview_window(&self) -> Option<AnyWindowHandle> {
        self.preview.as_ref().and_then(|preview| preview.window)
    }

    pub fn update_preferences(&mut self, change: impl Fn(&mut Preferences)) {
        change(&mut self.preferences);
        if let Some(preview) = &mut self.preview {
            change(&mut preview.draft);
        }
    }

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

pub fn save_settings(window: &mut Window, cx: &mut App) {
    if let Err(error) = cx.global::<Settings>().save() {
        window.defer(cx, move |window, cx| {
            window.push_notification(Notification::error(error.to_string()), cx);
        });
    }
}

pub fn prefs(cx: &App) -> &Preferences {
    &cx.global::<Settings>().preferences
}

pub fn appearance_prefs(cx: &App) -> &Preferences {
    let settings = cx.global::<Settings>();
    settings
        .preview
        .as_ref()
        .map_or(&settings.preferences, |preview| &preview.draft)
}

pub fn language(cx: &App) -> Translate {
    appearance_prefs(cx).locale.translator()
}
