# Bushlark

**English** | [简体中文](README.zh-CN.md)

<img src="resources/icons/icon.png" alt="Bushlark app icon" width="88">

Bushlark is a Git client for Apple silicon Macs. Its native Rust interface uses [GPUI](https://github.com/zed-industries/gpui) and [GPUI Kit](https://github.com/longbridge/gpui-kit). The Rust core runs system Git.

## Installation

Bushlark requires an Apple silicon Mac running macOS 13.3 or later and system Git.

### Homebrew

```sh
brew install --cask yangsonhung/tap/bushlark
```

For an existing [tap](https://github.com/YangsonHung/homebrew-tap) installation, run `brew update` followed by `brew upgrade --cask bushlark`.

### Manual installation

Download the Apple silicon DMG and `SHA256SUMS` from the [latest GitHub release](https://github.com/YangsonHung/bushlark/releases/latest). Save both files in the same directory, then run the following command there.

```sh
shasum -a 256 -c SHA256SUMS
```

If the checksum matches, open the DMG and drag **Bushlark.app** into **Applications**. The app uses an ad hoc signature and has not been notarized by Apple.

### macOS says the app is damaged

If macOS blocks the app, check the source and checksum of the download. Discard a mismatched image. You can also [run from source](#run-from-source).

## Run from source

Install Xcode, Rust and system Git. Run this command at the repository root. Cargo downloads the dependencies on the first build.

```sh
cargo run --locked --release
```

Pass worktree paths to open each in its own window. Opening another directory in the same worktree brings its existing window to the front.

```sh
cargo run --locked --release -- /path/to/project /path/to/linked-worktree
```

## Arrange tool windows

Drag a Commit, Project, Terminal, or Git icon onto another icon to swap their positions. Right-click an icon to move it to the upper left, lower left, or bottom. Tools in separate groups can stay open together. Click an icon to switch tools in one group, or click the active tool again to hide it. Bushlark remembers the layout per worktree. Choose **More → Reset Tool Layout** to restore the defaults.

Terminal and the Git console share the bottom panel by default. Each terminal opens a local shell at the worktree root. Click **+** for a new session, or choose a shell from the adjacent menu. Sessions keep running when you hide the panel or switch to Git. Click the bell to open notifications on the right.

## Work with changes

1. Open, create or clone a repository in the launcher, or drop a directory onto the window. Click the project name in the title bar to switch windows or reopen a recent repository. Type part of a path or branch to filter the list, or press `⌘F` in the menu to focus the filter. Use the arrow keys and Enter to select a project.
2. Select a commit in the graph. Double-click a file on the right to compare it with its first parent. Clicking a branch filters history. Use the branch menu to check it out.
3. Check the files to include in the **Commit** panel. Double-click a file and use the arrows to select a hunk, or drag across line numbers. Use the checkbox in the toolbar to limit that file's contribution. The staging buttons write to the Git index immediately.
4. Enter a message and press `⌘Enter`. To commit the index instead, enable **Settings → Git → Use the staging area**.

Click a file or folder to select it. Use `⌘` to add or remove rows and `⇧` to select a range. Selecting rows leaves the commit checkboxes unchanged. Use the checkbox next to a directory to include or exclude its files. In staging mode, press Space to stage or unstage the selected rows on the same side of the index.

**View Options** controls directory grouping, staging groups and unversioned files. Turn on **Preview Diff** to browse changes in a single preview tab. Double-click a file to keep its diff open. **Select Opened File** reveals the active file and expands its parent directories. Use **Stash** to view Git stashes. Choose **More → Shelf** to open the local shelf.

In checkbox mode, a partially staged file defaults to its staged version. The active changelist collects new tracked edits. Once you make an explicit selection, a refresh will not add other files to it. For eligible text files, choose **Edit Index in Three Panes** in the diff menu. Saving the middle pane only changes the index.

| View | Actions |
| --- | --- |
| Log | Filter by text, hash, ref, author, date or path. Bookmark commits, compare revisions, verify signatures, browse a historic tree, apply selected files, cherry-pick, revert, reset or edit a rebase plan. |
| Files | Find files, edit working text, inspect file or line history, compare annotated revisions across renames, or compare with another revision or the clipboard. |
| Diff | Switch between split and unified views, highlight words or characters, fold, search, compare images, detach a window, stage or unstage files, hunks and lines. |
| Branches and remotes | Create, switch, track, rename or delete local branches. Manage tags and remotes, fast-forward selected branches, compare unique commits, fetch across open repositories, pull or preview commits and files before pushing. |
| Worktrees | Add, open, lock, move, remove or prune worktrees. Find nested repositories and inspect or update submodules. |
| Stashes and shelf | Apply a stash to a new branch. Restore files from a stash or shelf, or preview, export and apply patches. |
| Conflicts | Reopen a paused operation. Use the three-way merge editor, then continue, skip or abort where Git supports it. |

Right-click a file in commit details to apply or reverse selected changes, extract them into a new commit, or remove them from history. Extracting preserves the tip tree and local edits. Removing needs a clean index and no tracked edits. Git replays later commits and may pause for conflict resolution. The log toolbar offers Undo while the branch still points to the completed rewrite.

The file rewrite uses `git commit-tree`, which skips ordinary commit hooks. The application honors `commit.gpgSign` and requires signing when replacing signed commits. It refuses to rewrite commits known to be published on the current protected branch.

Interactive rebase supports linear histories. During a rebase, stage 2 on the left represents the upstream and replayed commits. Stage 3 on the right represents the commit being replayed. For symlink conflicts, select the link target. For submodule conflicts, select the commit to record in the parent index. This leaves the nested worktree untouched. Remote commands use the machine's Git credential helpers and SSH environment.

**Git → Repository Identity and Signing** sets a repository-local name, email, signing format, key ID or public key path and signing default. These settings are shared by linked worktrees. Clearing a field removes its local override. Use a configured signing program or SSH agent for the key itself.

For a merge commit, select the mainline parent when cherry-picking or reverting. In **Git → Rebase**, enter the upstream to exclude from replay. Leave **New base** empty to rebase onto that upstream, or specify a separate destination. You can preserve merges or keep originally empty commits.

The commit options menu supports a custom author, sign-off, signing with your configured key, Git hooks, whitespace checks and checks for added TODO or FIXME markers. The signing and verification tools use your Git configuration.

A push preview uses local remote-tracking refs. Fetch first to refresh them. When fetch and push destinations differ, the preview lists all reachable commits and disables force push. Deleting a remote tag or branch uses an explicit lease for the object shown in the preview. Bushlark protects `main` and `master` from remote deletion and force pushes.

## Keyboard shortcuts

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

In **Settings → Appearance**, choose **Light** or **Dark**. Each mode stores its own accent, background, text, added and removed colors. Choose a swatch, enter `#RRGGBB`, or click the color next to the hex value to adjust hue, saturation and lightness. The app adjusts contrast for text and diff highlights. Use the small reset button to restore one color or **Reset theme** for all five colors in the current mode. Preview a theme across all windows, then click **Apply** to save or **Cancel** to restore the previous theme. The interface uses the macOS system font by default. Code uses JetBrains Mono.

The native client stores preferences, recent worktrees and changelists in `~/Library/Application Support/com.yangsonhung.bushlark/settings.json`. It does not import preferences from the previous web view. Git supplies the repository's commits, refs, index and in-progress operations directly.

## Build an installer

On an Apple silicon Mac, run the [Rust packaging tool](xtask/src/package.rs) from the repository root.

```sh
cargo xtask package-macos
```

Find the app in `target/macos/Bushlark.app` and the DMG, `SHA256SUMS` and local Homebrew cask in `target/macos/<version>/`. The tool collects dependency licenses, checks the arm64 binary and ad hoc signature, launches the signed app in a hidden window, and verifies the disk image. The bundle requires macOS 13.3 or later. See the [acceptance record](docs/features/2026-11-30-MacOSClient/overview.md) for the tested configuration.

When publishing a DMG online, offer the complete corresponding source for that build at no extra charge alongside the download. Include the scripts used to build and install it. See [GPLv3 section 6](LICENSE).

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets -- -D warnings
cargo test --locked --workspace --release
cargo xtask verify-native
```

The last command drives hidden native windows against isolated temporary Git repositories. Run it in a graphical macOS session. The distribution build leaves the test driver disabled.

## Documentation and licensing

- [Architecture](docs/architecture/ARCHITECTURE.md), [technology choices](docs/architecture/ANALYSIS.md) and [client acceptance record](docs/features/2026-11-30-MacOSClient/overview.md)
- [Contributing guidelines](AGENTS.md) and [issue tracker](https://github.com/YangsonHung/bushlark/issues/new)

Bushlark's original source code is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`). For earlier releases, see the `LICENSE` file at the corresponding Git tag.

Third-party code, fonts, and icons retain their own licenses. The application bundle includes license notices and corresponding source for MPL-covered dependencies in `Contents/Resources/licenses/`.

Git interactions draw on [Rebased](https://github.com/DetachHead/rebased), [OpenIDEA](https://github.com/l0ng-ai/openidea) and [Winc](https://github.com/DEEIX-AI/Winc).

[File icons](resources/licenses/vscode-icons.txt) / [Inter](resources/licenses/inter.txt) / [JetBrains Mono](resources/licenses/jetbrains-mono.txt)
