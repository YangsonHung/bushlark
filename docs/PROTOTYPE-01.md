# Bushlark macOS 技术原型方案

采用 Tauri 2、Rust 核心和系统 Git。前端用 **React 19 和 TypeScript**，用 Vite 构建、Vitest 测试、pnpm 管理依赖和运行命令。做一个在 Apple Silicon 上从 Finder 打开的 `.app`，验证提交图首屏、区块暂存和 rebase 冲突恢复。这三项通过后，再决定是否投入完整的分支视图、区块内按行暂存和交互式 rebase 编辑器。 [可行性分析](../ANALYSIS.md)

## Tauri 2 与 GPUI

| 取舍 | Tauri 2 | GPUI |
| --- | --- | --- |
| 界面 | macOS 使用 WKWebView。React 19 渲染定高虚拟列表和只读文本 diff。后续可评估 CodeMirror 6 的双栏 diff。 | Rust 界面直接使用核心数据。GPU 绘制与 `uniform_list` 支持定高虚拟列表。后续需要单独验证文本选择、差异编辑和三方冲突交互。 |
| 提交图 | Rust 按批返回行数据，经过 IPC 序列化，再由 WebView 绘制。首屏需分别测量 Git、Rust 布局和界面耗时。 | 界面直接消费 Rust 的行数据，省去 JSON IPC。Git 遍历和图布局仍须测量。 |
| 工程成本 | Vite 构建前端静态资源，Tauri CLI 将资源与 Rust 应用打包为 `.app`。 | 界面和核心都用 Rust。GPUI 仍处于 1.0 前，评估时需固定依赖版本并预留 API 升级成本。 |

先用 Tauri 2。若批量传输和虚拟列表已经生效，首屏仍因 IPC 或绘制超出预算，再用同一份 Rust 图数据做 GPUI 列表对照。若主要耗时在 Git 遍历，先检查 Git 读取路径。 [Tauri 进程模型](https://v2.tauri.app/concept/process-model/) [Tauri Rust 命令](https://v2.tauri.app/develop/calling-rust/#returning-data) [GPUI README](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md) [GPUI `uniform_list`](https://docs.rs/gpui/latest/gpui/fn.uniform_list.html) [CodeMirror Merge](https://codemirror.net/docs/ref/#merge)

## 最小可运行范围

- 单窗口打开一个本地工作树，支持普通仓库和 linked worktree。默认使用 `/usr/bin/git`，启动时检查版本。用 `pnpm tauri build --bundles app` 生成带前端资源的本地发布构建。 [Tauri macOS 应用包](https://v2.tauri.app/distribute/macos-application-bundle/)
- 提交图按拓扑顺序显示当前 `HEAD` 可达的前 1,000 条历史，包含提交摘要和合并线。变更视图分别显示已暂存和未暂存的 diff，允许暂存一个已跟踪文本文件的单个区块。
- 用终端发起 `git rebase --interactive`，并在外部编辑器解决冲突、用终端暂存结果。应用显示冲突文件，并提供**刷新**、**继续 rebase**和**中止 rebase**。重启后手动打开同一个工作树即可恢复入口。

`crates/bushlark-core` 负责解析 Git 输出、构建提交图、校验并应用补丁，以及读取 rebase 状态。`src-tauri/` 负责目录选择、异步命令和后台任务。`src/` 负责列表、diff 和操作按钮。GPUI 可以直接复用同一个 Rust 核心。

Rust 用 `git rev-parse --show-toplevel` 确定工作树根目录，之后用 `git -C <工作树>` 执行命令。提交图批次携带提交 ID、父提交 ID、摘要和线段位置。工作树状态包含文件的暂存区与工作区状态，以及可选的 rebase 状态。界面传入操作和所选区块的标识，由核心选择 Git 参数。每次写入绑定发起操作时的工作树，同一工作树内的应用写操作串行执行。界面使用当前工作树的最新结果。 [Git `rev-parse`](https://git-scm.com/docs/git-rev-parse)

用 `pnpm exec vitest run` 检查虚拟列表的可见范围计算和 rebase 按钮的启用条件。验收中的 `git` 均指 `/usr/bin/git`，从各用例的工作树根目录执行。两项写入验收使用临时仓库。 [Vitest CLI](https://vitest.dev/guide/cli)

## 1. 提交图首屏和滚动

打开工作树时解析一次 `HEAD`，将完整提交 ID 固定到本次读取。Rust 在后台运行一个 Git 子进程，以 NUL 分隔读取提交 ID、父提交 ID 和摘要。`$REPO` 是工作树根目录，`$HEAD_OID` 是打开时解析到的提交 ID。 [Git `log`](https://git-scm.com/docs/git-log)

```sh
/usr/bin/git --no-pager -C "$REPO" log --topo-order --max-count=1000 \
    --no-color --no-notes --no-decorate --no-show-signature \
    -z --format='%H%x00%P%x00%s' "$HEAD_OID" --
```

读满 200 条或遇到 EOF 就返回首批。在同一次读取中保留尚未显示的父提交所在列，滚动接近末尾时接读下一批。界面只绘制视口和上下各至多 20 行。提交图首屏可以独立于文件状态扫描显示。切换工作树或 `HEAD` 变化时，关闭旧读取并重新计算图。

1. 选择一个有合并历史的真实完整仓库，例如 `rust-lang/rust` 的本地克隆。用 `git rev-list --count "$HEAD_OID"` 确认至少 10 万条可达提交，记录 `HEAD`、Mac 机型、macOS、Git 版本和 commit-graph 是否存在。
2. 先测同一条 Git 命令读出前 200 条记录的耗时。用发布版 `.app` 测五次，每次完整退出并重开应用，打开同一个仓库。计时从选定目录到提交摘要和图线首次完整显示且可滚动。保留系统缓存的自然状态，记录五次结果并标记首次。建议验收目标为**中位数 ≤ 1.5 秒，每次 ≤ 2.5 秒**。分别记录 Git 读满首批、Rust 布局和 IPC 到界面绘制的耗时。
3. 滚动到第 1,000 条。用 `git rev-list --topo-order --max-count=1000 "$HEAD_OID" --` 对照提交 ID 与顺序。通过条件是全部 ID 与顺序一致，跨批次线条连续，挂载行数最多为视口内的行数加 40。
4. 在临时仓库从根提交分出两个提交，再合并成第四个提交。将测试批大小设为 2。通过条件是合并点的两条父线各自接到正确的父提交，跨批次的位置一致。

## 2. 暂存一个区块

用 `git status --porcelain=v2 -z` 读取状态。已暂存 diff 比较 `HEAD` 与暂存区，未暂存 diff 比较暂存区与工作区。区块暂存支持两侧均为同一模式的已跟踪普通文本文件。用 `git --literal-pathspecs diff --no-ext-diff --no-textconv --no-color --no-renames --src-prefix=a/ --dst-prefix=b/ --unified=3 --inter-hunk-context=0 -- <路径>` 读取原始补丁。 [Git `status`](https://git-scm.com/docs/git-status#_porcelain_format_version_2) [Git `diff`](https://git-scm.com/docs/git-diff)

点击**暂存区块**时，Rust 重读该文件的未暂存 diff。若内容已变化，刷新视图并让用户重新选择。若一致，保留 Git 生成的文件头和所选 `@@` 区块的原始字节，用 `git apply --cached --check --whitespace=nowarn -` 校验，再用 `git apply --cached --whitespace=nowarn -` 写入暂存区。两条命令都从标准输入读同一补丁。命令失败时显示 Git 错误。操作结束后重新读取两侧 diff。 [Git `apply`](https://git-scm.com/docs/git-apply)

1. 在临时仓库提交一个有 48 行的 `notes demo.txt`。修改第 4 行并用 `git add` 暂存，再修改第 20 行和第 40 行，形成两个独立的未暂存区块。记录 `git rev-parse HEAD` 和 `git hash-object --no-filters -- 'notes demo.txt'` 的结果。
2. 在应用只暂存第 20 行所在区块。用 `git diff --cached -- 'notes demo.txt'` 验证第 4 和第 20 行，用 `git diff -- 'notes demo.txt'` 验证只剩第 40 行。通过条件还包括 `HEAD` 和工作区文件的哈希与操作前一致，界面与两条 Git diff 一致。
3. 重做该场景。应用显示 diff 后，在终端再次修改第 20 行，再从旧视图点击**暂存区块**。通过条件是应用刷新 diff，暂存区仍只有原先的第 4 行改动。

## 3. 重开应用后继续或中止 rebase

打开或刷新工作树时，用 `git rev-parse --path-format=absolute --git-path rebase-merge` 定位该工作树的 rebase 状态目录。目录存在即显示进行中的 merge backend rebase，再用 `git status --porcelain=v2 -z` 的 `u` 记录列出冲突。状态以 Git 为准，每次打开都重新读取，因此 linked worktree 可以独立恢复。 [Git `worktree`](https://git-scm.com/docs/git-worktree#_details) [Git rebase 状态路径](https://github.com/git/git/blob/v2.50.1/builtin/rebase.c)

冲突仍在时允许**中止 rebase**。解决并暂存冲突后，刷新可启用**继续 rebase**。Rust 调用 `git rebase --continue` 时设置 `GIT_EDITOR=/usr/bin/true`，沿用 Git 准备的提交说明。确认中止后调用 `git rebase --abort`。两条命令结束后，不论退出码都重新读取状态和 `HEAD`。若继续后遇到下一处冲突，应用仍显示 rebase 进行中。 [Git `rebase`](https://git-scm.com/docs/git-rebase)

1. 准备两套独立的临时仓库。每套在 `upstream` 的根提交创建 `topic` linked worktree。两个分支各自修改并提交 `conflict.txt` 的同一行。在 `topic` 再提交一个只新增 `later.txt` 的提交。确认 `topic` 干净，记录其原始提交 ID。
2. 在 `topic` 工作树运行 `GIT_SEQUENCE_EDITOR=/usr/bin/true /usr/bin/git rebase --interactive upstream`。命令应停在 `conflict.txt` 的冲突。打开这个工作树，确认应用列出冲突文件，然后用 `⌘Q` 完全退出。重开应用并选同一目录，确认仍显示冲突和中止入口。再打开主工作树，确认应用显示 `upstream` 的正常状态，然后切回 `topic`。
3. **继续场景。** 在第一套仓库将 `conflict.txt` 改成指定的解决内容，再运行 `git add -- conflict.txt`。刷新后点击**继续 rebase**。通过条件是 `git symbolic-ref --short HEAD` 返回 `topic`，`git merge-base --is-ancestor upstream HEAD` 成功，`git rev-list --count upstream..HEAD` 为 2。检查 `HEAD:conflict.txt` 是解决后的内容，`HEAD:later.txt` 存在，`git status --porcelain=v2` 为空，应用关闭 rebase 恢复入口。
4. **中止场景。** 在第二套仓库从重开的应用点击**中止 rebase**并确认。通过条件是 `git symbolic-ref --short HEAD` 返回 `topic`，`HEAD` 回到原始提交 ID，两个文件均恢复原内容，`git status --porcelain=v2` 为空，应用关闭 rebase 恢复入口。两个场景结束时，Git 解析出的 `rebase-merge` 路径都应不存在。

## 实现顺序与验收记录

- [ ] 先实现打开工作树和提交图。涉及 `crates/bushlark-core` 的工作树与历史读取、`src-tauri/` 命令和 `src/` 列表。交付合并线对照结果与大仓库首屏耗时。
- [ ] 复用工作树入口，接入变更视图和区块暂存。涉及核心的状态与 diff 处理以及对应界面。交付暂存前后两侧 diff、工作区文件哈希和过期区块的结果。
- [ ] 复用工作树状态，接入 rebase 恢复。涉及核心的 rebase 状态与命令以及对应界面。交付两次退出重开后的应用操作记录，以及 Git 对分支、提交和工作区的核对结果。

方案阶段已在 Apple Git 2.50.1 上用临时仓库核对 `git log` 记录与 `rev-list` 的顺序、单区块只写暂存区的行为，以及 linked worktree 内 rebase 继续和中止的结果。图线绘制、桌面首屏耗时和应用重启恢复由上面的发布版验收覆盖。
