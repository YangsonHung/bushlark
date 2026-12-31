<p align="center">
  <img src="resources/icons/icon.png" width="96" alt="">
</p>
<h1 align="center">Bushlark</h1>
<p align="center"><strong>A native Git client for macOS. Explore history, commit selected lines and resolve conflicts in one window.</strong></p>
<p align="center">
  <a href="https://github.com/YangsonHung/bushlark/releases/latest">Download for Apple silicon</a> &nbsp; / &nbsp;
  <a href="docs/features/2026-11-30-MacOSClient/guide.md">Workbench guide</a> &nbsp; / &nbsp;
  <a href="https://github.com/YangsonHung/bushlark/issues/new">Report an issue</a>
</p>

<p align="center">
  <strong>English</strong> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.de.md">Deutsch</a> | <a href="README.fr.md">Français</a> | <a href="README.es.md">Español</a> | <a href="README.pt-BR.md">Português (Brasil)</a>
</p>

![Bushlark showing unchecked changes, a combined log for three repositories and the selected commit’s files](resources/screenshots/workbench.png)

## Installation

You need an Apple silicon Mac, macOS 13.3 or later, and system Git. Install with Homebrew from the [Bushlark tap](https://github.com/YangsonHung/homebrew-tap).

```sh
brew install --cask yangsonhung/tap/bushlark
```

To upgrade, run `brew update` followed by `brew upgrade --cask bushlark`.

<details>
<summary>Install from a DMG and verify the download</summary>

Download the Apple silicon DMG and `SHA256SUMS` from the [same release](https://github.com/YangsonHung/bushlark/releases/latest). Run the following command in the directory containing both files.

```sh
shasum -a 256 -c SHA256SUMS
```

If the checksum matches, open the DMG and drag **Bushlark.app** into **Applications**. Discard the image if verification fails. The app is ad hoc signed and has not been notarized by Apple.

</details>

## Your first partial commit

1. Press `⌘O` to open a repository. Check the files you want in **Commit**.
2. Double-click a file. Select a hunk with `F7` or drag across line numbers, then use the toolbar checkbox to include just that selection.
3. Press `⌘K`, enter a message and press `⌘Enter`. The remaining edits stay in your working tree.

**Prefer the Git index?** Enable **Settings → Version Control → Git → Use the staging area**. Stage and unstage buttons change the index immediately.

## Beyond the first commit

- **Follow a change.** Filter the graph by branch, author or path. Inspect a line across renames or compare two commits.
- **Rewrite history.** Split a commit by file or reorder commits in an interactive rebase. Reopen the worktree to resolve a conflict, then continue or abort.
- **Switch projects.** Open a repository in a new window or replace the current project. Each worktree keeps its own terminal and commit draft.
- **Work with submodules.** Use **Git → Submodules** to add, initialize, update or sync a module. Browse the combined history and switch repositories from the title bar.

## Language and settings

Press `⌘,` and select **Language**, or search for a language by its own name. Bushlark supports nine languages starting with v0.7.0.

Preview language, fonts and colors across windows. **Apply** saves and keeps Settings open. **OK** saves and closes. **Cancel** discards only changes made since the last save.

Bushlark stores your tool window layout, favorite branches and commit bookmarks in `.bushlark/workspace.json`. The folder has its own `.gitignore`.

## Run from source

Install Xcode, Rust and Git. From the repository root, run the launcher or open worktrees directly.

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/project /path/to/linked-worktree
```

### Verification

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets -- -D warnings
cargo test --locked --workspace --release
cargo build --locked --release
cargo xtask verify-native
```

The last command drives hidden native windows with isolated temporary repositories. It requires a graphical macOS session.

### Build an installer

```sh
cargo xtask package-macos
```

Find the app at `target/macos/Bushlark.app` and the DMG, checksums and Homebrew cask in `target/macos/<version>/`.

## Development and credits

- [Architecture](docs/architecture/ARCHITECTURE.md) / [Technology choices](docs/architecture/ANALYSIS.md) / [Acceptance record](docs/features/2026-11-30-MacOSClient/overview.md)
- [Contributing guidelines](AGENTS.md) / [GPUI](https://github.com/zed-industries/gpui) / [GPUI Kit](https://github.com/longbridge/gpui-kit)

Bushlark’s workflows draw on [Rebased](https://github.com/DetachHead/rebased), [OpenIDEA](https://github.com/l0ng-ai/openidea) and [Winc](https://github.com/DEEIX-AI/Winc).

## License

Bushlark’s original code is licensed under [GPL-3.0-only](LICENSE). When distributing a DMG online, provide the complete corresponding source and build scripts alongside it at no extra charge. For earlier releases, see the license at the matching tag.

Third-party assets retain their own licenses. The app includes notices and source for MPL-covered dependencies in `Contents/Resources/licenses/`.

[File icons](resources/licenses/vscode-icons.txt) / [Inter](resources/licenses/inter.txt) / [JetBrains Mono](resources/licenses/jetbrains-mono.txt)
