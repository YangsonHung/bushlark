# Bushlark

[English](README.md) | **简体中文**

<img src="resources/icons/icon.png" alt="Bushlark 应用图标" width="88">

Bushlark 是面向 Apple 芯片 Mac 的 Git 客户端。桌面界面使用 Rust、[GPUI](https://github.com/zed-industries/gpui) 和 [GPUI Kit](https://github.com/longbridge/gpui-kit)，通过系统 Git 读写仓库。

## 安装

Bushlark 需要配备 Apple 芯片的 Mac、macOS 13.3 或更高版本以及系统 Git。

### Homebrew

```sh
brew install --cask yangsonhung/tap/bushlark
```

已通过 [Homebrew tap](https://github.com/YangsonHung/homebrew-tap) 安装的用户，请先执行 `brew update`，再执行 `brew upgrade --cask bushlark`。

### 手动安装

从 [GitHub 最新发布页](https://github.com/YangsonHung/bushlark/releases/latest) 下载 Apple 芯片版 DMG 和 `SHA256SUMS`。将两个文件放在同一目录，在该目录执行以下命令。

```sh
shasum -a 256 -c SHA256SUMS
```

校验通过后打开 DMG，把 **Bushlark.app** 拖入**应用程序**。应用采用 ad hoc 签名，未经 Apple 公证。

### macOS 提示应用已损坏

如果 macOS 阻止启动，请核对下载来源和校验值。校验值不匹配时请删除该镜像。也可以[从源码运行](#从源码运行)。

## 从源码运行

安装 Xcode、Rust 和系统 Git。在仓库根目录运行以下命令。首次构建时 Cargo 会下载依赖。

```sh
cargo run --locked --release
```

启动时可以直接传入一个或多个工作树路径。

```sh
cargo run --locked --release -- /path/to/project /path/to/linked-worktree
```

## 用工作台处理变更

1. 从启动页新建、克隆或打开仓库，也可以把仓库目录拖到窗口。每棵工作树使用独立窗口，打开同一工作树的子目录会切回已有窗口。点击顶栏项目名，在已打开的项目和最近项目中选择。直接输入路径或分支名筛选，也可以在菜单里按 `⌘F` 聚焦筛选框。用方向键选择，按 Enter 打开。
2. 在中央提交图中选中一个提交，双击右侧文件查看与第一父提交的差异。单击分支名筛选历史，签出使用分支操作菜单。
3. 在左侧**提交**面板勾选文件。双击文件打开差异，用上下箭头定位区块，或拖动行号选取行。用勾选按钮限定该文件本次提交的范围。暂存按钮会立即修改 Git 索引。
4. 输入说明后按 `⌘Enter`。要先整理暂存区再提交，可在**设置 → 版本控制**启用**使用暂存区提交**。

单击文件或目录可选中行。按住 `⌘` 增减选中项，按住 `⇧` 连选。选中行不会改变提交勾选。点击目录旁的复选框可以批量勾选或取消。使用暂存区时，按空格只处理与当前行同属暂存区或工作区的选中项。

通过**视图选项**切换目录分组、暂存状态分组和未跟踪文件的显示方式。启用**预览差异**后，单击文件可复用预览标签，双击固定打开。**定位当前文件**会展开父目录并滚动到文件所在行。点击**贮藏**浏览 Git stash 记录，点击右侧的图层按钮打开本地搁置记录。

勾选模式下，部分暂存的文件默认只提交已暂存的版本。新发现的已跟踪文件改动会进入活动列表。手动勾选后，刷新不会把新出现的文件自动加入本次提交。若需直接编辑索引，在适用的文本差异菜单里选择**三栏编辑暂存区**。中间一栏的保存操作只更新索引。

| 入口 | 可以完成的操作 |
| --- | --- |
| 提交记录 | 文字、哈希、分支、作者、日期和路径筛选，书签、双提交比较、历史文件树、验签、按文件应用更改、拣选、还原、重置、交互式变基 |
| 文件 | 查找文件、编辑工作区文本、查看文件或选中行的历史、逐行注释、追踪重命名前的版本、与剪贴板比较 |
| 差异 | 双栏或单列、词级或字符级高亮、折叠、搜索、图片对照、独立窗口、整文件或部分暂存与取消暂存 |
| 分支与远程 | 创建、切换、跟踪、重命名与删除本地分支，标签，比较两侧独有提交，管理远程，批量快进分支，获取所有已打开仓库，拉取和预览推送提交及文件 |
| 工作树 | 新建、打开、锁定、移动、移除、清理失效记录，查找嵌套仓库，查看或更新子模块 |
| 贮藏与搁置 | 在新分支恢复 Git stash，按文件恢复贮藏或搁置，预览、导出或应用补丁 |
| 冲突恢复 | 打开暂停的工作树，在三方编辑器选择两侧内容或手动编辑结果，确认后继续、跳过或中止适用的操作 |

在提交详情中右键文件，可以正向或反向应用更改、提取更改到新提交，或从原提交中移除更改。提取会保留分支末端的文件树和本地改动。移除前请先提交或贮藏已跟踪文件的本地改动。后续提交由 Git 重放，冲突可继续或中止。直接完成后，只要分支仍指向本次重写的结果，就能从日志工具栏撤销。

按文件重写历史会调用 `git commit-tree`，普通提交钩子不会运行。客户端遵循 `commit.gpgSign`。重写已签名的提交时需要重新签名。当前受保护分支上的已发布提交不能改写。

交互式变基支持线性提交范围。左侧显示 Git 阶段 2，变基时是上游及已重放的提交。右侧显示阶段 3，变基时是正在重放的提交。符号链接冲突可以选择链接目标。子模块冲突仅更新父仓库索引里记录的提交，子模块工作区的文件保持不变。远程认证沿用本机配置的凭据助手和 SSH 环境。

在 **Git → 仓库身份与签名** 中设置本地作者姓名、邮箱、签名格式、密钥 ID 或公钥路径及默认签名开关。关联工作树共用该配置。清空字段可移除本地覆盖。私钥由现有签名工具或 SSH 代理管理。

拣选或还原合并提交时可以选择主线父提交。使用 **Git → 变基** 时，第一个字段指定重放范围的上游。新基底留空时使用该上游，也可以单独指定新基底、保留合并结构和原本为空的提交。

提交选项支持修改作者、追加 `Signed-off-by`、使用 Git 已配置的密钥签名、运行 Git 钩子、检查空白字符和新增的 TODO 或 FIXME。签名与验签使用本机 Git 配置。

推送预览以本地远程跟踪引用为准。需要最新状态时先获取。推送地址与获取地址不一致时，预览会显示全部可达提交并禁用强推。删除远程分支或标签使用绑定目标对象的租约。`main` 和 `master` 禁止强推和远程删除。

## 快捷键

| 按键 | 操作 |
| --- | --- |
| `⌘O` / `⌘N` | 打开或新建仓库 |
| `⌘1` / `⌘9` / `⌘0` | 文件、提交记录、提交面板 |
| `⌃V` | 查找 Git 操作 |
| `⌘K` / `⌘Enter` | 聚焦提交说明、提交 |
| `⌥⌘Enter` / `⇧⌘K` | 提交并预览推送、推送 |
| `⌃M` / `⌃⌥M` | 提交说明历史与模板、切换修订模式 |
| `⇧⌘M` / `⌥⌘A` / `⌥⌘Z` | 移至更改列表、暂存文件、还原未暂存改动 |
| `⌘T` / `⌘R` | 拉取、刷新 |
| `⌃⇧→` / `⌃⇧←` | 在差异中切到下一个或上一个文件 |
| `⌘D` / `F7` / `⇧F7` | 显示差异、下一处、上一处 |
| `⌘,` | 设置主题、字体、语言、差异与版本控制偏好 |

在**设置 → 外观**中选择**亮色**或**暗色**。两种模式分别保存主题色、背景、文字、新增和删除五项颜色。选择色块后，可点击推荐色、输入 `#RRGGBB` 色值，或点击输入框左侧的色块调整色相、饱和度和亮度。应用会根据实际背景调整文字和差异高亮的对比度。输入框右侧的重置按钮只恢复当前颜色，**恢复默认配色**只重置当前模式。所有窗口同步预览，点击**应用**保存，点击**取消**恢复原主题。界面默认使用 macOS 系统字体，代码使用 JetBrains Mono。

原生版在 `~/Library/Application Support/com.yangsonhung.bushlark/settings.json` 保存新偏好、最近仓库和更改列表。旧版网页存储中的偏好不会自动导入。仓库中的提交、分支、暂存区和 Git 操作进度直接从磁盘读取。

## 构建安装包

运行应用只需要 Rust 构建链和系统 Git。仓库的检查和打包脚本还需要 Node.js，版本见 [`.nvmrc`](.nvmrc)，无需安装 npm 依赖。

```sh
node scripts/package-macos.mjs
```

获取 `target/macos/Bushlark.app`，或在 `target/macos/<版本号>/` 使用 DMG、`SHA256SUMS` 和本地 Homebrew cask。脚本校验 arm64 可执行文件、应用临时签名和磁盘映像，不会退出正在使用的客户端。安装包声明最低系统为 macOS 13.3，已验证环境见[客户端验收](docs/features/2026-11-30-MacOSClient/overview.md)。

## 验证

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets -- -D warnings
cargo test --locked --workspace --release
node scripts/verify-native.mjs
```

最后一条命令在隔离的临时 Git 仓库和隐藏的原生窗口内验证交互，需要有图形会话的 macOS。发布包不启用测试驱动。

## 文档与许可证

- [技术架构](docs/architecture/ARCHITECTURE.md)、[技术选型](docs/architecture/ANALYSIS.md)、[客户端功能和验收边界](docs/features/2026-11-30-MacOSClient/overview.md)
- [项目协作规则](AGENTS.md)、[提交问题](https://github.com/YangsonHung/bushlark/issues/new)

工作流参考 [Rebased](https://github.com/DetachHead/rebased)、[OpenIDEA](https://github.com/l0ng-ai/openidea) 和 [Winc](https://github.com/DEEIX-AI/Winc)。Bushlark 自有源码采用 [Apache 2.0](LICENSE)。第三方许可与适用 MPL 的依赖源码随应用放在 `Contents/Resources/licenses/`。

[文件图标](resources/licenses/vscode-icons.txt) / [Inter](resources/licenses/inter.txt) / [JetBrains Mono](resources/licenses/jetbrains-mono.txt)
