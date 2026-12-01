# Bushlark

**English** | [简体中文](README.zh-CN.md)

<img src="src-tauri/icons/icon.png" alt="Bushlark app icon" width="88">

Bushlark is a desktop Git client for macOS. Trace changes in the commit graph, compare files side by side, and stage the hunks you want. [Download for macOS](https://github.com/YangsonHung/bushlark/releases/latest)

## Features

- **Repositories.** Create, open, and clone repositories. Reopen recent worktrees, including linked worktrees created with `git worktree`.
- **Commit history.** Browse branch and tag histories in the commit graph. Filter by author, date, or path, then inspect a commit and its changed files.
- **Diff views.** Open comparisons in an editor tab or a separate window. Switch between side-by-side and unified views. In the side-by-side view, ribbons connect corresponding changes and the panes scroll together.
- **Hunk staging.** Stage selected hunks in tracked text files while preserving previously staged changes and unselected edits.
- **Rebase recovery.** Reopen the same worktree to continue or abort an interactive rebase started in the terminal.
- **Settings.** Under **Settings → Appearance**, choose from 12 interface themes or set a separate diff theme. Under **Settings → Fonts**, set the font family for each workspace area. Under **Settings → Language**, choose English (the default) or Simplified Chinese.

## Installation

Bushlark uses system Git (`/usr/bin/git`). The macOS installer uses ad hoc signing.

### Install on macOS with Homebrew

```sh
brew install --cask yangsonhung/tap/bushlark
```

Homebrew downloads the Apple silicon DMG from GitHub Releases and verifies its SHA-256 checksum. [Homebrew tap](https://github.com/YangsonHung/homebrew-tap)

### Manual installation

Download the DMG and the matching `SHA256SUMS` file from GitHub Releases. [Latest release](https://github.com/YangsonHung/bushlark/releases/latest)

| Platform | Installer | System requirements |
| --- | --- | --- |
| Mac with Apple silicon | `Bushlark_<version>_aarch64.dmg` | macOS 13.3 or later |

In the directory containing the DMG, verify the SHA-256 checksum.

```sh
shasum -a 256 -c SHA256SUMS
```

If the checksum matches, open the DMG and drag **Bushlark.app** into **Applications**. Launch Bushlark from **Applications**.

### macOS says the app is damaged

If macOS says that Bushlark.app is damaged and can't be opened, verify that the DMG came from a trusted source and that its SHA-256 checksum matches. After moving the app to **Applications**, run the following command to clear the download quarantine flag for Bushlark, then open it again.

```sh
xattr -dr com.apple.quarantine "/Applications/Bushlark.app"
```

## Quick start

1. Launch Bushlark, click **Open**, and select a repository directory.
2. Select a commit in the graph and double-click a file in the right pane to view its diff.
3. To stage a working tree change, switch to **Changes** in the left sidebar. Open an unstaged file, select a hunk, and click **Stage hunk**.

To resume a rebase, resolve conflicts in the terminal or an external editor, then stage the resolutions with `git add`. Return to Bushlark, refresh the worktree, and click **Continue rebase**.

To open settings, click the gear in the launcher or workbench, or press `⌘,`.

Use the Diff toolbar's display mode menu to move the current comparison between the editor tab and its own window. The choice also applies to the next diff you open. Set this preference in **Settings → Diff → Open Diff as Editor Tab**.

## Development

Use an Apple silicon Mac with Xcode, system Git, Node.js 24.22.3, and pnpm 12.23.0. The Rust version is set in `rust-toolchain.toml`. Install dependencies from the repository root.

```sh
pnpm install --frozen-lockfile
```

### Run the development build

```sh
pnpm build
pnpm tauri dev
```

After editing the frontend, run `pnpm build` again to update the static files loaded by the desktop app.

### Build an installer

```sh
pnpm package:macos
```

After building, this command quits any running Bushlark instance and replaces `target/release/bundle/macos/Bushlark.app`. Find the DMG and `SHA256SUMS` in `target/macos-release/<version>/`, then follow the manual installation steps. [Manual installation](#manual-installation)

### Run tests

```sh
pnpm check:boundaries
pnpm test
cargo test --locked --workspace --release
```

## Documentation

Tauri hosts the React and CodeMirror UI. The frontend uses Feature-Sliced Design (FSD), and the Rust core calls system Git.

- Modules, data flow, and dependency versions. [Architecture](docs/architecture/ARCHITECTURE.md)
- macOS client features, Tauri interfaces, and acceptance scenarios. [Client overview](docs/features/2026-11-30-MacOSClient/overview.md)
- Desktop framework and Git backend choices. [Technology evaluation](docs/architecture/ANALYSIS.md)

## Contributing

Include your macOS and Git versions and steps to reproduce when reporting an issue. Run the relevant tests before submitting a change. [Report an issue](https://github.com/YangsonHung/bushlark/issues/new) [Repository guidelines](AGENTS.md)

## License

Bushlark's original source code is available under the Apache License 2.0. Third-party components are distributed under their own licenses. [Apache License 2.0](LICENSE)

The macOS package includes third-party notices and copies of the corresponding source for MPL-covered Rust dependencies. Find both in the app bundle's `Contents/Resources/licenses/` directory.

## Acknowledgments

Bushlark's Git workflows draw on Rebased. Its interface includes palettes adapted from open-source projects, and its diff editor uses UIW's CodeMirror themes. The app bundles Inter and JetBrains Mono under the SIL Open Font License. [Rebased](https://github.com/DetachHead/rebased) [Interface theme notices](src-tauri/licenses/interface-themes.txt) [Diff theme license](src-tauri/licenses/uiw-codemirror-themes.txt) [Inter license](src-tauri/licenses/inter.txt) [JetBrains Mono license](src-tauri/licenses/jetbrains-mono.txt)
