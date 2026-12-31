# Bushlark macOS 客户端总览

Bushlark 使用 Rust、GPUI 和 GPUI Kit 构建 Apple 芯片 Mac 上的 Git 工作台。一个项目窗口可以包含主仓库和多个已初始化的 Git 子模块。用户可以从标题栏切换窗口，沿提交图浏览历史，选择改动，编辑索引，解决冲突并恢复暂停的 Git 操作。

[启动与安装](../../../README.zh-CN.md) / [工作台指南](guide.zh-CN.md) / [技术架构](../../architecture/ARCHITECTURE.md) / [选型与参考版本](../../architecture/ANALYSIS.md) / [界面实施](frontend-implementation.md) / [Git 实施](backend-implementation.md)

## 工作流对照

三个参考项目的默认窗口、菜单和快捷键不同。桌面交互沿用 Rebased 的工作台布局，结合 OpenIDEA 的 Git 操作和 Winc 的多仓库、差异与提交方式。Bushlark 保留自己的图标、产品名和实现。

| 对照入口 | 在 Bushlark 中的路径 | 判断结果的依据 |
| --- | --- | --- |
| [Rebased 1.1.24](https://github.com/DetachHead/rebased/blob/1.1.24/screenshot.png) 的日志工作台 | 提交与项目树在左侧，分支树与提交图并排，右侧显示文件和提交信息。日志标签分别保存查询条件 | 关闭差异后能返回所选提交。切换历史范围不改写分支 |
| Rebased 1.1.26 的[变更树拖放](https://github.com/DetachHead/rebased/blob/1.1.26/platform/vcs-impl/shared/src/com/intellij/openapi/vcs/changes/ui/ChangesTreeDnDSupport.java)和[列表接收规则](https://github.com/DetachHead/rebased/blob/1.1.26/platform/vcs-impl/shared/src/com/intellij/openapi/vcs/changes/ui/ChangesBrowserChangeListNode.java) | 在提交面板拖动文件、目录或选中的多行。可移入默认列表或自定义列表，也可在[暂存区模式](https://github.com/DetachHead/rebased/blob/1.1.26/plugins/git4idea/backend/src/index/ui/GitStageTree.kt)下暂存与取消暂存 | 浮层显示去重后的文件数，边框指示所属列表。按 Esc 取消。已跟踪文件移动时保留索引版本，未跟踪文件加入 Git 后再分组 |
| [OpenIDEA 的提交与更改列表](https://github.com/l0ng-ai/openidea/blob/72676bb95c42daaee2fd0f343b2f083c97b03925/docs/zh/guide/vcs.mdx) | 提交面板按列表勾选，支持文件、区块和行。可移动文件、切换活动列表、修订提交、改作者、签名、检查新增行和预览推送 | 提交树只包含选择结果。其他改动仍留在索引或工作区，过期确认无法提交新内容 |
| [OpenIDEA 的提交面板](https://github.com/l0ng-ai/openidea/blob/99fed337097be4a73edf4b25b7280c8b8c3fc14c/src/features/vcs/CommitView.tsx) | 在提交和贮藏之间切换。展开目录、选择文件、预览差异、定位文件、按范围暂存或还原 | 选择行和勾选分开处理，筛选后的操作只处理匹配文件，暂存区和工作区内容分别核对 |
| [OpenIDEA 的项目菜单](https://github.com/l0ng-ai/openidea/blob/99fed337097be4a73edf4b25b7280c8b8c3fc14c/src/features/welcome/ProjectPopup.tsx) | 点击标题栏的项目名，筛选、切换窗口或重新打开最近工作树 | 重复打开同一工作树时只聚焦已有窗口，独立差异窗口不出现在项目列表 |
| [Winc 的 Git 工具](https://github.com/DEEIX-AI/Winc/tree/8ce3ed18d5ada89cba43bef327c3dc7606c77f4f/crates/winc-app/src/app/git) | 在各仓库窗口选择勾选或暂存区模式。支持组合差异、分屏差异、图片对照、工作树比较和逐行注释 | 每个工作树独立保留选择、输入和标签。切换仓库时不接受其他工作树的推送确认 |
| [设置与语言](https://www.jetbrains.com/help/idea/settings-preferences-dialog.html) | 延续 Rebased 工作台的工具分类，按 Rebased 的设置截图实现独立窗口、左侧搜索和分类树、右侧概览链接和导航、底部帮助及取消、应用和确定 | 预览时更新界面，未保存的行为选项不影响其他窗口。应用后继续编辑再取消，应保留上次应用的设置 |
| 历史与文件 | 搜索摘要和哈希，按作者、日期、路径、分支、书签、父提交筛选。查看文件历史、选中行历史、历史文件树、父提交与签名。在详情中正向或反向应用文件改动，提取新提交或从原提交移除改动 | 提交顺序和父节点以 Git 为准。根提交和合并提交分别使用空树和第一父提交对照 |
| 分支、标签与远程 | 新建、签出、跟踪、重命名、收藏、删除分支，创建、恢复或推送标签，管理远程，按仓库获取，批量快进分支。拉取、推送或比较两侧独有提交 | 强推和远程删除绑定具体对象。预览不使用本地替换对象。推送与获取地址不同时，展示全部历史并禁用强推 |
| 合并与历史改写 | 从提交菜单发起拣选、还原和重置。变基可另选基底、保留合并和空提交。三方编辑器支持逐块合并、编辑结果、选择符号链接目标或子模块提交 | 重开后识别 Git 保留的操作状态。继续、跳过与中止按当前操作类型提供 |
| [工具窗口](guide.zh-CN.md#调整工具窗口) | 拖动提交、项目、终端和 Git 图标，预览位置后换位或分组。终端和 Git 控制台默认位于底部，通知位于右侧 | 换位不触发点击，取消不改变布局。重新打开仓库后保留布局。隐藏和切换工具时保留会话，关闭会话时结束对应进程 |
| [启动页与项目面板](guide.zh-CN.md#项目面板) | 单击最近项目打开，按目录逐级浏览文件，使用工具栏批量展开、折叠或进入视图选项 | 移除最近记录不打开仓库。项目树保留单一子目录层级，变更树和提交详情继续合并显示连续目录 |
| 贮藏、搁置与补丁 | 从侧栏预览、按文件恢复或创建分支恢复。差异可导出、复制，补丁可从文件或剪贴板应用 | 按文件恢复保留原记录。选择过期或文件基准不符时，写入前返回错误 |
| 工作树与子模块 | 打开或创建关联工作树，锁定、移动、移除和清理。按仓库浏览分支和合并的日志，添加、初始化、更新或同步子模块，获取浅克隆缺少的历史 | 移除工作树前核对未完成操作、改动、忽略文件和搁置记录。含本地项目设置时单独说明并核对内容 |

## 迁移顺序

1. 在原版本上运行 Web 测试、生产构建和核心测试。原有 14 项前端测试和 16 项 Rust 核心测试通过。原版调用契约保存在 Git 历史 `8945770`。
2. 先验证 GPUI Kit 能绘制窗口并接收输入，再迁入仓库会话、历史、差异和写操作。原有的 Git 状态解析、历史分页、图布局和区块定位继续由核心提供。
3. 移除 Tauri 命令层、React 页面、Vite、Web 打包入口和已替换的测试。迁移字体、应用图标和文件图标数据并保留许可。界面和编辑器统一使用自定义主题。原生包直接启动 Cargo 生成的可执行文件。
4. 通过临时仓库、隐藏原生窗口和实际签名应用验证所列路径。跨账户和系统桌面验收单独记录。

## 验收记录

### 0.3.0 安装包

2026-12-29，Apple M4，macOS 26.6.2，`/usr/bin/git` 2.50.1，Rust 1.101.0。验收使用合成工作树、关联工作树与本地裸远程。未使用真实用户仓库进行写入测试。

| 检查项 | 本机结果 |
| --- | --- |
| `cargo fmt --all -- --check` | 工作区格式检查通过 |
| `cargo clippy --locked --workspace --release --all-targets -- -D warnings` | 所有目标的静态检查通过，无警告 |
| `cargo test --locked --workspace --release` | 1 项单元测试和 87 项集成测试通过，0 项失败或忽略 |
| 原生窗口回归 | 23 项隐藏窗口场景通过，核对目录勾选、跨层选择、筛选后还原、窗口切换、主题偏好和实际 Git 内容 |
| macOS 打包 | arm64 应用、许可文件、签名、启动首帧、DMG 和校验和均通过检查 |

构建后在 `target/macos/0.3.0/` 校验 `SHA256SUMS`，对本地 cask 运行 `ruby -c bushlark.rb`。通过 `hdiutil attach -nobrowse -readonly` 挂载 DMG，对镜像内的应用运行 `codesign --verify --deep --strict`，将二进制和资源目录与直接构建的应用逐项比对。镜像内 `Contents/MacOS/bushlark --check-startup` 完成隐藏首帧后退出，镜像已卸载。`otool -L` 的动态库清单包含 AppKit 和 Metal，未发现 WebKit。

### 工具窗口

2026-12-30 在 Apple M4、macOS 26.6.2、`/usr/bin/git` 2.50.1 和 Rust 1.101.0 上，使用临时工作树、本地裸远程和隔离的终端环境验收。

`cargo test --locked --workspace --release` 通过 1 项单元测试和 87 项集成测试。`cargo xtask verify-native` 通过 27 项原生窗口场景，包括文件树、分支折叠、日志筛选、工具窗口布局与会话保留。

`cargo build --locked --release` 构建成功，`target/release/bushlark --check-startup` 正常退出。格式检查和所有目标的 Clippy 检查均通过。

使用 GPUI Kit 驱动在 760 × 480 至 1730 × 990 的隐藏窗口内拖放图标、合并与拆分面板、调整分隔条并重置布局。用 `pwd` 核对起始目录，用 `$$` 核对隐藏和移动前后的进程。关闭一个运行中的会话需确认，确认后该进程退出，其他标签仍能使用。

在获取完成提示仍可见时点击铃铛，右侧通知与底部 Git 控制台可同时显示操作结果。模拟索引锁冲突后，错误提示不遮挡保存按钮，解除锁后能再次保存原草稿。

### Rust 开发工具

2026-12-30 在上述环境中，将 `PATH` 限定为 Rust 工具链和 macOS 系统目录。运行 `cargo xtask verify-native`，27 项回归的通过记录及顺序与 0.4.0 一致。验证暂存区保存和后台提交时，临时仓库通过 Git 钩子调用同一份 Rust 可执行文件。

运行 `cargo xtask package-macos` 时，将 `CARGO_TARGET_DIR` 指向含中文和空格的临时目录。只读挂载 DMG 后，签名、arm64 架构、启动检查、SHA-256 和本地 cask 校验均通过。与已安装的 0.4.0 比对，Info.plist、图标、404 项依赖的许可证清单及 MPL 源码归档逐字节一致。另在临时目录中放入无关文件、符号链接或标识符不同的应用，打包均拒绝覆盖。

### 历史与长列表

在一个完整的本地合成仓库中生成 100,800 个可达提交，含 503 个合并提交。该仓库没有预建 commit-graph。在单独的构建目录启用 `driver,gpui-kit/driver-in-release`，先验证五页加载，再用优化构建启动五个独立进程，视口 1360 × 820，从启动进程计时到首条摘要可见，并核对显示的提交哈希。保留系统文件缓存。

| 五次耗时，毫秒 | 中位数 | 上限要求 |
| --- | --- | --- |
| 646.26、634.46、593.04、609.37、617.22 | 617.22 毫秒 | 中位数不超过 1.5 秒，单次不超过 2.5 秒 |

首次运行单独检查翻页，首行可见耗时 1,591.12 毫秒，未计入后续五次独立进程的中位数。将五页共 1,000 个完整对象 ID 与 `/usr/bin/git rev-list --topo-order --max-count=1000 HEAD` 逐项比较，顺序一致，跨页线段与下一行衔接。另用 1,528 个提交的历史滚动到根提交并查询第 1,000 条之后的书签。上述耗时只对应这个合成仓库与隐藏窗口，不能用作 Finder 冷启动时间。

在含 1,400 个变更文件的工作区，使用 1020 × 659 视口和相同的优化构建设置交替运行五组。改造前每次挂载 1,400 个文件勾选框，启用虚拟列表后每次为 13 个。通过筛选打开最后一项，核对真实补丁，并用键盘跨视口移动选中项。另用一个修改 1,400 个文件的提交核对右栏目录排序和键盘定位。

在 1100 × 680 的隐藏窗口中，用 `driver` 调试构建打开 1,400 个已跟踪文件均被修改的合成工作树。首屏观察到 17 个复选框。按 End 到达最后一个文件并打开差异，再全部折叠、按文件名筛选、退出筛选和定位当前文件。所选路径和差异一致。

### 写入保护复测

- 清空临时仓库作者配置后，通过客户端填写姓名和邮箱并完成提交，核对提交作者。修改外部配置后，过时设置无法覆盖新值。
- 对合并提交分别选择两个主线父提交拣选再还原。换基底后验证合并、空提交和文件内容。保护检查分别覆盖有本地提交和无本地提交的分支。
- 从较早的线性提交中提取带换行和通配符的文件。后续提交的文件树、原作者、真实索引和本地编辑保持不变。验证移除文件后的成功重放、冲突中止和撤销。已发布拆分后的首个提交或分支已经移动时，旧撤销请求被拒绝。
- 自定义抓取规则将 `origin/build` 映射到 `release/build`。在两个远端分支对象相同时，远程删除仍只影响实际映射的分支。多条规则产生歧义会使请求失效。
- 在一次确认后改动 HEAD、索引或文件，旧计划被拒绝。选中单个更改列表后，外部新增的其他改动不会自动进入这次提交。独立差异窗口从另一个仓库发起还原时，主窗口先切回来源仓库并标明完整路径。
- 已跟踪文件被含本地文件的目录替代时，整仓贮藏会检查 HEAD，保留索引时也检查暂存路径。分支分叉后，合并前同样先检查可能被覆盖的忽略文件。
- 构造会覆盖被忽略文件的重置、拣选、还原和变基恢复。危险路径被拒绝，原操作仍可继续。复查覆盖外部变基的 `reset onto`、`merge -C`、`log.showRoot=false`，以及同名文件与目录相互替换。另用替换对象和 Unicode NFC、NFD 两种同名路径，验证移除提交内文件及撤销操作都能保留本地内容。
- 以本地裸仓库核对推送内容。附注标签被换成指向相同提交的轻量标签后，旧远程删除请求失败。删除本地标签后恢复，原标签对象不变。另用 SSH 测试密钥确认签名提交能通过系统 Git 验签。
- 一个窗口预览关闭暂存区模式，另一个窗口提交。只有已暂存的文件进入新提交，未暂存文件的工作区内容不变。另在一个窗口展开项目菜单，从另一项目的独立差异窗口还原区块，确认框只出现在来源项目。
- 打开两个仓库与一棵关联工作树，获取时每个 Git 公共目录执行一次远程获取。批量快进只移动所选且可以快进的分支。另一个工作树的修改仍保留。
- 处理符号链接和子模块冲突后继续合并。前者保留链接目标文件内容，后者只更新父仓库记录的提交。子模块指针补丁必须显式应用到索引。选择工作区会显示无法应用的原因。

### 多语言与设置

2026-12-31 在 Apple M4、macOS 26.6.2、`/usr/bin/git` 2.50.1 和 Rust 1.101.0 上执行 `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --release --all-targets -- -D warnings`、`cargo test --locked --workspace --release`、`cargo build --locked --release` 和 `target/release/bushlark --check-startup`。格式、静态检查、构建和启动通过，1 项单元测试和 87 项集成测试通过。

`cargo xtask verify-native` 通过 27 个隐藏窗口场景，覆盖旧版中文偏好迁移、搜索语言、应用后取消、重启和跨窗口提交。另用 GPUI Kit 驱动在启动页逐一切换九种语言并核对按钮文字，确认 Esc 撤销未保存的预览。在仓库加载前后分别打开设置，搜索框均能保留焦点并响应方向键。使用损坏的临时配置文件时，点击确定保留语言预览和弹窗，取消后恢复原语言，配置文件内容不变。以 760 × 480 窗口检查法语外观和语言页、巴西葡萄牙语字体页。首次验收时七份新增词典各包含 716 个英文键，已核对命名占位符和快捷键。九份 README 的语言互链、命令块和本地链接已核对。

### 独立设置窗口

同一环境下重新执行格式、Clippy、工作区 Release 测试、Release 构建及启动检查，1 项单元测试和 87 项集成测试通过。使用 `cargo xtask verify-native` 核对独立设置窗口的创建与关闭、树形导航、起始页持久化、预览撤销、颜色校验和其他工作树的提交来源。27 项原生窗口场景通过。以 926 × 700 点的英文深色窗口对照参考截图，另检查中文界面与 720 × 440 点的法语浅色布局。七份词典已更新为各 729 个英文键。

### 语言和快捷键下拉选择

同一环境下，`cargo fmt --all -- --check`、`cargo clippy --locked --workspace --release --all-targets -- -D warnings`、`cargo test --locked --workspace --release`、`cargo build --locked --release` 和 `target/release/bushlark --check-startup` 通过。1 项单元测试、87 项集成测试和 `cargo xtask verify-native` 的 27 个原生窗口场景均通过。

在隔离的临时工作树中通过 GPUI Kit 驱动依次选择九种语言和六套[快捷键方案](guide.zh-CN.md#快捷键)。逐套核对全局搜索按键、应用前后行为、取消和重启后的已保存值。在 macOS System Shortcuts 下，工作台的 `⌃C` 打开全局搜索，终端聚焦时按 `⌃C` 不打开搜索。检查了 926 × 700 和 720 × 440 点布局。工具提示从实际绑定生成，移除包含固定键位的重复翻译后，七份词典各有 720 个英文键。

### 工作台定位与 VS Code 快捷键

2026-12-31 在 Apple M4、macOS 26.6.2、系统 Git 2.50.1 和 Rust 1.101.0 上运行 `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --release --all-targets -- -D warnings`、`cargo test --locked --workspace --release`、`cargo build --locked --release`、`target/release/bushlark --check-startup` 和 `cargo xtask verify-native`。格式、静态检查、构建和启动通过，2 项单元测试、87 项集成测试和 27 个原生窗口场景通过。

用 GPUI Kit 隐藏窗口从启动页进入临时仓库。可用区域为 1710 × 1019 点时，1520 × 910 点的工作台左右各留 95 点，上下分别留 54 和 55 点。调整启动页和工作台大小后往返两轮验证各自的边界。小屏幕和越界位置由几何单元测试覆盖，未实际跨显示器拖动。

选中 [VS Code 预设](guide.zh-CN.md#快捷键)保存后，验证 `⌘B` 隐藏侧栏、`⇧⌘E` 恢复项目文件，`⌘K` 后接 `⌘S` 可覆盖已固定的起始页直达快捷键设置。另用临时仓库验证了命令搜索、提交面板、日志搜索、终端切换和新建、Git 控制台、差异换行和关闭仓库。

### 石墨灰暗色主题

2026-12-31 在 Apple M4、macOS 26.6.2、系统 Git 2.50.1 和 Rust 1.101.0 上运行 `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --release --all-targets -- -D warnings`、`cargo test --locked --workspace --release`、`cargo build --locked --release`、`target/release/bushlark --check-startup`、`cargo run --locked -- --check-startup` 和 `cargo xtask verify-native`。格式、静态检查、构建以及开发版和 Release 版启动检查通过。3 项单元测试、87 项集成测试和 27 个隐藏窗口场景通过。

使用临时仓库对照[工作台](../../../resources/screenshots/workbench.png)、设置、终端、分栏与统一差异的原生截图。另检查亮色、自定义紫色主题和中英文界面。按 sRGB 相对亮度计算下列取样的对比度，参考 WCAG 2.2 的[普通文字](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html)和[非文字控件](https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html)标准。

| 取样位置 | 前景 | 背景 | 对比度 |
| --- | --- | --- | --- |
| 提交标题 | `#C9CDD1` | `#242527` | 9.60∶1 |
| 作者和日期 | `#A8ABAE` | `#242527` | 6.65∶1 |
| 输入框占位文字 | `#ACAFB2` | `#414244` | 4.56∶1 |
| 输入框边框与侧栏 | `#737679` | `#2B2C2D` | 3.06∶1 |
| 修改词上的函数名 | `#B0C4DC` | `#3C4C5E` | 4.93∶1 |
| 搜索命中的代码 | `#C9CDD1` | `#544A3D` | 5.42∶1 |

调整前提交标题为 14.03∶1，修改词上的函数名为 2.74∶1。[主题测试](../../../src/ui/theme.rs)检查默认暗色的选中行、输入框和八类语法文字。截图取样只代表上述配色与状态。

### 目录高亮与文件计数

2026-12-31 在上述 macOS 环境使用 GPUI Kit 驱动打开含两级以上目录和 5 个已修改文件的临时仓库。单击 `frontend` 后，原先只有 1 行被选中，截图中却有 7 行高亮。修复后在中文暗色和英文亮色下逐行核对，单击、`⌘` 多选、`⇧` 连选和方向键导航的高亮都与实际选中行一致。变更树、项目树和提交详情的目录名后不再显示文件数，顶层更改分组仍显示总数。

单击目录名后 5 个文件的勾选状态不变。取消勾选 `apps/client` 仅影响其下的 3 个文件，其他 2 个保持勾选。重新勾选并折叠、展开父目录后，勾选状态保持不变。操作前后的 `git status --porcelain` 输出一致。

重新执行[暗色主题验收](#石墨灰暗色主题)中的格式、Clippy、工作区测试、构建及两种启动检查，全部通过。工作区测试共 90 项，`cargo xtask verify-native` 的 27 个场景也全部通过。

### 暗色玻璃窗体与状态色

2026-12-31 在 Apple M4、macOS 26.6.2、macOS SDK 26.5、系统 Git 2.50.1 和 Rust 1.101.0 上运行 `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --release --all-targets -- -D warnings`、`cargo test --locked --workspace --release`、`cargo build --locked --release`、`target/release/bushlark --check-startup`、`cargo run --locked -- --check-startup` 和 `cargo xtask verify-native`。格式、静态检查、构建和启动通过。4 项单元测试、87 项集成测试和 27 个原生窗口场景通过。

在隔离的临时仓库中打开两个工作台和一个设置窗口。检查 AppKit 视图层级，开启时从后到前为窗后模糊、`NSGlassEffectView` 和 GPUI 内容，关闭后只保留 GPUI 内容。重复切换没有增加图层数量。缩放至 845 × 550 点后，玻璃层仍与绘制区域对齐。核对了跨窗口预览、取消、应用、亮暗切换及重启后的偏好。九种界面语言都在 720 × 440 点的设置窗口中验证了开关标签和可操作范围。

默认暗色下，提交框占位文字在实色背景上的对比度为 6.35∶1，分栏差异中高亮修改词上的函数名为 6.06∶1。测试也将玻璃层的两端色值与纯白背景合成，分别检查标题栏和侧栏的文字对比度。GPUI 截图能核对透明度和排版，系统合成后的折射随桌面背景变化。旧版 macOS 的模糊效果未在实体机上复测。

### 原生菜单与多仓库项目

2026-12-31 在 Apple M4、macOS 26.6.2、系统 Git 2.50.1 和 Rust 1.101.0 上，使用临时 Git 仓库、隔离的用户设置和 GPUI Kit 原生窗口验证。操作入口见[工作台指南](guide.zh-CN.md#打开项目与本地设置)。

| 场景 | 实测结果 |
| --- | --- |
| macOS 菜单和顶栏 | 核对 11 个顶层菜单。从文件菜单打开最近项目并取消，导航菜单新增日志标签，Git 菜单打开子模块面板。从顶栏的切换分支子菜单签出本地分支，核对 `git branch --show-current`。另验证新建文件和目录、全部保存、跳转、在仓库根目录运行命令和离线指南 |
| 打开项目 | 九种语言在 760 × 480 点窗口内均能完整显示三个按钮。回车新开窗口，Esc 取消。选择当前窗口后，在放弃草稿的确认框取消，原项目、打开偏好和目标目录保持不变。确认替换后重启，验证记忆与恢复询问 |
| 本地配置 | 布局、分支收藏和书签能由另一份用户设置重新读出，普通 `git status --porcelain` 保持干净。只读目录、符号链接、损坏或受版本管理的工作区文件、不能排除配置的既有忽略规则均保留原内容。关联工作树有额外的 `.env`、临时文件或改过的配置时，移除被阻止 |
| 多仓库操作 | 主仓库与两个子模块使用同名分支和文件。展开目录、打开、保存、查看文件历史和签出均定位到目标子模块。在子模块提交后，主仓库和相邻仓库的 HEAD 不动，主仓库暂存区不变。另核对含空格的嵌套路径、隐藏草稿与单独打开子模块的第二个窗口 |
| 合并日志 | 三个仓库的 740 条提交可分页到底。切回标签后列表和详情都恢复至同一提交。用方向键跨仓库选择提交。筛选期间在外部初始化子模块，新仓库沿用现有查询 |
| 子模块写入 | 添加、同步和初始化仅影响选中路径。含星号的目录名不扩展到相邻文件。已有暂存内容得以保留，`.gitmodules` 已修改时禁止自动暂存。外部取消初始化后，保留草稿的旧会话拒绝读取和创建分支 |

`cargo fmt --all -- --check`、`cargo clippy --locked --workspace --release --all-targets -- -D warnings` 和 `git diff --check` 通过。`cargo test --locked --workspace --release` 通过 4 项单元测试和 87 项集成测试，`cargo xtask verify-native` 通过 28 个场景。`cargo build --locked --release` 构建成功，`target/release/bushlark --check-startup` 和 `cargo run --locked -- --check-startup` 均输出 `Bushlark 0.6.0 ready`。七份翻译词典各含 774 个界面键，和源码中的英文键一致。

### 启动页与项目顶栏

2026-12-31 在 Apple M4、macOS 26.6.2、系统 Git 2.50.1 和 Rust 1.101.0 上，使用独立的临时目录和 GPUI Kit 驱动对照 Rebased 启动页与顶栏。尺寸约定见[启动页设计](../../../DESIGN.md#启动页)和[项目顶栏设计](../../../DESIGN.md#项目顶栏)。

- **启动页**　两张图均为 824 × 650 点、1648 × 1300 像素。对照左侧导航、右侧搜索和操作区、两条最近项目。修正导航文字居中以及搜索图标偏右后，分栏线、按钮位置和项目图标起点与参考图对齐。背景、分隔线、导航选中底色和操作按钮填充取样分别为 `#2B2B2B`、`#404040`、`#304C80`、`#4C5052`。路径与分支使用 `#939393`，在默认背景上对比度约 4.61∶1。保留 Bushlark 图标和版本，左栏提供快捷键入口。
- **项目顶栏**　核对[工作台](../../../resources/screenshots/workbench.png)和两组不同颜色的项目。顶栏高 41 点，项目图标左边缘在 93 点，中心在 103 点。更新、推送、搜索和设置四个图标的常态背景透明。两个项目的顶栏在右侧均回到中性灰。系统窗口按钮和桌面合成效果不在 GPUI 绘制层截图内。
- **交互与尺寸**　在 760 × 480 点下检查九种语言的启动页，收窄左栏后日语和法语搜索提示完整。验证方向键、路径和分支筛选、双击、移除最近记录、空列表、复用设置窗口和重开项目。使用长项目名、长分支名、子模块和领先提交数复现顶栏重叠，调整后依次核对各按钮的点击边界。另检查亮色、关闭玻璃和自定义配色。并行构建时有一次首帧截图未显示应用图标，单独重复三次启动，首次采集及空闲后均正常显示。

`cargo fmt --all -- --check`、`cargo clippy --locked --workspace --release --all-targets -- -D warnings`、`cargo test --locked --workspace --release`、`cargo build --locked --release`、`target/release/bushlark --check-startup`、`cargo run --locked -- --check-startup` 和 `cargo xtask verify-native` 均通过。工作区共 91 项测试，原生窗口共 28 个场景。七份词典各含 778 个界面键。

### 提交勾选与日志筛选

2026-12-31 在 Apple M4、macOS 26.6.2、系统 Git 2.50.1 和 Rust 1.101.0 上，使用临时工作树和 GPUI Kit 隐藏窗口核对[提交选择](guide.zh-CN.md#选择与暂存)和[日志筛选](guide.zh-CN.md#筛选提交记录)。目录计数以本次验收为准。

| 场景 | 实测结果 |
| --- | --- |
| 首次打开与刷新 | 已跟踪、未跟踪和已暂存的改动在勾选模式下均不自动勾选。手动勾选后出现新文件，原选择保留，新文件未勾选。提交后再编辑同一文件，勾选保持为空 |
| 变更树与差异 | 2 倍密度截图中的方框边长 32 像素，点击区域为 18 × 22 点。选择一个差异区块时，文件和目录显示半选。勾选整份文件后，两处差异全部勾选。切换勾选未改写 Git 索引 |
| 目录与筛选 | 变更树中两个文件的目录按文件名筛选后显示一个文件。项目树和右侧提交详情没有新增目录计数。窄窗口的版本信息与差异操作分行显示 |
| 作者 | 同名不同邮箱的提交分开匹配，换名后使用相同邮箱的提交仍可找到。邮箱含加号和点号时，能与提交说明的正则筛选同时生效。重新打开后可选最近使用过的条件 |
| 路径与仓库 | 路径搜索拒绝越出仓库的相对路径。目录树支持方向键展开、选目录和选文件。三个仓库连续勾选时，菜单位置不变。只剩一个来源时不能再取消，清除路径筛选保留作者条件。筛选前后核对三份 HEAD、索引和工作区状态，结果一致 |
| 语言与尺寸 | 在 760 × 480 点窗口检查九种语言的作者和路径菜单。法语目录树入口调整后可完整显示。目录树搜索无结果时禁用「应用」，清空搜索后恢复 |

`cargo fmt --all -- --check`、`git diff --check` 和 `cargo clippy --locked --workspace --release --all-targets -- -D warnings` 均通过。`cargo test --locked --workspace --release` 通过 4 项单元测试和 87 项集成测试，`cargo xtask verify-native` 通过 28 个原生窗口场景。`cargo build --locked --release`、`target/release/bushlark --check-startup` 和 `cargo run --locked -- --check-startup` 均通过。七份翻译词典的 784 个界面键与源码一致。

### 启动页单击与项目面板

2026-12-31 在 Apple M4、macOS 26.6.2、系统 Git 2.50.1 和 Rust 1.101.0 上，使用 GPUI Kit 隐藏窗口、隔离的偏好目录和临时仓库核对[项目面板](../../../DESIGN.md#项目面板)。

- 单击最近项目或筛选后的项目均可打开。点击 × 移除记录后仍停留在启动页。回车打开、按完整路径匹配和两种窗口尺寸的恢复均通过。
- 项目树初始只显示 `.agents`、`.claude` 和 `.cursor` 等一级目录。展开 `.agents` 后才显示 `skills`。逐级展开、全部展开、全部折叠、首字符过滤和 Esc 返回均通过。右侧提交详情仍可合并显示单一子目录。
- 通过新建菜单创建目录和文件。用「行为 → 定位当前文件」定位图片与历史快照。验证切换排序和视图、移动面板、在侧边调整宽度、在底部调整高度。移除项目图标后重启仍保持隐藏，可通过侧栏的更多菜单恢复。
- 九种语言在 760 × 480 点窗口内均可显示五个工具栏按钮和九个一级菜单项。放大窗口后侧栏恢复常规布局。七份翻译词典各有 800 个界面键，与源码一致。

`cargo xtask verify-native` 通过 28 个场景，`cargo test --locked --workspace --release` 通过 91 项测试。`cargo fmt --all -- --check`、`cargo clippy --locked --workspace --release --all-targets -- -D warnings`、`cargo build --locked --release` 和 `target/release/bushlark --check-startup` 均通过。

### 工具窗口拖放与提交工具栏

2026-12-31 在 Apple M4、macOS 26.6.2、系统 Git 2.50.1 和 Rust 1.101.0 上，使用 GPUI Kit 隐藏窗口和临时仓库核对[拖放设计](../../../DESIGN.md#工具窗口拖放)。

| 操作 | 实测结果 |
| --- | --- |
| 从同组改为上下分栏 | 从「项目」在「提交」上方的同组排列开始。拖至左下后，其他图标让出空位。直接移回虚线框或逐步移回再松手，均保持上方提交、下方项目。1370 × 852 点窗口内，虚线框和放下后的项目图标顶部都位于 91 点 |
| 切换与取消 | 拖到另一个图标上，提示交换对象。拖到日志中间松手或按 Esc，布局文件的修改时间不变。交换未打开的终端与 Git 图标不会启动终端 |
| 不同窗口与语言 | 在 760 × 480 点窗口核对简体中文、法语和德语。提示靠右时移到图标左侧。分别检查亮色和暗色下的侧栏与底部预览 |
| 提交面板 | 工具栏末尾不再显示预览和筛选按钮。通过眼睛菜单开启和关闭预览，检查切换文件时复用标签。通过菜单或在变更树中按 `⌘F` 筛选文件，按 Esc 退出。筛选后还原目录只影响匹配文件 |

`cargo xtask verify-native` 通过 28 个场景，`cargo test --locked --workspace --release` 通过 91 项测试。`cargo fmt --all -- --check`、`cargo clippy --locked --workspace --release --all-targets -- -D warnings`、`cargo build --locked --release` 和 `target/release/bushlark --check-startup` 均通过。

### 提交面板滚动

2026-12-31 在 Apple M4、macOS 26.6.2、系统 Git 2.50.1 和 Rust 1.101.0 上，使用 GPUI Kit 隐藏窗口验证[变更树滚动](frontend-implementation.md#交互验证)。临时仓库包含 5 个暂存文件和末尾 1 个未跟踪文件。修复前运行 `cargo xtask verify-native`，滚到底后复选框下方只剩 5 点，横向滚动条遮住末行。修复后，同一用例通过。

另用 11 个已修改文件和 1 个未跟踪文件复现多层目录。横向溢出时末行下方留出 20 点，包含 16 点的滚动条。筛选为短文件名后恢复 4 点底部间距。核对滚轮、两个方向的滑块拖动、Home 和 End、目录折叠与展开，以及 760 × 480 点窗口。勾选后 Git 索引和工作区状态保持不变。

将面板从 283 点加宽至 511 点再缩回，底部间距随横向滚动条的消失与出现从 20 点变为 4 点，再恢复到 20 点。`cargo xtask verify-native` 通过 29 个场景，`cargo test --locked --workspace --release -j 3 -- --test-threads=3` 通过 91 项测试。`cargo build --locked --release`、`target/release/bushlark --check-startup` 和 `cargo run --locked -- --check-startup` 均通过。

### 变更树文件拖放

2026-12-31 在 Apple M4、macOS 26.6.2、系统 Git 2.50.1 和 Rust 1.101.0 上，使用临时仓库比对[移动更改列表](guide.zh-CN.md#拖动文件到更改列表)的结果。在 Rebased 1.1.26 中，通过「移至其他更改列表」分别将未跟踪文件移入默认和自定义列表。`git status --porcelain` 显示新增文件已暂存，提交复选框未勾选。电脑工具的模拟拖动只触发选中，未捕获 Rebased 原生拖动浮层。浮层位置、数量和高亮按该版本的[拖动图像](https://github.com/DetachHead/rebased/blob/1.1.26/platform/platform-impl/src/com/intellij/ide/dnd/aware/DnDAwareTree.java)、[目标高亮](https://github.com/DetachHead/rebased/blob/1.1.26/platform/platform-impl/src/com/intellij/ide/dnd/Highlighters.java)和[来源校验](https://github.com/DetachHead/rebased/blob/1.1.26/platform/vcs-impl/shared/src/com/intellij/openapi/vcs/changes/ui/ChangesViewDnDSupport.kt)核对。

在 Bushlark 的 GPUI Kit 隐藏窗口中实际发送鼠标按下、移动和松开事件，并直接读取 Git 索引和本地列表验证结果。

| 场景 | 实测结果 |
| --- | --- |
| 多选与目录 | 选中父目录和其中一个文件后拖动，文件数不重复。放到列表内文件或目录时使用所属列表。已折叠的目标保持折叠 |
| 混合移动 | 部分暂存的已跟踪文件和未跟踪文件一同移入自定义列表，仅新增文件写入索引。原文件的暂存内容和后续工作区修改分别保留 |
| 取消与错误 | 按 Esc、在日志区域松手、暂存区锁定、源文件消失或同名路径已有暂存删除时，目标列表不会错误接收文件 |
| 连续拖动与重开 | Git 写入引发的重复刷新不会中断下一次拖动。活动列表与指定目标不同，移回默认列表后重新打开，文件归属保持正确 |
| 长列表与暂存区 | 可以从列表底部向上拖至首屏。启用暂存区后可拖到空的已暂存分组，再拖回未暂存分组，跨层混合选择被拒绝 |
| 两个仓库窗口 | 在一个窗口按下未跟踪文件，在另一个窗口的更改列表上松手。目标没有高亮，两边的索引和目标列表均保持不变 |

`cargo xtask verify-native` 通过 30 个场景，`cargo test --locked --workspace --release -j 3 -- --test-threads=3` 通过 91 项测试。`cargo fmt --all -- --check`、`cargo clippy --locked --workspace --release --all-targets -- -D warnings`、`cargo build --locked --release -j 3` 和 `target/release/bushlark --check-startup` 均通过。

### 0.7.0 项目设置保护

2026-12-31 在 macOS 26.6.2、系统 Git 2.50.1 和 Rust 1.101.0 上，通过 GPUI Kit 隐藏窗口和临时 Git 仓库验证了以下操作。

- 在外部切换到已跟踪 `.bushlark/workspace.json` 的分支，编辑该文件后添加书签。文件中的未提交内容保持不变。
- 打开仓库前或在放弃旧项目草稿的确认框中删除目标仓库已跟踪的 `.bushlark/.gitignore`，应用均未重建该文件。打开仓库后删除本地忽略文件，再添加书签，应用没有覆盖原有配置。
- 在主仓库第二个日志标签中搜索无匹配结果的文本，再从项目树打开子模块文件。回到合并日志时，主仓库和两个子模块的提交都可见。
- 将配置目录设为只读，添加书签并关闭窗口。恢复写权限并重新打开后，书签从用户设置同步回工作区。

## 验收边界

- 表中的验收结果限于列出的构建、仓库和操作。未完成三套产品全部菜单、键位、布局和异常状态的逐项对照。
- 原生偏好保存在独立文件中，旧 Web 存储保留在原位置。旧版最近列表和个性化设置不会自动导入。
- 交互式改写针对线性提交范围。重放时可以保留合并结构，手工编辑非线性变基计划和处理同一路径的文件类型冲突仍需系统 Git。子模块冲突只修改父仓库索引。搁置针对能无损恢复的普通文本文件，按文件还原会拒绝已改变的基准。Git stash 另行支持二进制和未跟踪文件。
- 多仓库可分别打开和批量获取，提交和拉取按工作树执行。目录比较只读，暂不支持归档文件比较和目录同步。尚未提供 IDE 语言服务器、编辑器插件、Vim 模式、主机上的 SSH 或 WSL 编辑会话、自动本地历史快照、托管平台的 PR 和 CI 面板、向模型服务发送改动生成提交说明。
- 尚未在真实远程凭据、带交互口令的签名程序、Finder 的目录面板、系统窗口拖动以及最低声明系统 macOS 13.3 上完成验收。安装包使用 ad hoc 签名，未经 Apple 公证。
