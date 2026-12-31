mod menus;
mod preset;

pub use menus::{git_actions, menu_items, menus};

pub use preset::Preset;

use gpui_kit::{Action, App, Global, KeyBinding, actions};

use crate::settings::prefs;

#[derive(Clone, PartialEq, Action)]
#[action(namespace = bushlark, no_json)]
pub struct OpenRecent(pub std::path::PathBuf);

actions!(
    bushlark,
    [
        About,
        Hide,
        HideOthers,
        ShowAll,
        Quit,
        RevealProject,
        RevealProjectSettings,
        OpenGuide,
        ReportIssue,
        CheckReleases,
        Minimize,
        Zoom,
        FullScreen,
        NextProject,
        PreviousProject,
        GoToRevision,
        NewLogTab,
        ToggleDetails,
        ShowSubmodules,
        AddSubmodule,
        RunCommand,
        CloseTerminal,
        CopyPath,
        SaveAll,
        Open,
        CloneRepo,
        NewRepo,
        NewFile,
        NewDirectory,
        CloseTab,
        CloseRepo,
        ShowSettings,
        ShowKeymap,
        ToggleSidebar,
        ToggleWrap,
        ShowLauncher,
        Refresh,
        ShowLog,
        ShowChanges,
        SearchHistory,
        FocusLogSearch,
        Commit,
        CommitPush,
        OpenPush,
        OpenPull,
        Fetch,
        FetchAll,
        NewBranch,
        NewTag,
        ManageRemotes,
        RepositoryIdentity,
        ShowStash,
        NewShelf,
        CheckoutRevision,
        ShowShelves,
        ShowWorktrees,
        OpenMerge,
        OpenRebase,
        NextChange,
        PreviousChange,
        NextFile,
        PreviousFile,
        ShowOperations,
        EditMessage,
        CompareAll,
        BrowseFiles,
        ComparePaths,
        OpenDiff,
        CopyHash,
        ShowBranches,
        FocusMessage,
        MessageHistory,
        MoveToList,
        AddFile,
        Rollback,
        ToggleAmend,
        ShowConsole,
        ShowTerminal,
        NewTerminal,
        ShowBookmarks,
        ApplyPatch,
        NewStash,
        NewWorktree,
        ShowReset,
        ShowBlame,
        ShowHistory,
        ShowConflicts,
        SaveFile
    ]
);

// GPUI Kit installs editing, dialog and menu shortcuts before Bushlark starts.
struct ComponentBindings(Vec<KeyBinding>);

impl Global for ComponentBindings {}

pub fn bind(cx: &mut App) {
    let components = cx.key_bindings().borrow().bindings().cloned().collect();
    cx.set_global(ComponentBindings(components));
    cx.bind_keys(prefs(cx).keymap.bindings());
    menus(cx);
}

pub fn apply_preset(cx: &mut App) {
    let components = cx.global::<ComponentBindings>().0.clone();
    cx.clear_key_bindings();
    cx.bind_keys(components.into_iter().chain(prefs(cx).keymap.bindings()));
    menus(cx);
}

pub fn display(binding: &KeyBinding, cx: &App) -> String {
    binding
        .keystrokes()
        .iter()
        .map(|key| key.display(cx.platform_info().os).to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn hint(title: &str, action: &dyn Action, cx: &App) -> String {
    let keys = cx.key_bindings();
    let keys = keys.borrow();
    match keys.bindings_for_action(action).next() {
        Some(binding) => format!("{title}  {}", display(binding, cx)),
        None => title.to_owned(),
    }
}
