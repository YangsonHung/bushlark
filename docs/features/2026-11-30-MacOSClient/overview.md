# Bushlark macOS 客户端总览

Bushlark 支持打开本地工作树、浏览提交图、比较文件和按区块暂存。重新打开同一工作树后，用户可从 Git 的状态恢复交互式 rebase。

- 桌面窗口、交互状态和 Tauri 调用方式。 [前端实施](frontend-implementation.md)
- Rust 对象、系统 Git 命令和临时仓库用例。 [后端实施](backend-implementation.md)

## 功能范围

macOS 安装包适用于 Apple Silicon。应用用 Tauri 2 和 React 19 渲染桌面界面，Rust 核心通过 `/usr/bin/git` 操作工作树。 [技术架构](../../architecture/ARCHITECTURE.md) [技术选型分析](../../architecture/ANALYSIS.md)

- 启动页显示本地最近仓库，支持搜索、新建、打开和克隆。工作台一次打开一个普通工作树或 linked worktree，显示根目录、Git 版本和 `HEAD`。空仓库显示分支名与空历史，detached HEAD 显示提交 ID。
- 提交图默认读取当前 `HEAD` 可达的前 1,000 条历史，也可查看本地分支、远程跟踪分支或标签。各范围按拓扑顺序分批显示，保留跨批次的合并线。
- 区块暂存适用于两侧文件模式一致的已跟踪普通文本文件。用户从未暂存 diff 选择一个区块，Git 将它写入暂存区。
- 用户在终端发起交互式 rebase，并用外部编辑器及 Git 解决和暂存冲突。应用负责识别冲突、刷新、继续和中止。状态可在退出重开后恢复。

## Rebased 布局迭代

参考本地 Rebased `1.1.24`。发布截图的左侧是变更工具区，中央默认打开提交记录，右侧上方显示选中提交的文件树，下方显示提交详情。历史变更浏览器和 Git 暂存树都提供编辑器内的 diff 预览。 [Rebased 界面](https://github.com/DetachHead/rebased/blob/1.1.24/screenshot.png) [历史 diff 预览](https://github.com/DetachHead/rebased/blob/1.1.24/platform/vcs-log/impl/src/com/intellij/vcs/log/ui/frame/VcsLogEditorDiffPreview.kt) [暂存 diff 预览](https://github.com/DetachHead/rebased/blob/1.1.24/plugins/git4idea/backend/src/index/ui/GitStageEditorDiffPreview.kt)

启动页使用左右布局，左侧提供仓库和外观入口，右侧提供仓库搜索及操作。工作台左侧工具栏切换分支树与变更列表，中央默认打开提交记录，右侧显示所选提交的文件和元信息。关闭中央 diff 标签后回到原来的提交选择与滚动位置。两侧可收起和调整宽度。 [前端布局与交互](frontend-implementation.md#页面与组件)

变更列表按未暂存、已暂存和冲突分组。文件同时有两侧改动时，可从对应分组打开 diff。分支树按本地分支、远程跟踪分支和标签分组。选择引用改变历史范围，顶部的工作树分支由 Git 状态显示。

文本 diff 使用 CodeMirror 6，默认左右并排，也可切换单列。两种布局都按文件名识别代码语言并应用当前主题的语法配色。Git 补丁用于区块暂存，并为二进制文件、冲突和文件模式变化提供预览。 [前端 diff 交互](frontend-implementation.md#区块暂存和-rebase)

源码对照以 Rebased `1.1.24` 为准。启动窗口采用 `FlatWelcomeFrame` 的 800 × 650 默认尺寸，并参考 `TabbedWelcomeScreen` 的 224 点侧栏。日志工作台参考 `MainFrame` 的文件、详情分割和 `VcsLogGraphTable` 的隐形列头。 [启动窗口](https://github.com/DetachHead/rebased/blob/1.1.24/platform/platform-impl/src/com/intellij/openapi/wm/impl/welcomeScreen/FlatWelcomeFrame.kt) [侧栏](https://github.com/DetachHead/rebased/blob/1.1.24/platform/platform-impl/src/com/intellij/openapi/wm/impl/welcomeScreen/TabbedWelcomeScreen.java) [日志分割](https://github.com/DetachHead/rebased/blob/1.1.24/platform/vcs-log/impl/src/com/intellij/vcs/log/ui/frame/MainFrame.java) [日志表](https://github.com/DetachHead/rebased/blob/1.1.24/platform/vcs-log/impl/src/com/intellij/vcs/log/ui/table/VcsLogGraphTable.java)

## 角色与数据归属

| 角色或对象 | 职责 |
| --- | --- |
| 本地用户 | 选择目录、查看提交和文件、选择区块，并决定继续或中止 rebase。 |
| React 窗口 | 持有当前选中项、视口及操作反馈，按命令返回的数据更新界面。 |
| Tauri 命令 | 将窗口请求绑定到当前工作树会话，调度后台任务并返回结构化结果。 |
| Rust 核心 | 读取 Git、计算图布局、校验区块与 rebase 操作。 |
| Git | 持有 `HEAD`、暂存区、工作区和磁盘上的 rebase 状态。 |

工作树会话用临时标识绑定 Git 返回的根目录。历史会话绑定此次读取的起始提交，工作树 diff 标识绑定当前文件的一次快照。切换工作树时，界面用新会话标识匹配返回结果。写入完成后，由 Git 重新提供受影响的状态。

```mermaid
flowchart TD
    Open["选择本地工作树"] --> Summary["读取并显示 Git 摘要"]
    Summary --> History["在中央分批显示提交与合并线"]
    History --> Inspect["选中提交，在右栏查看文件和详情"]
    Inspect --> CommitDiff["在中央标签页查看历史 diff"]
    Summary --> Status["读取暂存区、工作区和 rebase 状态"]
    Status --> Pick["从左侧变更打开 diff 并选择区块"]
    Pick --> Stage["写入暂存区并刷新两侧 diff"]
    Status --> Recover["重开应用后显示 rebase 恢复入口"]
    Recover --> Action["解决冲突后继续，或确认中止"]
    Action --> Status
```

```mermaid
sequenceDiagram
    actor User
    participant React
    participant Tauri
    participant Core as Rust
    participant Git
    User->>React: 选择目录或发起操作
    React->>Tauri: invoke 并携带 traceId
    Tauri->>Core: 传入工作树和操作参数
    Core->>Git: 在该工作树读取或写入
    Git-->>Core: 返回结果和退出状态
    Core-->>Tauri: 返回摘要、批次或刷新后的状态
    Tauri-->>React: 返回会话结果或错误
    React-->>User: 更新当前工作树的界面
```

## Tauri 调用契约

React 使用 `invoke(command, { request })`。字段使用 camelCase，命令名用作操作标识。每次请求携带 `traceId`，打开工作树之后的请求还携带 `worktreeId`。命令在应用主窗口的 Tauri 能力范围内运行。Rust 校验会话归属和操作参数，应用按当前工作树绑定 Git 调用。 [Tauri 命令](https://v2.tauri.app/develop/calling-rust/)

表中列出通用字段之外的请求参数。标识、路径和 OID 用字符串，列与区块索引用从 0 开始的整数，毫秒值用数值。

| 命令 | 请求参数 | 返回及消费方式 |
| --- | --- | --- |
| `open_worktree` | `path` | `WorktreeSummary`。成功后用返回的 `worktreeId` 建立新视图。 |
| `init_worktree` | `path` | 在所选目录新建 Git 仓库，返回 `WorktreeSummary`。 |
| `clone_worktree` | `path`、`url` | 系统 Git 克隆到所选目录，返回 `WorktreeSummary`。 |
| `close_worktree` | 通用字段 | 结束对应工作树会话，界面返回仓库启动页。 |
| `read_history_page` | `historyId`、`refId`、`filters` 均可省略 | `HistoryPage`。首批可传引用和筛选条件，默认读取 `HEAD`。后续批次传返回的 `historyId`，`exhausted` 为真时停止追加。 |
| `read_status` | 通用字段 | `WorktreeSnapshot`。打开工作树后与首屏读取独立调度，刷新与写入结果更新文件和 rebase 状态。 |
| `read_diff` | `fileId` | `FileDiff`。`selection` 可用时显示区块暂存入口。 |
| `stage_hunk` | `diffId`、`hunkIndex` | `StageHunkResult`。用返回的状态与 diff 更新两侧视图。 |
| `rebase_action` | `action`，取 `continue` 或 `abort` | `RebaseActionResult`。下一处冲突由返回状态驱动界面。 |
| `record_history_timing` | `historyId`、`firstScreenMs`、`batchToPaintMs` | 操作成功返回空结果。前端在首屏绘制后回传计时，供本地验收。 |

### 公共数据结构

| 类型 | 字段及取值 |
| --- | --- |
| `HeadState` | `kind` 为 `attached`、`detached` 或 `unborn`。`attached` 包含 `branch`、`oid`，`detached` 包含 `oid`，`unborn` 包含 `branch`。OID 使用 Git 返回的完整字符串。 |
| `WorktreeSummary` | `worktreeId`、`rootPath`、`gitVersion`、`head`。 |
| `WorktreeSnapshot` | `worktreeId`、`head`、`files`、`rebase`。`files` 为 `ChangedFile` 列表。 |
| `ChangedFile` | `id`、相对显示路径 `path`、字符状态 `indexStatus` 和 `worktreeStatus`，布尔值 `unmerged`。 |
| `RebaseState` | `kind` 为 `idle`、`conflicted` 或 `can_continue`。`conflicted` 包含 `fileIds`。 |
| `HistoryPage` | `worktreeId`、`historyId`、`headOid`、`rows` 和布尔值 `exhausted`。每行包含 `oid`、`parentOids`、`summary`、`authorName`、`committedAt`、`nodeColumn` 和 `segments`。线段包含 `fromColumn`、`fromEdge`、`toColumn` 和 `toEdge`，边缘取 `top`、`center` 或 `bottom`。 |
| `FileDiff` | `worktreeId`、`fileId`、`stagedText`、`unstagedText`、`stagedDocuments`、`unstagedDocuments`、`selection`。可暂存区块时，`selection` 包含 `diffId` 和 `hunks`，每个区块包含 `index`、`text`。其余场景的 `selection` 取 `null`。 |
| `StageHunkResult` | `outcome` 为 `staged`、`stale_diff` 或 `failed`，附 `snapshot` 与 `diff`。当前文件消失时 `diff` 取 `null`，失败时附 `error`。 |
| `RebaseActionResult` | `outcome` 为 `completed`、`conflicted` 或 `failed`，附 `snapshot`。失败时附 `error`。 |
| `CommandError` | `code`、面向用户的 `message`，Git 进程退出时可附 `gitExitCode`。 |

历史按 Git 拓扑顺序追加，首批和后续批次各至多 200 条，最多返回 1,000 条。文件列表沿用 `read_status` 的返回顺序。历史会话失效时返回 `stale_history`，工作树会话失效时返回 `stale_worktree`。Git 不可用、目录不属于工作树、选择过期、操作不适用、请求值非法及 Git 执行失败，分别以 `git_unavailable`、`not_worktree`、`stale_selection`、`action_unavailable`、`invalid_request` 和 `git_failed` 返回错误。有效 diff 的内容在暂存前变化时返回 `stale_diff` 和刷新后的数据。写入结束后若连状态也无法重新读取，返回 `CommandError`，由用户刷新确认结果。

### 布局迭代的接口

这些接口沿用 `worktreeId` 和 `traceId`。提交详情请求由 `historyId` 与提交 OID 绑定。工作树 diff 使用 `read_diff` 和 `stage_hunk`，历史 diff 通过只读命令提供。 [Rust 实施](backend-implementation.md#布局迭代的只读接口)

| 命令 | 请求与结果 |
| --- | --- |
| `read_history_page` | 首批可传分支或标签的 `refId` 和 `filters`，默认以 `HEAD` 为起点。筛选包含可选的作者原文、Unix 秒起止时间和仓库内相对路径。续页仅传 `historyId`。 |
| `read_history_refs` | 返回 `worktreeId` 与 `refs`。每项包含引用的 `id`、`name`、提交 `oid` 和 `kind`，种类为 `local`、`remote` 或 `tag`。 |
| `read_commit_details` | 传 `historyId`、`oid`。返回 `worktreeId`、`historyId`、`oid`、`parentOids`、`baseOid`、`authorName`、`committedAt`、完整 `message` 和 `files`。每个文件包含 `fileId`、`path`、`status`，重命名时包含 `oldPath`。 |
| `read_commit_diff` | 传 `historyId`、`oid`、`fileId`。返回 `worktreeId`、`historyId`、`oid`、`fileId`、Git 补丁 `text` 和 `documents`。 |

`committedAt` 采用 Git 提交时间的 Unix 秒。详情和历史 diff 使用同一比较基准。普通提交与首个父提交比较，合并提交也选第一个父提交。根提交的 `baseOid` 为 `null`，与空树比较。工作树、历史窗口或文件选择失效时沿用现有错误码。

`stagedDocuments`、`unstagedDocuments` 和 `documents` 包含比较前的 `before` 和比较后的 `after` 文本。值为 `null` 时，界面展示对应的 Git 补丁或空状态。

## 实施与验收

| 场景 | 验收条件 |
| --- | --- |
| macOS 打包和仓库入口 | 用 `pnpm package:macos` 构建 arm64 安装包。从 Finder 启动 `.app`，核对普通工作树、linked worktree、detached HEAD、空仓库及打开失败的行为。 |
| 大仓库提交图 | 在至少有 10 万条可达提交的完整仓库测五次。目标中位数 ≤ 1.5 秒且每次 ≤ 2.5 秒。滚至第 1,000 条时，提交 ID、拓扑顺序和跨批次合并线可与 Git 核对。 |
| 历史浏览 | 切换 `HEAD`、分支和标签历史，核对 Git 分支、暂存区和文件哈希。按摘要或哈希定位已加载的提交。切换历史或工作树时只显示当前选择的结果。 |
| 提交详情和 diff | 用根提交、普通提交、重命名和合并提交核对右侧文件树与 diff。双击文件或按 Enter 打开 diff。关闭 diff 后恢复提交的选择、焦点和滚动位置。 |
| 区块暂存 | 在临时仓库暂存所选区块，用 Git 核对原有暂存、未选改动、`HEAD` 和工作区文件哈希。选择的区块过期时刷新 diff。 |
| Rebase 恢复 | 在两个独立的临时 linked worktree 中分别测试重开后继续和中止。继续重放剩余提交，中止返回原分支与原提交。结束后 Git 的 rebase 状态目录消失，工作树干净。 |

## 风险与已验证结果

- 调整工具链或依赖后，重验 `.app` 打包和打开工作树。
- 用同一仓库和提交分别记录 Git 读取、图布局及批次返回到绘制的耗时，据此定位首屏瓶颈。
- 外部 Git 操作可能使快照过期。暂存前重读 diff，rebase 操作前重查当前工作树，操作结束后用 Git 状态更新视图。
- 历史选择和工作树选择分属不同上下文。用工作树与历史标识丢弃过期详情，用固定基准核对历史 diff，仅向工作树 diff 提供区块暂存入口。

### 三栏工作区验证

- `cargo test -p bushlark-core` 通过 12 项。新增本地分支分页、根提交和第一父提交 diff、重命名路径冲突的真实 Git 用例。区块暂存保留其他改动，两个 linked worktree 用例分别验证重开会话后继续和中止 rebase。
- `cargo test --release -p bushlark` 通过 2 项 Tauri 请求反序列化测试。`pnpm test` 通过 13 项。
- 在本地 Rebased 仓库复验首批 200 条和前 1,000 条的拓扑顺序，并核对作者、提交时间和历史文件 diff。
- 用构建后的前端和模拟 Tauri 响应验证侧栏收起及恢复、过期详情响应、两类 diff、焦点和滚动位置恢复、区块暂存请求、提交定位及本地分支历史切换。
- 三栏工作区的 arm64 应用通过代码签名和启动检查。

### CodeMirror diff 验证

- `cargo test --workspace --release` 通过 15 项测试，覆盖比较文本、无末尾换行、二进制回退、区块暂存和 rebase 恢复。`pnpm test` 通过 13 项。
- 在模拟 DOM 中运行构建后的前端，并用临时仓库连接真实 Rust 核心与系统 Git。验证已暂存、未暂存和历史比较，左右并排与单列切换，历史只读和二进制补丁显示。
- 验收语法高亮时，分别检查左右并排的两侧和单列的新增与删除行。用 TypeScript、Rust 和 `Dockerfile` 覆盖扩展名与完整文件名匹配，再用未知扩展名核对纯文本显示。
- 在 macOS arm64 上用 Vitest 和临时 Happy DOM 验证上述场景、切换主题后的删除行配色、快速切换文件和解析器加载失败回退。`pnpm check:boundaries`、`pnpm test` 和输出到临时目录的生产构建均通过。构建生成独立解析器资源，并将其许可证写入 `frontend-notices.md`。
- 在单列视图选择第二个 Git 区块并暂存。用系统 Git 核对原有暂存内容、选中区块和未选改动，比较暂存前后的 `HEAD` 与工作区文件哈希。
- CodeMirror 版 arm64 发布包位于 `target/release/bundle/macos/Bushlark.app`。包内包含按需加载的编辑器资源，已通过签名与启动检查。

### 仓库启动页和日志工作台验证

- `cargo test --locked --workspace --release` 通过 17 项测试，覆盖新建、克隆、按会话关闭、远程跟踪分支和注解标签。浏览引用时，夹具的 HEAD、暂存区和工作区保持一致。
- `pnpm test` 通过 13 项。用构建后的界面和模拟 Tauri 响应验证最近仓库搜索及移除、外观、新建、克隆、打开、返回启动页、远程分支和标签范围、提交详情和 diff。
- 本地 Rebased 仓库的首批 200 条和前 1,000 条提交与系统 Git 的拓扑顺序一致。引用读取与首批历史并行。
- arm64 应用通过代码签名和启动检查。

### Rebased 源码对照验证

- 用相同尺寸的离屏 WebKit 渲染改动前后的界面。800 × 686 视口下，标题栏为 30px，侧栏含分隔线为 225px，仓库行高为 72px。1710 × 1073 视口下，日志首行从 y139 调整到 y121，右侧面板从 x1437 调整到 x1259.1。
- 用构建产物验证作者、日期、路径筛选和窗口尺寸恢复。真实 Git 回归覆盖筛选分页、字面路径和真实父提交。本地 Rebased 仓库的前 1,000 条未筛选历史和路径筛选后的 118 条提交顺序与系统 Git 一致。
- `cargo test --locked --workspace --release` 通过 18 项测试，`pnpm test` 通过 13 项测试。

Finder 目录选择、系统标题栏与拖动分栏、原生窗口里的 CodeMirror、五次桌面首屏计时和发布版退出重开后的 rebase 恢复仍待桌面验收。
