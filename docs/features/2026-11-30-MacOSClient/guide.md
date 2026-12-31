# Bushlark workbench guide

[Project home](../../../README.md) / [简体中文](guide.zh-CN.md)

## From opening a repository to committing

1. Open, create or clone a repository in the launcher, or drop a directory onto the window. Click the project name in the title bar to switch windows or reopen a recent repository. Type part of a path or branch to filter the list, or press `⌘F` in the menu to focus the filter. Use the arrow keys and Enter to select a project.
2. Select a commit in the graph. Double-click a file on the right to compare it with its first parent. Clicking a branch filters history. Use the branch menu to check it out.
3. Check the files to include in the **Commit** panel. Double-click a file and use the arrows to select a hunk, or drag across line numbers. Use the checkbox in the toolbar to limit that file's contribution. The staging buttons write to the Git index immediately.
4. Enter a message and press `⌘Enter`. To commit the index instead, enable **Settings → Version Control → Git → Use the staging area**.

## Opening projects and local settings

Click a recent project once to open it, or use the arrow keys and press Enter. The × that appears on hover only removes the entry from the list. Press `⌘F` to filter by path or branch, or paste an absolute path. The top of the welcome window also offers **New Project**, **Open** and **Clone Repository**.

Click **Projects** to switch projects. **Customize** opens Appearance and **Keymap** opens the shortcut presets. The gear in the lower left opens Settings at your pinned page. The workbench title bar picks up the color of the project icon.

When a project is open, use **File → Open Repository**, a recent project or drag and drop. Choose **New Window** or **This Window**. Press Enter to open a new window or Esc to cancel. After selecting **Don't ask again**, restore **Ask every time** in **Settings → Appearance & Behavior → Open Project**. Opening several repositories at once uses separate windows. Replacing a project checks for unsaved files, drafts and running terminals across all its repositories.

Bushlark stores the tool window layout, favorite branches and commit bookmarks in `.bushlark/workspace.json` at the worktree root. A local `.gitignore` excludes these files. Use **Tools → Project Settings Folder** to reveal it in Finder. Language, keymap, window policy and commit message history stay in your user settings. If the workspace file is tracked, existing ignore rules leave it visible, or the folder is read-only, Bushlark warns you and uses your user settings.

## Project panel

Click a folder to expand or collapse one level. Use **+** to create a file or directory. The next two buttons expand and collapse all folders. Double-click a file to open it, or enable **⋮ → Behavior → Open Files with Single Click**.

Type a file name in the tree or choose **⋮ → Speed Search**. Press Esc to return to the tree. Choose **⋮ → Behavior → Select Opened File** to reveal the current file.

Click the minus button to hide the panel. If you choose **Remove from Sidebar**, use **More → Project** on the sidebar to restore the icon.

## Submodules

1. Click a submodule in the project tree to expand its files. Double-click the folder to switch to that repository. Opening a file, its history or its annotations automatically selects the owning repository.
2. Open **Git → Submodules** (`⌥⌘U`) to compare the checked-out commit with the one recorded in the parent index. Use the download button to initialize or update one module. Use sync to copy the URL from `.gitmodules` into local Git configuration. Adding a submodule stages both `.gitmodules` and the submodule path.
3. Expand **Local** or **Remote** in the branch tree. Clicking a branch filters its history. Choose **Check Out** from the branch context menu or **Switch Branch** in the title bar to change the checkout.
4. Choose **Branch → All Repositories** above the log for a combined history. The color strip beside a commit identifies its repository. Select a commit or use the repository picker in the title bar to change the active repository. Each repository keeps its own index, draft and open files.
5. After committing in a submodule, return to the parent repository to review and commit the updated pointer separately. Check both repositories before pushing.

## Menu shortcuts

Use **File** to create a file or directory using a path relative to the active repository. **Save All** saves edited working files in that repository. **Navigate** jumps to revisions. **Code** opens diffs, history and annotations. **Run → Run Command** executes the command you enter in a new terminal at the repository root. Switch projects under **Window** and open this guide offline under **Help → Workbench Guide**.

## Filter the log

- Open **Branch** to choose HEAD, all branches, a branch or a tag. Projects with submodules also offer **All Repositories**.
- Choose **User → me** to match the current Git author email. Each repository uses its own identity. Choose **Select…** to enter a name or email, or pick a recent filter.
- Choose **Paths → Select…** for a repository-relative path. Use **Select in Tree…** to expand folders. Press Enter or click **Apply** to filter by the selected folder. In a multi-repository project, use **Roots** to choose which repositories appear in the combined log.
- Press `⌫` in the User or Paths menu or click the matching clear button to remove only that filter.

## Selection and staging

In checkbox mode, files start unchecked. Refresh keeps valid manual choices and leaves new changes unchecked. Each folder in the changes tree shows how many files in its group match the current filter, even when collapsed.

Click a file or folder name to highlight just that row. Use `⌘` to add or remove rows and `⇧` to select a range. Selecting rows leaves the commit checkboxes unchanged. Use the checkbox next to a folder to include or exclude its files. In staging mode, press Space to stage or unstage the selected rows on the same side of the index.

Click the eye icon for **View Options** to filter files, change grouping or toggle **Preview Diff**. With preview enabled, a single click reuses the preview tab. Double-click a file to keep its diff open. **Select Opened File** reveals the active file and expands its parent directories. Use **Stash** to view Git stashes. Choose **More → Shelf** to open the local shelf.

Checking a partially staged file chooses its staged version by default. The active changelist collects new tracked edits. Choose **Commit Changelist…** from the context menu to check just that list. For eligible text files, choose **Edit Index in Three Panes** in the diff menu. Saving the middle pane only changes the index.

### Drag files to a changelist

Drag files or folders from **Unversioned Files** onto **Changes** or a custom changelist. Drop on the title or any row in the destination list. The outline highlights the target list. Use `⌘` or `⇧` to select multiple rows. Hold the pointer near the top or bottom to scroll. Press Esc to cancel.

On drop, Bushlark runs `git add` for the untracked files you dragged. Newly added files start unchecked. Moving tracked files between changelists preserves their staged content. Files stay in their original folders on disk.

With **Use the staging area** enabled, drag to **Staged** to stage files or to **Unstaged** to unstage them. Drag changes from one side at a time.

## Workbench reference

| View | Actions |
| --- | --- |
| Log | Filter by text, hash, ref, author, date or path. Bookmark commits, compare revisions, verify signatures, browse a historic tree, apply selected files, cherry-pick, revert, reset or edit a rebase plan. |
| Files | Find files, edit working text, inspect file or line history, compare annotated revisions across renames, or compare with another revision or the clipboard. |
| Diff | Switch between split and unified views, highlight words or characters, fold, search, compare images, detach a window, stage or unstage files, hunks and lines. |
| Branches and remotes | Create, switch, track, rename or delete local branches. Manage tags and remotes, fast-forward selected branches, compare unique commits, fetch across open repositories, pull or preview commits and files before pushing. |
| Worktrees | Add, open, lock, move, remove or prune worktrees. Find nested repositories and inspect or update submodules. |
| Stashes and shelf | Apply a stash to a new branch. Restore files from a stash or shelf, or preview, export and apply patches. |
| Conflicts | Reopen a paused operation. Use the three-way merge editor, then continue, skip or abort where Git supports it. |

Close a linked worktree before removing it. When the confirmation includes local project settings, Bushlark verifies both generated files in `.bushlark`. Extra local files, manually edited settings or changes still on the shelf block removal.

## Splitting commits and resolving conflicts

Right-click a file in commit details to apply or reverse selected changes, extract them into a new commit, or remove them from history. Extracting preserves the tip tree and local edits. Removing needs a clean index and no tracked edits. Git replays later commits and may pause for conflict resolution. The log toolbar offers Undo while the branch still points to the completed rewrite.

The file rewrite uses `git commit-tree`, which skips ordinary commit hooks. The application honors `commit.gpgSign` and requires signing when replacing signed commits. It refuses to rewrite commits known to be published on the current protected branch.

Interactive rebase supports linear histories. During a rebase, stage 2 on the left represents the upstream and replayed commits. Stage 3 on the right represents the commit being replayed. For symlink conflicts, select the link target. For submodule conflicts, select the commit to record in the parent index. This leaves the nested worktree untouched. Remote commands use the machine's Git credential helpers and SSH environment.

## Signing and working with remotes

**Git → Repository Identity and Signing** sets a repository-local name, email, signing format, key ID or public key path and signing default. These settings are shared by linked worktrees. Clearing a field removes its local override. Use a configured signing program or SSH agent for the key itself.

For a merge commit, select the mainline parent when cherry-picking or reverting. In **Git → Rebase**, enter the upstream to exclude from replay. Leave **New base** empty to rebase onto that upstream, or specify a separate destination. You can preserve merges or keep originally empty commits.

The commit options menu supports a custom author, sign-off, signing with your configured key, Git hooks, whitespace checks and checks for added TODO or FIXME markers. The signing and verification tools use your Git configuration.

A push preview uses local remote-tracking refs. Fetch first to refresh them. When fetch and push destinations differ, the preview lists all reachable commits and disables force push. Deleting a remote tag or branch uses an explicit lease for the object shown in the preview. Bushlark protects `main` and `master` from remote deletion and force pushes.

## Arrange tool windows

Drag a Commit, Project, Terminal, or Git icon. The dashed square marks the icon's destination and the shaded area shows the target panel. Drop on another icon to swap positions. Drop on a sidebar gap, the left pane or the bottom edge of the workspace to move to that group. Press Esc or release after the hint disappears to cancel.

You can also right-click an icon to move it to the upper left, lower left, or bottom. Tools in separate groups can stay open together. Click an icon to switch tools in one group, or click the active tool again to hide it. Bushlark remembers the layout per worktree. Choose **More → Reset Tool Layout** to restore the defaults.

Terminal and the Git console share the bottom panel by default. Each terminal opens a local shell at the worktree root. Click **+** for a new session, or choose a shell from the adjacent menu. Sessions keep running when you hide the panel or switch to Git. Click the bell to open notifications on the right.

## Keyboard shortcuts

Press `⌘,`, open **Keymap**, and choose a preset from the drop-down. Expand a group or search for an action to preview its bindings. Click **Apply** or **OK** to switch all windows to the new preset.

| Preset | Search Everywhere | Find | Show Diff |
| --- | --- | --- | --- |
| macOS (default) | `⌃V` | `⌘F` | `⌘D` |
| Emacs | `⌥X` | `⌃S` | `⌃D` |
| IntelliJ IDEA Classic | `⌃⇧N` | `⌃F` | `⌃D` |
| macOS System Shortcuts | `⇧⌘P` | `⌘F` | `⌘D` |
| Sublime Text | `⌃⇧P` | `⌃F` | `⌃D` |
| Sublime Text (macOS) | `⌘P` | `⌘F` | `⌘D` |
| VS Code | `⇧⌘P` / `⌘P` / `F1` | `⌘F` | `⌘D` |

The **VS Code** preset maps [macOS shortcuts](https://code.visualstudio.com/shortcuts/keyboard-shortcuts-macos.pdf) to Bushlark workbench actions.

- Use `⌘P`, `⇧⌘P` or `F1` to find files and commands in Search Everywhere. Use `⇧⌘F` to search the log.
- Press `⇧⌘E` for project files, `⌃⇧G` for the commit panel or `⌘B` to hide and restore the sidebar.
- Use `` ⌃` `` to toggle the terminal, `` ⌃⇧` `` to create a session and `⇧⌘U` to open the Git console. In a diff, `⌥Z` toggles line wrapping.
- Press `⌘K`, release it, then press `⌘S` for Keymap or `F` to close the repository.

Presets cover Bushlark workbench actions. All presets keep `⌘,` for Settings, `⌘W` for Close and `⌘Enter` for Commit. The following shortcuts use the default macOS preset.

| Keys | Actions |
| --- | --- |
| `⌘O` / `⌘N` | Open or create a repository |
| `⌘1` / `⌘9` / `⌘0` | Files, log, commit panel |
| `⌃V` / `⌘3` | Find files, branches, tags, loaded commits, and Git actions |
| `⌘L` / `⌘2` | Focus log search, show bookmarks |
| `⌥F12` | Show or hide the terminal |
| `⌘T` / `⌘W` | Open or close a session when the terminal has focus |
| `⌘K` / `⌘Enter` | Focus the commit message, commit |
| `⌥⌘Enter` / `⇧⌘K` | Commit and preview a push, push |
| `⌃M` / `⌃⌥M` | Message history and template, toggle amend |
| `⇧⌘M` / `⌥⌘A` / `⌥⌘Z` | Move a changed file to a list, stage it or discard unstaged edits |
| `⌘T` / `⌘R` | Pull outside the terminal, refresh |
| `⌃⇧→` / `⌃⇧←` | Next or previous file in a diff |
| `⌘D` / `F7` / `⇧F7` | Show diff, next change, previous change |
| `⌘,` | Change themes, fonts, language, diff or Git preferences |

## Settings and previews

Press `⌘,` to open the settings window. Click an arrow to expand a group or follow a link in the overview. The arrows at the top right move through visited pages. Pin a page and click **Apply** to open there next time.

Search for a setting or a language by its own name, such as `Deutsch`. Use ↑ or ↓ to switch matching categories and Enter to show the whole category. Choose a language from the drop-down under **Appearance & Behavior → Language** to preview it across windows without restarting. **Apply** saves without closing the dialog. **OK** saves and closes it. **Cancel** discards changes since the last save. Behavior changes such as staging mode take effect when saved.

In **Settings → Appearance & Behavior → Appearance**, choose **Light** or **Dark**. The default dark theme uses a neutral graphite background. Each mode stores its own accent, background, text, added and removed colors. Existing custom colors take precedence over the defaults.

**Glass in dark mode** is on by default. The title bar and side panels use native macOS materials. Commit history and code stay opaque. Turn the switch off to preview a solid window. Bushlark also uses solid backgrounds when macOS has Reduce Transparency or Increase Contrast enabled.

Choose a swatch, enter `#RRGGBB`, or click the color next to the hex value to adjust hue, saturation and lightness. The app adjusts contrast for text and diff highlights. Use the small reset button to restore one color or **Reset theme** for all five colors in the current mode. The interface uses the macOS system font by default. Code uses JetBrains Mono.

The native client stores preferences, recent worktrees and changelists in `~/Library/Application Support/com.yangsonhung.bushlark/settings.json`. It does not import preferences from the previous web view. Git supplies the repository's commits, refs, index and in-progress operations directly.
