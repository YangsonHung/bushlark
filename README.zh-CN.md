<p align="center">
  <img src="resources/icons/icon.png" width="96" alt="">
</p>
<h1 align="center">Bushlark</h1>
<p align="center"><strong>原生 macOS Git 客户端。在同一个窗口里追踪提交历史、按行提交改动、解决冲突。</strong></p>
<p align="center">
  <a href="https://github.com/YangsonHung/bushlark/releases/latest">下载 Apple 芯片版</a> &nbsp; / &nbsp;
  <a href="docs/features/2026-11-30-MacOSClient/guide.zh-CN.md">工作台指南</a> &nbsp; / &nbsp;
  <a href="https://github.com/YangsonHung/bushlark/issues/new">反馈问题</a>
</p>

<p align="center">
  <a href="README.md">English</a> | <strong>简体中文</strong> | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.de.md">Deutsch</a> | <a href="README.fr.md">Français</a> | <a href="README.es.md">Español</a> | <a href="README.pt-BR.md">Português (Brasil)</a>
</p>

![Bushlark 工作台左侧是尚未勾选的改动，中间合并显示三个仓库的历史，右侧是所选提交的文件](resources/screenshots/workbench.png)

## 安装

需要 Apple 芯片 Mac、macOS 13.3 或更高版本及系统 Git。使用 Homebrew 从 [Bushlark tap](https://github.com/YangsonHung/homebrew-tap) 安装。

```sh
brew install --cask yangsonhung/tap/bushlark
```

升级时依次运行 `brew update` 和 `brew upgrade --cask bushlark`。

<details>
<summary>手动安装 DMG 并校验下载文件</summary>

从[同一发布页](https://github.com/YangsonHung/bushlark/releases/latest)下载 Apple 芯片版 DMG 和 `SHA256SUMS`，放在同一目录，在该目录执行以下命令。

```sh
shasum -a 256 -c SHA256SUMS
```

校验通过后打开 DMG，将 **Bushlark.app** 拖入**应用程序**。校验失败请丢弃镜像。应用采用 ad hoc 签名，未经 Apple 公证。

</details>

## 只提交部分改动

1. 按 `⌘O` 打开仓库，在**提交**面板勾选文件。
2. 双击文件打开差异。按 `F7` 定位区块，或拖动行号选择几行，再用工具栏的勾选按钮将提交范围限定为选中的改动。
3. 按 `⌘K` 输入提交说明，再按 `⌘Enter` 提交。其余改动留在工作区。

**习惯先暂存再提交？** 在**设置 → 版本控制 → Git**中启用**使用暂存区提交**。暂存和取消暂存按钮会立即修改 Git 索引。

## 常用工作流

- **追踪改动。** 按分支、作者或路径筛选提交图，追溯文件改名前的行历史，或比较两次提交。
- **整理历史。** 按文件拆分提交，或通过交互式变基调整提交顺序。遇到冲突时，重新打开工作树即可处理冲突，继续或中止变基。
- **切换项目。** 可以在新窗口打开仓库，也可以替换当前项目。各工作树的终端和提交草稿相互独立。
- **管理子模块。** 在 **Git → 子模块** 中添加、初始化、更新子模块或同步远程地址。选择**全部仓库**浏览多个仓库的提交，点击顶栏切换操作对象。

## 语言与设置

按 `⌘,` 打开设置，选择**语言**，也可以搜索语言的本地名称，如 `Deutsch`。Bushlark 从 0.7.0 版起支持九种语言。

语言、字体和配色会在所有窗口同步预览。**应用**保存并保留弹窗，**确定**保存并关闭，**取消**只放弃上次保存以来的改动。

工具窗口布局、分支收藏和提交书签保存在项目的 `.bushlark/workspace.json` 中。目录里自带 `.gitignore`，本地设置默认不会出现在更改列表中。

## 从源码运行

安装 Xcode、Rust 和 Git。在仓库根目录任选一条命令，打开启动页或直接打开指定工作树。

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/project /path/to/linked-worktree
```

### 验证

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets -- -D warnings
cargo test --locked --workspace --release
cargo build --locked --release
cargo xtask verify-native
```

最后一条命令需要 macOS 图形会话，使用隔离的临时仓库和隐藏的原生窗口验证交互。

### 构建安装包

```sh
cargo xtask package-macos
```

应用位于 `target/macos/Bushlark.app`，DMG、校验文件和 Homebrew cask 位于 `target/macos/<version>/`。

## 开发与致谢

- [技术架构](docs/architecture/ARCHITECTURE.md) / [技术选型](docs/architecture/ANALYSIS.md) / [客户端验收](docs/features/2026-11-30-MacOSClient/overview.md)
- [协作指南](AGENTS.md) / [GPUI](https://github.com/zed-industries/gpui) / [GPUI Kit](https://github.com/longbridge/gpui-kit)

工作流设计参考了 [Rebased](https://github.com/DetachHead/rebased)、[OpenIDEA](https://github.com/l0ng-ai/openidea)、[Winc](https://github.com/DEEIX-AI/Winc)。

## 许可证

Bushlark 自有源码采用 [GPL-3.0-only](LICENSE)。在线分发 DMG 时，请在下载处免费提供完整对应源码和构建脚本。历史版本的许可见对应 Git 标签。

第三方资源保留各自的许可证。应用包中的 `Contents/Resources/licenses/` 包含许可声明及适用 MPL 的依赖源码。

[文件图标](resources/licenses/vscode-icons.txt) / [Inter](resources/licenses/inter.txt) / [JetBrains Mono](resources/licenses/jetbrains-mono.txt)
