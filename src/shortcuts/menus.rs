use gpui_kit::{Menu, MenuItem, OsAction, SystemMenuType, component::input};

use super::*;
use crate::settings::{Settings, Translate, language};

pub fn menus(cx: &App) {
    cx.set_menus(menu_items(cx));
}

pub fn menu_items(cx: &App) -> Vec<Menu> {
    let tr = language(cx);
    let sep = MenuItem::separator;
    let mut recent = Vec::new();
    for entry in cx.global::<Settings>().recent.iter().take(15) {
        let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
        recent.push(MenuItem::action(
            format!("{name}   {}   [{}]", entry.path.display(), entry.branch),
            OpenRecent(entry.path.clone()),
        ));
    }
    if !recent.is_empty() {
        recent.push(sep());
    }
    recent.push(MenuItem::action(
        tr("Recent Repositories…", "最近仓库…"),
        ShowLauncher,
    ));
    let mut windows = vec![
        MenuItem::action(tr("Minimize", "最小化"), Minimize),
        MenuItem::action(tr("Zoom", "缩放"), Zoom),
        MenuItem::action(tr("Toggle Full Screen", "切换全屏"), FullScreen),
        sep(),
        MenuItem::action(tr("Next Project", "下一个项目"), NextProject),
        MenuItem::action(tr("Previous Project", "上一个项目"), PreviousProject),
    ];
    if let Some(projects) = cx.try_global::<crate::workspace::Projects>()
        && !projects.open.is_empty()
    {
        windows.push(sep());
        for project in &projects.open {
            windows.push(MenuItem::action(
                project.info.path.display().to_string(),
                OpenRecent(project.info.path.clone()),
            ));
        }
    }
    vec![
        Menu::new("Bushlark").items([
            MenuItem::action(tr("About Bushlark", "关于 Bushlark"), About),
            sep(),
            MenuItem::action(tr("Settings…", "设置…"), ShowSettings),
            MenuItem::action(tr("Keymap", "快捷键"), ShowKeymap),
            sep(),
            MenuItem::os_submenu(tr("Services", "服务"), SystemMenuType::Services),
            sep(),
            MenuItem::action(tr("Hide Bushlark", "隐藏 Bushlark"), Hide),
            MenuItem::action(tr("Hide Others", "隐藏其他应用"), HideOthers),
            MenuItem::action(tr("Show All", "全部显示"), ShowAll),
            sep(),
            MenuItem::action(tr("Quit Bushlark", "退出 Bushlark"), Quit),
        ]),
        Menu::new(tr("File", "文件")).items([
            MenuItem::action(tr("New File…", "新建文件…"), NewFile),
            MenuItem::action(tr("New Directory…", "新建目录…"), NewDirectory),
            sep(),
            MenuItem::action(tr("New Repository…", "新建仓库…"), NewRepo),
            MenuItem::action(tr("Clone Repository…", "克隆仓库…"), CloneRepo),
            MenuItem::action(tr("Open Repository…", "打开仓库…"), Open),
            MenuItem::submenu(Menu::new(tr("Recent Projects", "最近项目")).items(recent)),
            sep(),
            MenuItem::action(tr("Save", "保存"), SaveFile),
            MenuItem::action(tr("Save All", "全部保存"), SaveAll),
            MenuItem::action(tr("Refresh", "刷新"), Refresh),
            MenuItem::action(tr("Reveal in Finder", "在访达中显示"), RevealProject),
            sep(),
            MenuItem::action(tr("Close Tab", "关闭标签页"), CloseTab),
            MenuItem::action(tr("Close Repository", "关闭仓库"), CloseRepo),
        ]),
        Menu::new(tr("Edit", "编辑")).items([
            MenuItem::os_action(tr("Undo", "撤销"), input::Undo, OsAction::Undo),
            MenuItem::os_action(tr("Redo", "重做"), input::Redo, OsAction::Redo),
            sep(),
            MenuItem::os_action(tr("Cut", "剪切"), input::Cut, OsAction::Cut),
            MenuItem::os_action(tr("Copy", "复制"), input::Copy, OsAction::Copy),
            MenuItem::os_action(tr("Paste", "粘贴"), input::Paste, OsAction::Paste),
            MenuItem::os_action(
                tr("Select All", "全选"),
                input::SelectAll,
                OsAction::SelectAll,
            ),
            sep(),
            MenuItem::action(tr("Find", "查找"), SearchHistory),
            MenuItem::action(tr("Copy Path", "复制路径"), CopyPath),
            MenuItem::action(tr("Copy Revision", "复制提交哈希"), CopyHash),
        ]),
        Menu::new(tr("View", "视图")).items([
            MenuItem::action(tr("Sidebar", "侧栏"), ToggleSidebar),
            MenuItem::action(tr("Files", "文件"), BrowseFiles),
            MenuItem::action(tr("Changes", "变更"), ShowChanges),
            MenuItem::action(tr("Log", "提交记录"), ShowLog),
            MenuItem::action(tr("Branches", "分支"), ShowBranches),
            MenuItem::action(tr("Commit details", "提交详情"), ToggleDetails),
            sep(),
            MenuItem::action(tr("Stashes", "贮藏"), ShowStash),
            MenuItem::action(tr("Shelf", "搁置"), ShowShelves),
            MenuItem::action(tr("Worktrees", "工作树"), ShowWorktrees),
            MenuItem::action(tr("Bookmarks", "书签"), ShowBookmarks),
            MenuItem::action(tr("Terminal", "终端"), ShowTerminal),
            MenuItem::action(tr("Git Console", "Git 控制台"), ShowConsole),
        ]),
        Menu::new(tr("Navigate", "导航")).items([
            MenuItem::action(tr("Search Everywhere", "全局搜索"), ShowOperations),
            MenuItem::action(
                tr("Go to Hash or Branch…", "跳转到提交或分支…"),
                GoToRevision,
            ),
            MenuItem::action(tr("Find in Log", "查找提交"), FocusLogSearch),
            MenuItem::action(tr("New Log Tab", "新建提交记录标签页"), NewLogTab),
            sep(),
            MenuItem::action(tr("Next File", "下一个文件"), NextFile),
            MenuItem::action(tr("Previous File", "上一个文件"), PreviousFile),
            MenuItem::action(tr("Next Change", "下一处更改"), NextChange),
            MenuItem::action(tr("Previous Change", "上一处更改"), PreviousChange),
        ]),
        Menu::new(tr("Code", "代码")).items([
            MenuItem::action(tr("Show Diff", "显示差异"), OpenDiff),
            MenuItem::action(tr("All Changes", "所有变更"), CompareAll),
            MenuItem::action(
                tr("Compare Files or Directories…", "比较文件或目录…"),
                ComparePaths,
            ),
            MenuItem::action(tr("Wrap lines", "自动换行"), ToggleWrap),
            sep(),
            MenuItem::action(tr("Annotate", "逐行注释"), ShowBlame),
            MenuItem::action(tr("File History", "文件历史"), ShowHistory),
        ]),
        Menu::new(tr("Run", "运行")).items([
            MenuItem::action(tr("Run Command…", "运行命令…"), RunCommand),
            MenuItem::action(tr("New Terminal", "新建终端"), NewTerminal),
            MenuItem::action(tr("Close Terminal", "关闭终端"), CloseTerminal),
        ]),
        Menu::new(tr("Tools", "工具")).items([
            MenuItem::action(
                tr("Project Settings Folder", "项目设置目录"),
                RevealProjectSettings,
            ),
            MenuItem::action(tr("Submodules", "子模块"), ShowSubmodules),
            MenuItem::action(tr("Manage Remotes…", "管理远程…"), ManageRemotes),
            MenuItem::action(
                tr("Repository Identity and Signing…", "仓库身份与签名…"),
                RepositoryIdentity,
            ),
            MenuItem::action(tr("Apply Patch…", "应用补丁…"), ApplyPatch),
        ]),
        Menu::new("Git").items(git_actions(tr).into_iter().chain([
            sep(),
            MenuItem::action(tr("Git Operations…", "Git 操作…"), ShowOperations),
        ])),
        Menu::new(tr("Window", "窗口")).items(windows),
        Menu::new(tr("Help", "帮助")).items([
            MenuItem::action(tr("Workbench Guide", "工作台指南"), OpenGuide),
            MenuItem::action(tr("Keymap", "快捷键"), ShowKeymap),
            sep(),
            MenuItem::action(tr("Releases", "版本发布"), CheckReleases),
            MenuItem::action(tr("Report an Issue…", "反馈问题…"), ReportIssue),
        ]),
    ]
}

pub fn git_actions(tr: Translate) -> Vec<MenuItem> {
    vec![
        MenuItem::action(tr("Commit…", "提交…"), FocusMessage),
        MenuItem::action(tr("Commit Message History", "提交说明历史"), MessageHistory),
        MenuItem::action(tr("Commit and Push…", "提交并推送…"), CommitPush),
        MenuItem::action(tr("Push…", "推送…"), OpenPush),
        MenuItem::action(tr("Pull…", "拉取…"), OpenPull),
        MenuItem::action(tr("Fetch", "获取"), Fetch),
        MenuItem::action(
            tr("Fetch All Open Repositories", "获取所有已打开仓库"),
            FetchAll,
        ),
        MenuItem::separator(),
        MenuItem::action(tr("Submodules", "子模块"), ShowSubmodules),
        MenuItem::action(tr("Add Submodule…", "添加子模块…"), AddSubmodule),
        MenuItem::action(tr("Branches", "分支"), ShowBranches),
        MenuItem::action(tr("New Branch…", "新建分支…"), NewBranch),
        MenuItem::action(tr("New Tag…", "新建标签…"), NewTag),
        MenuItem::action(tr("Check Out Revision…", "签出提交…"), CheckoutRevision),
        MenuItem::action(tr("Merge…", "合并…"), OpenMerge),
        MenuItem::action(tr("Rebase…", "变基…"), OpenRebase),
        MenuItem::action(tr("Reset HEAD…", "重置 HEAD…"), ShowReset),
        MenuItem::action(tr("Resolve Conflicts…", "解决冲突…"), ShowConflicts),
        MenuItem::separator(),
        MenuItem::action(tr("Stash Changes…", "贮藏更改…"), NewStash),
        MenuItem::action(tr("Shelve Changes…", "搁置更改…"), NewShelf),
        MenuItem::action(tr("Apply Patch…", "应用补丁…"), ApplyPatch),
        MenuItem::action(tr("All Changes", "所有变更"), CompareAll),
        MenuItem::action(tr("New Worktree…", "新建工作树…"), NewWorktree),
        MenuItem::action(tr("Manage Remotes…", "管理远程…"), ManageRemotes),
        MenuItem::action(
            tr("Repository Identity and Signing…", "仓库身份与签名…"),
            RepositoryIdentity,
        ),
    ]
}
