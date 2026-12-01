# Bushlark

[English](README.md) | **简体中文**

<img src="src-tauri/icons/icon.png" alt="Bushlark 应用图标" width="88">

Bushlark 是一款 macOS 桌面 Git 客户端。用提交图追查变更，在双栏 diff 中比对文件，再把选中的改动加入暂存区。 [下载安装包](https://github.com/YangsonHung/bushlark/releases/latest)

## 功能

- **仓库管理。** 新建、打开、克隆仓库，或从最近使用的列表打开已有工作树。支持 `git worktree` 创建的工作树。
- **提交历史。** 查看分支和标签的提交图，按作者、日期或路径筛选提交，并查看选中提交的详情与变更文件。
- **文件比较。** 支持编辑器标签页和独立窗口，也可在双栏与单列之间切换。双栏用色带连接对应的变更，支持联动滚动。
- **区块暂存。** 暂存已跟踪文本文件的所选区块，保留已有暂存和其他未选改动。
- **Rebase 恢复。** 重开同一工作树后，可以继续或中止在终端发起的交互式 rebase。
- **设置中心。** 在**设置 → 外观**中可选择 12 款界面主题，也可单独设置 Diff 主题。在**设置 → 字体**中可为各界面区域选择字体。在**设置 → 语言**中可切换英文和简体中文，默认英文。

## 安装

Bushlark 使用系统 Git（`/usr/bin/git`）。macOS 安装包采用临时签名（ad hoc）。

### macOS 使用 Homebrew 安装

```sh
brew install --cask yangsonhung/tap/bushlark
```

Homebrew 会从 GitHub Releases 下载 Apple 芯片版 DMG，并校验 SHA-256。 [Homebrew tap](https://github.com/YangsonHung/homebrew-tap)

### 手动安装

从 GitHub Releases 下载 DMG 和同一版本的 `SHA256SUMS`。 [最新发布](https://github.com/YangsonHung/bushlark/releases/latest)

| 平台 | 安装包 | 系统要求 |
| --- | --- | --- |
| Apple 芯片 Mac | `Bushlark_<版本号>_aarch64.dmg` | macOS 13.3 或更新版本 |

进入 DMG 所在目录，先校验 SHA-256。

```sh
shasum -a 256 -c SHA256SUMS
```

校验通过后打开 DMG，将 **Bushlark.app** 拖到**应用程序**，再从**应用程序**启动。

### macOS 提示应用已损坏

如果系统提示「Bushlark.app 已损坏，无法打开」，先确认 DMG 来源可信，且 SHA-256 校验通过。将应用移入**应用程序**后，可以只清除 Bushlark 的下载隔离标记，再重新打开。

```sh
xattr -dr com.apple.quarantine "/Applications/Bushlark.app"
```

## 快速开始

1. 启动 Bushlark，点击**打开**并选择仓库目录。
2. 在提交图中选中一个提交，双击右侧文件查看 diff。
3. 要暂存工作区的改动，在左侧切到**变更**，打开未暂存文件，选择一个区块并点击**暂存区块**。

恢复 rebase 时，在终端或外部编辑器解决冲突，用 `git add` 暂存结果，再回到 Bushlark 刷新并点击**继续 rebase**。

在启动页或工作台点击齿轮，或按 `⌘,` 打开设置中心。

从 Diff 工具栏的显示方式菜单，可将当前比较移到独立窗口或移回标签页，后续打开 Diff 会沿用所选方式。也可在**设置 → 差异 → 在编辑器标签页中打开 Diff**修改。

## 从源码开发

准备 Apple Silicon Mac、Xcode、系统 Git、Node.js 24.22.3 和 pnpm 12.23.0。Rust 版本由 `rust-toolchain.toml` 指定。在仓库根目录安装依赖。

```sh
pnpm install --frozen-lockfile
```

### 运行开发版

```sh
pnpm build
pnpm tauri dev
```

修改前端后运行 `pnpm build`，更新桌面应用加载的静态文件。

### 构建安装包

```sh
pnpm package:macos
```

该命令会在构建完成后退出正在运行的 Bushlark，再更新 `target/release/bundle/macos/Bushlark.app`。在 `target/macos-release/<版本号>/` 获取 DMG 和 `SHA256SUMS`，按手动安装章节校验和安装。 [手动安装](#手动安装)

### 测试

```sh
pnpm check:boundaries
pnpm test
cargo test --locked --workspace --release
```

## 文档

Tauri 应用使用 React 和 CodeMirror 渲染界面，前端按 FSD 分层。Rust 核心调用系统 Git。

- 模块、数据流和依赖版本。 [技术架构](docs/architecture/ARCHITECTURE.md)
- macOS 功能范围、Tauri 接口与验收场景。 [客户端总览](docs/features/2026-11-30-MacOSClient/overview.md)
- 桌面框架与 Git 后端选型。 [技术选型分析](docs/architecture/ANALYSIS.md)

## 贡献

报告问题时，请附上 macOS 和 Git 版本以及复现步骤。提交修改前运行相关测试。 [提交问题](https://github.com/YangsonHung/bushlark/issues/new) [仓库协作说明](AGENTS.md)

## 许可证

Bushlark 自有源码采用 Apache License 2.0。第三方组件按各自的许可证分发。 [Apache License 2.0](LICENSE)

macOS 安装包含第三方声明和适用 MPL 的 Rust 依赖的对应源码。两者均可在应用包的 `Contents/Resources/licenses/` 目录下找到。

## 致谢

Bushlark 的 Git 工作流受 Rebased 启发。部分界面配色改编自开源项目。Diff 编辑器使用 UIW 提供的 CodeMirror 主题集。应用按 SIL 开源字体许可证分发 Inter 和 JetBrains Mono。 [Rebased](https://github.com/DetachHead/rebased) [界面主题声明](src-tauri/licenses/interface-themes.txt) [Diff 主题许可证](src-tauri/licenses/uiw-codemirror-themes.txt) [Inter 许可证](src-tauri/licenses/inter.txt) [JetBrains Mono 许可证](src-tauri/licenses/jetbrains-mono.txt)
