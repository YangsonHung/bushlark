use gpui_kit::NoAction;
use serde::{Deserialize, Serialize};

use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    #[default]
    Macos,
    Emacs,
    IdeaClassic,
    MacosSystem,
    Sublime,
    SublimeMacos,
    #[serde(rename = "vscode")]
    VsCode,
}

impl Preset {
    pub const ALL: [(Self, &'static str); 7] = [
        (Self::Macos, "macOS"),
        (Self::Emacs, "Emacs"),
        (Self::IdeaClassic, "IntelliJ IDEA Classic"),
        (Self::MacosSystem, "macOS System Shortcuts"),
        (Self::Sublime, "Sublime Text"),
        (Self::SublimeMacos, "Sublime Text (macOS)"),
        (Self::VsCode, "VS Code"),
    ];

    pub fn bindings(self) -> Vec<KeyBinding> {
        let workbench = Some("Workbench && !Terminal");
        let changes = Some("ChangedFiles");
        let comparison = Some("Comparison");
        let mut bindings = vec![
            // Standard macOS window commands and explicit commit gestures stay the same.
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("cmd-alt-h", HideOthers, None),
            KeyBinding::new("cmd-m", Minimize, Some("Workspace")),
            KeyBinding::new("ctrl-cmd-f", FullScreen, Some("Workspace")),
            KeyBinding::new("cmd-shift-s", SaveAll, Some("Workbench")),
            KeyBinding::new("ctrl-shift-r", RunCommand, workbench),
            KeyBinding::new("cmd-shift-g", GoToRevision, Some("GitLog")),
            KeyBinding::new("cmd-alt-u", ShowSubmodules, workbench),
            KeyBinding::new("cmd-shift-/", OpenGuide, Some("Workspace")),
            KeyBinding::new("cmd-o", Open, None),
            KeyBinding::new("cmd-n", NewRepo, None),
            KeyBinding::new("cmd-,", ShowSettings, None),
            KeyBinding::new("cmd-w", CloseTab, None),
            KeyBinding::new("cmd-shift-w", CloseRepo, None),
            KeyBinding::new("cmd-t", NewTerminal, Some("Terminal")),
            KeyBinding::new("tab", NoAction, Some("Terminal")),
            KeyBinding::new("shift-tab", NoAction, Some("Terminal")),
            KeyBinding::new("cmd-enter", Commit, Some("CommitMessage")),
            KeyBinding::new("cmd-alt-enter", CommitPush, Some("CommitMessage")),
            KeyBinding::new("cmd-alt-k", CommitPush, Some("Workbench")),
            KeyBinding::new("cmd-l", FocusLogSearch, Some("Workbench")),
            KeyBinding::new("ctrl-m", MessageHistory, workbench),
            KeyBinding::new("f2", EditMessage, Some("GitLog")),
            KeyBinding::new("cmd-alt-shift-c", CopyHash, Some("Workbench")),
        ];
        let actions = match self {
            Self::Macos | Self::IdeaClassic => "ctrl-v",
            Self::Emacs => "alt-x",
            Self::MacosSystem => "ctrl-c",
            Self::Sublime => "ctrl-shift-p",
            Self::SublimeMacos | Self::VsCode => "cmd-shift-p",
        };
        bindings.push(KeyBinding::new(actions, ShowOperations, workbench));

        let (next, previous) = if self == Self::VsCode {
            bindings.extend([
                KeyBinding::new("cmd-shift-e", BrowseFiles, Some("Workbench")),
                KeyBinding::new("ctrl-shift-g", ShowChanges, Some("Workbench")),
                KeyBinding::new("cmd-b", ToggleSidebar, Some("Workbench")),
                KeyBinding::new("cmd-shift-u", ShowConsole, Some("Workbench")),
                KeyBinding::new("ctrl-`", ShowTerminal, Some("Workbench")),
                KeyBinding::new("ctrl-shift-`", NewTerminal, Some("Workbench")),
                KeyBinding::new("cmd-shift-f", FocusLogSearch, Some("Workbench")),
                KeyBinding::new("cmd-p", ShowOperations, workbench),
                KeyBinding::new("f1", ShowOperations, workbench),
                KeyBinding::new("cmd-k cmd-s", ShowKeymap, None),
                KeyBinding::new("cmd-k f", CloseRepo, Some("Workspace")),
                KeyBinding::new("alt-z", ToggleWrap, comparison),
                KeyBinding::new("cmd-9", ShowLog, None),
                KeyBinding::new("cmd-2", ShowBookmarks, Some("Workbench")),
                KeyBinding::new("ctrl-alt-m", ToggleAmend, workbench),
                KeyBinding::new("cmd-shift-m", MoveToList, changes),
            ]);
            ("ctrl-shift-right", "ctrl-shift-left")
        } else if matches!(self, Self::Emacs | Self::Sublime) {
            bindings.extend([
                KeyBinding::new("alt-0", ShowChanges, workbench),
                KeyBinding::new("alt-1", BrowseFiles, workbench),
                KeyBinding::new("alt-2", ShowBookmarks, workbench),
                KeyBinding::new("alt-3", ShowOperations, workbench),
                KeyBinding::new("alt-9", ShowLog, workbench),
                KeyBinding::new("alt-m", ToggleAmend, workbench),
                KeyBinding::new("alt-shift-m", MoveToList, changes),
                KeyBinding::new("ctrl-alt-s", ShowSettings, workbench),
            ]);
            ("alt-shift-right", "alt-shift-left")
        } else {
            let move_to_list = if self == Self::MacosSystem {
                "cmd-ctrl-m"
            } else {
                "cmd-shift-m"
            };
            bindings.extend([
                KeyBinding::new("cmd-0", ShowChanges, None),
                KeyBinding::new("cmd-1", BrowseFiles, Some("Workbench")),
                KeyBinding::new("cmd-2", ShowBookmarks, Some("Workbench")),
                KeyBinding::new("cmd-3", ShowOperations, Some("Workbench")),
                KeyBinding::new("cmd-9", ShowLog, None),
                KeyBinding::new("ctrl-alt-m", ToggleAmend, workbench),
                KeyBinding::new(move_to_list, MoveToList, changes),
            ]);
            ("ctrl-shift-right", "ctrl-shift-left")
        };

        let (find, search_context) =
            if matches!(self, Self::Emacs | Self::IdeaClassic | Self::Sublime) {
                bindings.extend([
                    KeyBinding::new("ctrl-f5", Refresh, workbench),
                    KeyBinding::new("ctrl-k", FocusMessage, workbench),
                    KeyBinding::new("ctrl-shift-k", OpenPush, workbench),
                    KeyBinding::new("ctrl-t", OpenPull, workbench),
                    KeyBinding::new("ctrl-alt-n", NewBranch, workbench),
                    KeyBinding::new("ctrl-d", OpenDiff, workbench),
                    KeyBinding::new("ctrl-alt-a", AddFile, changes),
                    KeyBinding::new("ctrl-alt-z", Rollback, changes),
                ]);
                if self == Self::Emacs {
                    bindings.push(KeyBinding::new("ctrl-x ctrl-s", SaveFile, workbench));
                    ("ctrl-s", workbench)
                } else {
                    bindings.push(KeyBinding::new("ctrl-s", SaveFile, workbench));
                    ("ctrl-f", workbench)
                }
            } else {
                bindings.extend([
                    KeyBinding::new("cmd-r", Refresh, None),
                    KeyBinding::new("cmd-shift-k", OpenPush, Some("Workbench")),
                    KeyBinding::new("cmd-t", OpenPull, workbench),
                    KeyBinding::new("cmd-alt-n", NewBranch, Some("Workbench")),
                    KeyBinding::new("cmd-d", OpenDiff, Some("Workbench")),
                    KeyBinding::new("cmd-alt-a", AddFile, changes),
                    KeyBinding::new("cmd-alt-z", Rollback, changes),
                    KeyBinding::new("cmd-s", SaveFile, Some("Workbench")),
                ]);
                ("cmd-f", Some("Workbench"))
            };
        bindings.extend([
            KeyBinding::new(find, SearchHistory, comparison),
            KeyBinding::new(find, SearchHistory, search_context),
            KeyBinding::new(next, NextFile, workbench),
            KeyBinding::new(previous, PreviousFile, workbench),
            KeyBinding::new(next, NextFile, comparison),
            KeyBinding::new(previous, PreviousFile, comparison),
        ]);
        // ⌘K starts a chord in VS Code, so it must not also focus the commit editor.
        if matches!(self, Self::Macos | Self::MacosSystem | Self::SublimeMacos) {
            bindings.push(KeyBinding::new("cmd-k", FocusMessage, Some("Workbench")));
        }
        match self {
            Self::Emacs => {
                bindings.push(KeyBinding::new("ctrl-x ctrl-f", ShowOperations, workbench))
            }
            Self::IdeaClassic => {
                bindings.push(KeyBinding::new("ctrl-shift-n", ShowOperations, workbench))
            }
            Self::Sublime => bindings.push(KeyBinding::new("ctrl-p", ShowOperations, workbench)),
            Self::SublimeMacos => {
                bindings.push(KeyBinding::new("cmd-p", ShowOperations, workbench))
            }
            Self::MacosSystem => bindings.extend([
                KeyBinding::new("cmd-shift-p", ShowOperations, workbench),
                KeyBinding::new("cmd-ctrl-t", ShowTerminal, Some("Workbench")),
                KeyBinding::new("cmd-]", NextChange, comparison),
                KeyBinding::new("cmd-[", PreviousChange, comparison),
            ]),
            Self::Macos | Self::VsCode => {}
        }
        bindings.extend([
            KeyBinding::new("alt-f12", ShowTerminal, Some("Workbench")),
            KeyBinding::new("f7", NextChange, comparison),
            KeyBinding::new("shift-f7", PreviousChange, comparison),
        ]);
        bindings
    }
}
