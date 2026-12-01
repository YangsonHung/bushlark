# Bushlark macOS 客户端前端实施

主窗口在仓库启动页和 Git 工作台之间切换。工作台支持分支历史、提交详情、历史 diff、区块暂存和 rebase 恢复。Diff 可在工作台标签页或独立窗口打开。 [Tauri 调用契约](overview.md#tauri-调用契约)

## 页面与组件

`Workbench` 采用 Rebased `1.1.24` 的工作区组织方式。左侧工具栏切换分支树与变更，中央显示提交记录和 diff 标签页，右侧显示选中提交的详情。顶部显示实际工作树分支、仓库入口和刷新操作。两侧可拖动调整宽度，也可通过顶部按钮收起。 [Rebased 界面](https://github.com/DetachHead/rebased/blob/1.1.24/screenshot.png) [技术架构](../../architecture/ARCHITECTURE.md)

应用首次显示 800 × 650 的启动页。打开、关闭工作树时切换窗口尺寸，每个页面保留本次会话中的尺寸。日志工具栏提供作者、日期、路径筛选，提交筛选条件时重开历史会话。

| 入口或组件 | 层与切片 | 实施职责 |
| --- | --- | --- |
| `App` | `src/app` | 切换仓库启动页和工作台。仓库操作成功后用 `WorktreeSummary` 创建工作台。 |
| `RepositoryLauncher` | `src/pages/repositories` | 搜索最近仓库，提供新建、打开、克隆和设置入口。以 Git 返回的根目录记录最近仓库。 |
| `WorkbenchPage`、`Workbench` | `src/pages/workbench`、`src/widgets/workbench` | 页面装配工作台和设置入口。工作台协调分栏、文件选择和中央标签页。 |
| 设置中心 | `src/features/settings` | 通过搜索和左侧目录打开外观、字体或语言设置，即时预览后选择应用、取消或确定。 |
| `CommitGraph`、`CommitInspector` | `src/features/workbench/history` | 中央提交记录渲染定高虚拟列表与合并线。右侧随选择显示提交详情和文件树，双击文件或按 Enter 打开历史 diff。 |
| `ChangesPane`、`RebaseBanner` | `src/features/workbench/worktree` | 按未暂存、已暂存和冲突分组，打开文件后显示工作树 diff。顶部按 Git 状态提供刷新、继续和中止，中止需要确认。 |
| `DiffPane`、`CodeMirrorDiff` | `src/features/workbench/diff` | 标签页和独立窗口沿用同一个比较。工作树 diff 可切换已暂存与未暂存。文本 diff 按需加载 CodeMirror，双栏用两个只读编辑器，单列用 `unifiedMergeView`。可暂存时，只发送所选区块的索引。 |

```mermaid
flowchart LR
    Changes["左侧变更"] --> WorktreeDiff["中央工作树 diff"]
    History["中央提交记录"] --> Details["右侧提交文件树和详情"]
    Details --> CommitDiff["中央历史 diff"]
    WorktreeDiff -->|关闭| History
    CommitDiff -->|关闭| History
```

基础按钮由 `src/shared/ui/button` 提供。确认行为使用 Radix UI，可拖动分栏使用 `react-resizable-panels`。Git 返回的错误消息用于说明具体失败原因。

提交文件树和工作区变更列表共用 `FileRow`。vscode-icons 优先匹配完整文件名，再匹配最长后缀，未知类型显示通用图标。图标随应用打包，按界面明暗切换。文件行首次显示时加载映射。冲突文件显示警告图标，右侧徽标标记 Git 状态。 [文件图标许可](../../../src-tauri/licenses/vscode-icons.txt)

## 设置中心

从启动页左下角、工作台工具栏的齿轮或 `⌘,` 打开设置。Rebased 通过 `ShowSettingsAction` 打开统一的 `SettingsDialog`，外观页在主题下拉框改变时更新界面。 [设置入口](https://github.com/DetachHead/rebased/blob/1.1.24/platform/platform-impl/src/com/intellij/ide/actions/ShowSettingsAction.java) [设置对话框](https://github.com/DetachHead/rebased/blob/1.1.24/platform/platform-impl/src/com/intellij/openapi/options/newEditor/SettingsDialog.java) [外观设置](https://github.com/DetachHead/rebased/blob/1.1.24/platform/platform-impl/src/com/intellij/ide/ui/AppearanceConfigurable.kt)

外观页提供 12 款界面主题，包括 Darcula、VS Code 深色和浅色，以及 IntelliJ Light、IntelliJ Dark、GitHub Primer Light、GitHub Primer Dark、Catppuccin Latte、Catppuccin Mocha、Rosé Pine Dawn、Solarized Light、Solarized Dark。Diff 默认跟随界面主题，也可从 UIW 的 45 款主题中单独选择。语言页默认使用英语，可切换为简体中文。 [配色来源与许可](../../../src-tauri/licenses/interface-themes.txt)

字体页可为全局界面、仓库启动页、分支与变更侧栏、提交记录、提交详情和 diff 分别选择字体。Rebased 的英文界面用 Inter，中文等东亚语言环境选用系统界面字体，编辑器默认用 JetBrains Mono。Bushlark 内置本机 Rebased 1.1.24 同款的 Inter 3.019 和 JetBrains Mono 2.304。 [界面字体选择](https://github.com/DetachHead/rebased/blob/1.1.24/platform/platform-impl/src/com/intellij/ide/ui/laf/LafManagerImpl.kt#L1437) [编辑器默认字体](https://github.com/DetachHead/rebased/blob/1.1.24/platform/editor-ui-api/src/com/intellij/openapi/editor/colors/FontPreferences.java#L75)

更改后会立即预览。**应用**保存并留在设置中心，**确定**保存并关闭，**取消**或按 Escape 恢复最近一次保存的设置。CodeMirror 用 `Compartment` 更新编辑器，切换设置时保留当前 diff。

## 请求和状态

在 `src/shared/api/git.ts` 封装类型化 `invoke` 并检查返回值。启动页用原生对话框选择仓库或新建与克隆的目标目录。取消选择时保留当前视图。从工作台返回启动页时，先结束后端工作树会话。 [Tauri Dialog](https://v2.tauri.app/plugin/dialog/) [共享契约](overview.md#tauri-调用契约)

- 在工作树控制逻辑中维护当前 `WorktreeSummary`、打开进度和错误。成功打开新工作树时，用返回的 `worktreeId` 重置历史、文件与 diff 选择。打开失败时保留最近一次成功打开的工作树，并显示错误。
- `useHistory` 持有当前历史范围、历史会话、已加载的行和追加状态。用 `read_history_page` 读取历史，首批省略 `historyId`，后续传当前 `historyId`。任一时刻发一个追加请求，按返回顺序拼接。实际 `HEAD` 变化时重开 `HEAD` 视图，选择其他引用或手动刷新时重开对应范围。
- 打开成功后独立调度历史首批和 `read_status`。空仓库进入空历史状态。文件状态失败时在变更区显示错误，已经加载的提交图仍可浏览。
- 工作区保持两种选择。工作树文件选择用 `fileId` 加所属分组表示，历史选择用 `historyId` 加提交 OID 表示。切换工作树或历史范围时，使对应选择和读取请求失效。
- 选中提交时用 `read_commit_details` 读取右栏。打开右栏文件时用 `read_commit_diff`。每次更新前核对 `worktreeId`、`historyId`、提交 OID 和当前文件选择，快速切换时只显示最新请求的数据。
- 从左侧打开文件时用 `read_diff` 读取工作树 diff，沿用串行读取和过期响应检查。回到提交记录时保留提交选择和滚动位置，焦点回到原来打开 diff 的文件或提交列表。
- 暂存及 rebase 操作期间停用该工作树对应的写入按钮。写入结果使先前发起的状态及 diff 读取失效。用当前会话的新 `snapshot` 更新文件列表和 `HEAD`，返回的 `diff` 与选中文件一致时更新 diff 视图。选中文件已从变更列表消失时，清除选中项与 diff。快照重新读取失败时显示 `CommandError`，由用户刷新确认。

```mermaid
flowchart TD
    Open["打开工作树"] --> Log["默认进入提交记录"]
    Log --> Select["单击提交"]
    Select --> Details["右栏更新文件和提交详情"]
    Details -->|双击文件或按 Enter| HistoryDiff["在中央查看历史 diff"]
    Open --> Changes["在左侧查看工作树变更"]
    Changes -->|双击文件或按 Enter| WorktreeDiff["在中央查看工作树 diff"]
    WorktreeDiff --> Stage["从未暂存区块发起暂存"]
    Stage --> Changes
    HistoryDiff -->|关闭 diff| Log
    WorktreeDiff -->|关闭 diff| Log
```

```mermaid
stateDiagram-v2
    state "未打开工作树" as Empty
    state "正在打开" as Opening
    state "显示工作树" as Active
    state "显示错误" as Failed
    [*] --> Empty
    Empty --> Opening : 选定目录
    Active --> Opening : 选定另一目录
    Opening --> Active : 收到工作树摘要
    Opening --> Failed : 打开失败
    Failed --> Opening : 重新选择
    Failed --> Active : 关闭错误且已有工作树
    Failed --> Empty : 关闭错误且尚未打开工作树
```

## 提交图

每行根据 `nodeColumn` 绘制节点，根据 `segments` 的列和边缘位置绘制连线。布局直接使用后端返回的几何数据。列表只挂载视口及上下各至多 20 行，接近已加载末尾时读取下一批。在同一历史会话内保持 React 行键为提交 OID。

提交记录显示图线、摘要、作者与时间。单击提交时选中该行并刷新右侧详情。分支树支持搜索本地分支、远程跟踪分支和标签。选择其中一项时以该引用重开历史。`HEAD` 的首批请求省略 `refId`。可按摘要或哈希定位已加载的行。

分别显示首批加载、追加加载、空历史、读取失败和已到末尾的状态。追加失败时保留已显示的行，并允许重试。接到 `stale_history` 或发现当前范围的起点更新时重开首批。

计时从目录选择完成开始，用同一前端时钟量到默认 `HEAD` 提交记录可见且可滚动。首屏读取独立于文件状态、分支选择器和提交详情。记录从批次返回到绘制的耗时，并通过 `record_history_timing` 以同一 `traceId` 回传。首屏是否达标以发布版 `.app` 的验收为准。 [实施与验收](overview.md#实施与验收)

## 区块暂存和 rebase

Diff 默认在工作台的编辑器标签页打开。通过 Diff 工具栏的显示方式菜单，可将当前比较移到独立窗口或移回标签页。也可从内嵌标签页的右键菜单移出。设置中的「在编辑器标签页中打开 Diff」控制同一个持久化偏好。Rebased 通过 `show.diff.as.editor.tab` 和 `MoveDiffEditorAction` 处理这些入口。 [位置偏好](https://github.com/DetachHead/rebased/blob/1.1.24/platform/diff-impl/src/com/intellij/diff/editor/DiffEditorTabFilesUtil.kt) [移动操作](https://github.com/DetachHead/rebased/blob/1.1.24/platform/diff-impl/src/com/intellij/diff/editor/DiffEditorTabFilesManagerImpl.kt)

独立窗口按需创建，复用同一个 diff 组件和显示设置。工作台调用 `set_diff_window` 传入展示标识以打开窗口，传入空值以隐藏。读、写、当前比较来源和单双栏选择由工作台管理，独立窗口把用户操作连同展示标识交回工作台。切换位置时重建所在窗口的编辑器，滚动位置和区块导航重新定位。关闭独立窗口后回到工作台，切换工作树或历史选择失效时关闭对应的比较。

- 左侧按暂存与工作区状态分组。同一文件在两侧有改动时可出现在两组，打开中央 diff 时保留所选分组作为初始视图。冲突文件集中在冲突组。
- 中央 diff 用判别字段记录来源。工作树来源持有 `worktreeId`、`fileId` 与分组。历史来源还绑定 `historyId`、提交 OID 和文件标识。同一工作台内切换文件时沿用用户选择的 diff 布局。
- 比较结果有 `DiffDocuments` 时，用 CodeMirror 只读展示 `before` 与 `after`。只有行尾符不同、或无法组成文本比较时，显示 Git 补丁。
- 文本比较用 CodeMirror 官方语言目录匹配文件名，按需加载解析器。左右并排和单列沿用当前主题的语法配色。无法识别语言或解析器加载失败时，以纯文本显示比较。
- 未暂存 diff 有 `selection` 时，用户可以定位上一个或下一个 Git 区块。点击**暂存区块**时，界面把 Rust 返回的 `diffId` 和对应 Git 区块的 `hunkIndex` 交给 `stage_hunk`。暂存完成后刷新变更分组和当前 diff。收到 `stale_diff` 时提示“改动已变化，请重新选择区块”，用新 diff 替换区块选择。
- `RebaseBanner` 由 `RebaseState` 驱动。`idle` 时显示正常状态，`conflicted` 时用 `fileIds` 匹配文件列表里的冲突路径并开放刷新、中止，`can_continue` 时开放继续和中止。用户在外部解决并暂存冲突后，通过**刷新**更新按钮可用性。
- 中止对话框说明操作会恢复到 rebase 开始前的状态。用户确认后才调用 `rebase_action`。若继续后又遇到冲突，按响应里的新 `snapshot.rebase` 刷新冲突列表。失败时显示 Git 操作结果，保留可用的恢复操作。

### 双栏的变更与折叠

Rebased 的 `SimpleDiffChangeUi` 提供左右两侧的起止行和变更类型。`DiffDividerDrawUtil` 根据两个编辑器各自的行高与滚动位置绘制中缝色带。`FoldingModelSupport` 在两侧均已折叠时连接未修改区域。 [变更区块](https://github.com/DetachHead/rebased/blob/1.1.24/platform/diff-impl/src/com/intellij/diff/tools/simple/SimpleDiffChangeUi.java#L145) [中缝绘制](https://github.com/DetachHead/rebased/blob/1.1.24/platform/diff-impl/src/com/intellij/diff/util/DiffDividerDrawUtil.java) [折叠区域](https://github.com/DetachHead/rebased/blob/1.1.24/platform/diff-impl/src/com/intellij/diff/tools/util/FoldingModelSupport.java#L708)

Bushlark 用 CodeMirror 的 `Chunk.build` 计算显示区块，依据两份编辑器的行位置绘制中缝。新增用绿、删除用红、修改用蓝，行内差异使用更深的颜色。点击波浪折叠线可同时展开两侧对应内容。区块暂存使用 Rust 返回的 `diffId` 和 Git 区块索引。

## 验证

用离屏 WebKit 加载构建产物并模拟 Tauri 请求。逐项切换 45 个编辑器主题，核对英文默认值、语言即时预览、已显示错误随语言更新、取消回退和重载恢复。双栏与单列均显示所选主题和对应的折叠文案。

在 macOS arm64 上用离屏 WebKit 验证九款新增界面主题。启动页和工作台均支持即时预览、取消回退和确认后重载恢复。独立 Diff 窗口的双栏与单列均应用界面主题，同时支持单独选择 Diff 主题。界面文字与背景的抽查组合达到 4.5:1。

用离屏 WebKit 验证提交文件树和变更列表加载本地 SVG。场景覆盖大小写后缀、复合后缀、完整文件名、未知类型、冲突状态，以及切到浅色时更换 JSON 图标。

字体验收分启动页和工作台运行。核对四个内置字重加载、中文界面字体、六组设置的作用范围、预览回退与重载恢复，以及切换字体后保留当前 diff 编辑器。

使用临时 Git 仓库和 macOS 原生窗口验证工作区与历史 diff 的移出、移回、关闭与焦点恢复。独立窗口的暂存操作保留其他区块改动，历史比较按只读显示。用工作树状态命令确认独立窗口的权限边界。

| 场景 | 验证结果 |
| --- | --- |
| 打开目录 | 取消时保留当前视图。正常仓库显示正确摘要，空仓库显示分支与空历史，无效目录显示可理解的错误。切换时旧会话结果不会覆盖新视图。 |
| 读取历史 | 用 `pnpm exec vitest run` 覆盖视口边界和停止追加条件。确认挂载行数最多为视口内行数加 40。发布版 `.app` 核对跨批次图线及首屏计时。 |
| 布局和详情 | 首次打开进入中央提交记录。单击提交更新右栏，双击文件或按 Enter 打开中央历史 diff。关闭后恢复原有提交选择、滚动位置和焦点。拖动或收起两侧区域后，仍能从工具区恢复。 |
| 引用范围 | 切换范围时重开历史。快速切换提交、文件和工作树，界面只接收与当前选择一致的响应。定位提交时图线和顺序保持连续。 |
| 暂存 | 区块暂存后更新两侧 diff，过期结果给出重新选择的提示。用后端提供的临时仓库用例验证目录和界面行为。 |
| Rebase 恢复 | 用 Vitest 覆盖三种状态下的按钮可用性。用发布版 `.app` 启动、退出、重开，验证冲突显示、继续和中止路径。 |

使用 `pnpm package:macos` 生成验收用 `.app` 和 DMG。在 Bushlark 运行时执行该命令，确认旧实例自动退出，标准 `.app` 与 DMG 内应用的可执行文件一致，代码签名与 SHA-256 校验通过。

完整仓库样例、CLI 对照和验收条件见关联文档。 [验收场景](overview.md#实施与验收) [临时仓库用例](backend-implementation.md#可复现用例)
