# Bushlark macOS 客户端后端实施

后端由 `src-tauri/` 的本地命令适配层和 `crates/bushlark-core/` 的 Rust 核心组成。Git 提供工作树、引用、暂存区和 rebase 状态。命令标识、请求、响应及错误码以总览为准。 [Tauri 调用契约](overview.md#tauri-调用契约)

## 模块与数据模型

Cargo 工作区通过 `rust-toolchain.toml` 和 `Cargo.lock` 固定工具链与依赖，并接入 `src-tauri/` 与 `crates/bushlark-core/`。Tauri 命令在后台任务运行阻塞调用，经构造参数把 `SystemGit` 注入核心用例。依赖组合通过发布版 `.app` 打包验证。 [工具链与依赖版本](../../architecture/ARCHITECTURE.md#工具链与依赖版本)

| 对象 | 职责 |
| --- | --- |
| `GitRunner`、`SystemGit` | `GitRunner::run(request)` 提供退出状态与输出字节，历史阶段增加流式读取。`SystemGit` 使用 `/usr/bin/git` 和参数列表执行命令，仓库操作用 `git -C <工作树>` 指定根目录。 |
| `Worktree`、`WorktreeSession` | `Worktree` 保存验证后的工作树根目录。Tauri 会话分配 `worktreeId`，绑定历史和 diff 的生命周期。 |
| `OpenWorktree` | 编排 Git 版本、工作树根路径与 `HeadState` 的读取。 |
| `HistorySession`、`HistoryReader`、`GraphLayout` | 会话绑定起始 OID 并分批返回。读取对象持有 Git 子进程，布局对象持有各列对应的待处理父提交。 |
| `WorktreeStatusReader` | 解析 `git status --porcelain=v2 -z`，保持暂存区、工作区和未合并条目的独立状态。暂存与 rebase 共用读取结果。 |
| `DiffSnapshot`、`StageHunk` | 快照保存会话、文件路径、原始补丁和区块范围。暂存用例负责重读、比较、校验、写入和刷新。 |
| `RebaseRecovery` | 检查该工作树的 rebase 目录和冲突条目，调用 Git 继续或中止，并重读最新状态。 |

Git 的引用、暂存区、文件和 rebase 目录是持久数据。工作树、历史读取及 diff 快照是应用进程中的数据。文件路径在核心保留 Git 的原始字节，从会话映射到 `fileId`；Tauri 回传相对显示路径。OID 保留 Git 返回的完整字符串。

```mermaid
classDiagram
    class GitRunner {
        <<interface>>
    }
    class HistoryReader {
        <<interface>>
    }
    GitRunner <|.. SystemGit
    SystemGit ..> HistoryReader : starts
    OpenWorktree --> GitRunner
    OpenWorktree ..> Worktree
    WorktreeSession *-- Worktree
    HistorySession *-- HistoryReader
    HistorySession *-- GraphLayout
    WorktreeStatusReader --> GitRunner
    StageHunk --> GitRunner
    StageHunk ..> DiffSnapshot
    StageHunk --> WorktreeStatusReader
    RebaseRecovery --> GitRunner
    RebaseRecovery --> WorktreeStatusReader
```

## 命令与校验

Tauri 注册总览所列的本地命令，并将调用限制在主窗口的能力范围内。解析和校验请求后，用当前会话的工作树调用核心，返回 camelCase 数据结构。处理工作树内的写入时串行执行，执行前校验会话标识及当前状态。动作开始时绑定对应工作树，写入完成后重新读取受影响的状态。

| 命令 | 数据来源与边界 |
| --- | --- |
| `open_worktree` | 打开目录时用 `/usr/bin/git --version` 检查 Git。用 `git rev-parse --show-toplevel` 验证目录，再组合 `git symbolic-ref --quiet --short HEAD` 和 `git rev-parse --verify --quiet 'HEAD^{commit}'` 的结果识别 attached、detached 和 unborn。有效的新工作树创建会话，普通目录和 bare 仓库返回 `not_worktree`。 |
| `init_worktree`、`clone_worktree` | 用系统 Git 在所选目标目录创建仓库，再打开工作树。克隆使用常见 Git 协议，目标目录须为空或尚未创建。 |
| `close_worktree` | 用当前 `worktreeId` 结束指定工作树会话，并回收历史进程。 |
| `read_history_page` | 首批固定当前 `HEAD` 或所选分支、标签指向的提交，并生成 `historyId`。切换范围或工作树时回收旧进程。`HEAD` 变化会使默认范围的旧会话失效。首批读取独立于文件扫描。 |
| `read_status` | 从 Git 读取两侧状态、`HEAD` 和 rebase 状态，构造 `WorktreeSnapshot`。 |
| `read_diff` | 将有效 `fileId` 解析为当前工作树内的路径，读取两侧 diff。已跟踪、两侧模式一致且没有冲突的普通文本有可选区块时，保存 `DiffSnapshot` 并返回相应标识。 |
| `stage_hunk` | 校验 `diffId` 和区块索引。当前快照与磁盘 diff 不一致时返回 `stale_diff` 及更新后的状态与 diff。写入失败时重新读取状态并附错误。 |
| `rebase_action` | 读当前 rebase 状态，再校验动作。结束后重读 `HEAD`、文件状态及 rebase 目录。继续后出现下一处冲突返回 `conflicted`。 |
| `record_history_timing` | 校验现行工作树与历史会话，记录对应请求的首屏耗时。接收有限且非负的数值，每次首屏只记录一次。 |

校验失败按总览返回稳定错误码。符号 `HEAD` 指向尚未建立的分支时识别为 `unborn`。读取失败时转成 `CommandError`，Git 退出状态可用时随错误返回。`git apply --cached` 和 rebase 的实际结果以 Git 返回及后续状态为准。写入后的状态读取也失败时，提示刷新核对结果。

## 布局迭代的只读接口

`src-tauri/` 校验工作树会话并调度后台任务，`crates/bushlark-core/` 复用 `GitRunner`、历史会话和路径字节处理，读取提交详情和本地分支范围。区块暂存、工作树刷新和 rebase 操作沿用现有接口。 [接口约定](overview.md#布局迭代的接口)

- **提交行元信息。** 在原来的拓扑日志中把格式扩展为 `%H%x00%P%x00%s%x00%an%x00%ct`，与提交 ID、父提交和摘要一起解析作者与提交时间。每批仍至多 200 条，布局及总数上限沿用现有历史会话。
- **提交详情。** `read_commit_details` 校验 `worktreeId`、`historyId` 及已返回的提交 OID，再读取完整提交消息和文件变化。常规与合并提交用第一父提交作为 `baseOid`，由 `git diff-tree --no-commit-id -r -M --raw --no-abbrev -z` 读取文件状态、模式和两侧 blob OID。根提交用 `--root` 读取相对空树的变化。重命名记录保存旧、新路径，给同一次详情分配文件标识。 [Git `diff-tree`](https://git-scm.com/docs/git-diff-tree)
- **历史 diff。** `read_commit_diff` 校验历史、提交与文件标识，复用详情使用的比较基准。普通提交用 `git diff` 比较基准与提交，根提交用 `git show --format= --root`。Git 按原始字节精确匹配完整文件路径，重命名读取旧、新两侧。文本比较另外用 `git cat-file blob` 读取两侧对象，缺失的一侧为空文本。
- **分支与标签范围。** `read_history_refs` 枚举本地分支、远程跟踪分支和标签，并返回引用指向的提交。首批用所选引用的 OID 固定起点，后续由 `historyId` 继续原范围。 [Git `for-each-ref`](https://git-scm.com/docs/git-for-each-ref)
- **日志筛选。** 首批可组合作者、日期和路径。作者匹配忽略大小写，作者和路径按字面匹配，日期包含起止时间。过滤图线只连接可见提交，路径筛选后的详情和 diff 读取真实父提交。

历史查看从读取到渲染都使用当前会话与固定比较基准。提交详情标识失效时返回 `stale_history` 或 `stale_selection`。统计首屏时只调度默认 `HEAD` 的历史首批和原有工作树状态，分支列表、提交详情由用户交互触发。

## 提交图读取与布局

`$REPO` 为工作树根目录，`$HEAD_OID` 是历史会话开始时解析到的完整提交 ID。启动一个 Git 进程，按 NUL 分隔解析提交、父提交列表、摘要、作者及提交时间。 [Git `log`](https://git-scm.com/docs/git-log)

```sh
/usr/bin/git --no-pager -C "$REPO" log --topo-order --max-count=1000 \
    --no-color --no-notes --no-decorate --no-show-signature \
    -z --format='%H%x00%P%x00%s%x00%an%x00%ct' "$HEAD_OID" --
```

读满 200 条或到达 EOF 即返回一批。提前到达 EOF 或累计达到 1,000 条时设置 `exhausted`。`GraphLayout` 在各行保留未显示的父提交所在列。当前行使用已有对应列或空列，连接各父提交的列并向下一行延续。跨批次复用同一布局对象，返回每行节点列和线段端点。批大小和历史上限在历史模块中定义。

```mermaid
flowchart TD
    Read["收到历史页请求"] --> Session["绑定起始 OID 与读取会话"]
    Session --> Git["读取 Git 提交记录"]
    Git --> Layout["推进分支列并计算线段"]
    Layout --> Page["返回至多 200 行及结束标志"]
    Page --> Next{"还有历史记录"}
    Next -->|请求下一页| Git
    Next -->|结束| Close["回收 Git 子进程"]
```

## 区块暂存

已暂存 diff 由 `git diff --cached` 读取，有 `HEAD` 时比较 `HEAD` 与暂存区，未建立分支时沿用 Git 的空树基准。未暂存 diff 比较暂存区与工作区。`$PATHSPEC` 由当前会话的文件路径编码而成，只匹配所选路径。未跟踪文件逐个列出，使用 `git diff --no-index` 与 `/dev/null` 比较。区块暂存适用于两侧模式相同的已跟踪普通文本文件。 [Git `diff`](https://git-scm.com/docs/git-diff)

编辑器比较使用 `git status --porcelain=v2` 提供的 `HEAD` 与暂存区 blob OID。Rust 读取这两份文本，并用同一份未暂存补丁从暂存区文本重建工作区文本。无法组成文本比较时，返回原始 Git 补丁供界面显示。暂存仍使用原始补丁的字节。

```sh
/usr/bin/git -C "$REPO" diff \
    --no-ext-diff --no-textconv --no-color --no-renames \
    --src-prefix=a/ --dst-prefix=b/ --unified=3 --inter-hunk-context=0 -- "$PATHSPEC"
```

重读比较成功后，从原始字节保留完整文件头和所选 `@@` 区块。用 `git apply --cached --check --whitespace=nowarn -` 校验，再用 `git apply --cached --whitespace=nowarn -` 写入暂存区，两次都从标准输入读取同一补丁。完成后刷新两侧 diff 和工作树状态。 [Git `apply`](https://git-scm.com/docs/git-apply)

```mermaid
sequenceDiagram
    participant Tauri
    participant StageHunk
    participant GitRunner
    Tauri->>StageHunk: 传入工作树与所选区块
    StageHunk->>GitRunner: 重读未暂存 diff
    GitRunner-->>StageHunk: 返回原始补丁
    alt 当前 diff 与快照相同
        StageHunk->>GitRunner: 校验并写入暂存区
        GitRunner-->>StageHunk: 返回退出状态
    else 当前 diff 已变化
        StageHunk->>StageHunk: 标记过期选择
    end
    StageHunk->>GitRunner: 读取最新状态和两侧 diff
    StageHunk-->>Tauri: 返回暂存结果和刷新数据
```

## Rebase 恢复

用 `git rev-parse --path-format=absolute --git-path rebase-merge` 找工作树各自的 merge backend 状态目录，有目录时按 `u` 条目判断冲突。重开应用时再次读取。尝试继续前应处于 `can_continue`，继续时设置 `GIT_EDITOR=/usr/bin/true` 沿用已准备的提交说明。活跃 rebase 经用户确认可中止。执行 `git rebase --continue` 或 `git rebase --abort` 后，重新读取 `HEAD`、冲突与状态目录。 [Git `worktree`](https://git-scm.com/docs/git-worktree#_details) [Git `rebase`](https://git-scm.com/docs/git-rebase)

```mermaid
stateDiagram-v2
    state "读取工作树" as Inspect
    state "正常工作树" as Idle
    state "rebase 有冲突" as Conflicted
    state "可以尝试继续" as CanContinue
    [*] --> Inspect
    Inspect --> Idle : 状态目录不存在
    Inspect --> Conflicted : 目录存在且有未合并条目
    Inspect --> CanContinue : 目录存在且无未合并条目
    Idle --> Inspect : 刷新
    Conflicted --> Inspect : 刷新或中止后重读
    CanContinue --> Inspect : 刷新、继续或中止后重读
```

## 日志与计时

一次打开及其首屏读取共用 `traceId`，每次暂存、继续或中止分配新的标识。Tauri 边界输出结构化 JSON，字段包括 `event`、`trace_id`、`action`、`result` 和建会话后的 `resource_id`。Git 失败时记录稳定 `error_code`，可用时附退出状态。业务事件包括 `worktree_opened`、`history_first_paint`、`hunk_staged`、`rebase_action_finished` 和 `operation_failed`。

Rust 分别记录 Git 读满首批和布局的耗时，合并 `record_history_timing` 回传的前端耗时，按同一标识核对各阶段。首屏耗时是第一屏可见且可滚动时刻减去同一前端时钟记录的目录选择完成时刻。滚动数据按会话汇总。验收时从发布版 `.app` 的可执行文件收集 stdout 与 stderr。普通记录输出到 stdout，错误输出到 stderr。

正常完成和过期 diff 等业务拒绝用 `INFO`，可恢复的异常信号用 `WARN`，操作失败用 `ERROR`，开发诊断用 `DEBUG`。在掌握操作上下文的边界记录一次失败。日志采用字段白名单，省略仓库绝对路径、远端 URL、文件内容、补丁和原始 Git stderr。

## 可复现用例

下文 `git` 指 `/usr/bin/git`，命令从用例所属的工作树根目录执行。区块暂存和 rebase 使用临时仓库。整体门槛见总览。 [实施与验收](overview.md#实施与验收)

### 打开与历史

- 用 `cargo test --workspace` 验证普通工作树、linked worktree、detached HEAD、未提交过的空仓库、普通目录和 bare 仓库的区分。实际打开摘要与系统 Git 对照。
- 在临时仓库从根提交分出两个提交，再合并成第四个提交。每批两行，核对合并线能在跨批次后接到对应的父提交。
- 选择有合并历史的完整仓库，例如 `rust-lang/rust` 的本地克隆。用 `git rev-list --count "$HEAD_OID"` 确认可达提交数。记录 `HEAD`、Mac 机型、macOS、Git 版本和 commit-graph 状态，先测同一命令读出前 200 条的耗时。
- 用 `git rev-list --topo-order --max-count=1000 "$HEAD_OID" --` 对照应用返回的全部提交 ID 和顺序。用同一仓库、同一 `HEAD` 完全退出并重开发布版 `.app` 测五次，保留系统缓存的自然状态，记录所有结果并标记首次。

### 布局迭代读接口

- 用根提交、普通提交、重命名和合并提交验证右侧文件树与历史 diff。根提交对照空树，合并提交对照第一父提交，重命名保留两条路径。分别用系统 Git 核对元信息、状态和补丁。
- 切换本地分支的历史范围，核对 `headOid` 和第一行 OID。记录并比较前后的工作树 `HEAD`、`git diff --cached` 和工作区文件哈希。
- 快速切换历史会话、提交和文件，分别验证过期会话、提交或文件选择的错误结果。首批读取的作者和时间字段与 Git 输出对应，保留既有跨批次合并线验收。
- 已用本机 Apple Git 核对历史作者与时间、本地引用、根提交和重命名的只读命令。界面交互用桌面构建产物复验。

### 区块暂存

1. 在临时仓库提交有 48 行的 `notes demo.txt`。修改第 4 行并用 `git add` 暂存，再修改第 20 行和第 40 行。保存 `git rev-parse HEAD` 和 `git hash-object --no-filters -- 'notes demo.txt'` 的结果。
2. 暂存第 20 行的区块。`git diff --cached -- 'notes demo.txt'` 应包含第 4 和第 20 行，`git diff -- 'notes demo.txt'` 应只剩第 40 行。`HEAD` 和工作区文件哈希应与暂存前记录一致。
3. 重做并打开 diff。用终端再次修改第 20 行后，从旧视图点击暂存。确认刷新 diff，暂存区只保留原先第 4 行的改动。

### 继续和中止 rebase

1. 准备两套独立临时仓库。每套从 `upstream` 根提交创建 `topic` linked worktree，两条分支各自修改并提交 `conflict.txt` 的同一行。再在 `topic` 提交一个只新增 `later.txt` 的提交。确认 `topic` 干净，记录原始提交。
2. 在两套 `topic` 工作树运行 `GIT_SEQUENCE_EDITOR=/usr/bin/true /usr/bin/git rebase --interactive upstream`，使 rebase 停在 `conflict.txt`。核对 `topic` 冲突与主工作树的正常状态。用 `⌘Q` 完全退出应用后重开，选回 `topic` 并复查冲突和中止入口。
3. 第一套解决冲突后运行 `git add -- conflict.txt`，刷新并继续。`git symbolic-ref --short HEAD` 应返回 `topic`，`git merge-base --is-ancestor upstream HEAD` 应成功，`git rev-list --count upstream..HEAD` 应为 2。核对 `HEAD:conflict.txt` 的解决内容和 `HEAD:later.txt`。
4. 第二套从重开的 `.app` 中止。核对 `git symbolic-ref --short HEAD` 返回 `topic`，`git rev-parse HEAD` 与开始前相同，两个文件均恢复原内容。两套结束时 `git status --porcelain=v2` 为空，`rebase-merge` 路径消失。
