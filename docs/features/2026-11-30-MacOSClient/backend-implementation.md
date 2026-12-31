# Rust 核心与系统 Git

[客户端总览](overview.md) / [原生界面](frontend-implementation.md) / [技术架构](../../architecture/ARCHITECTURE.md)

## 数据与并发

[WorktreeSession](../../../crates/bushlark-core/src/lib.rs) 绑定 Git 返回的根路径与会话 ID。`HeadState` 分别表示本地分支、分离的 HEAD 和未产生首个提交的分支。`WorktreeSnapshot` 保存 HEAD、文件状态和变基状态。[状态解析](../../../crates/bushlark-core/src/status.rs)使用 `status --porcelain=v2 -z` 和原始路径，界面的路径字符串用于展示。

[SystemGit](../../../crates/bushlark-core/src/git.rs) 通过参数数组调用 `/usr/bin/git`，输入内容走标准输入。工作树和索引相关的环境变量不会从启动应用的终端继承。只读状态查询禁止可选索引锁。克隆和初始化子模块时禁用仓库钩子。普通写入保留 Git 的配置，网络操作依赖非交互式凭据助手或可用的 SSH 环境。

每个会话单独维护历史进程和差异预览。对同一 Git 公共目录的写入在应用内串行。外部工具仍可操作仓库，因此涉及确认的命令在写入前重新读取其依赖的 Git 状态。写入完成或失败后都更新当前工作树的状态。

## 读取路径

| 模块 | 行为 |
| --- | --- |
| [history](../../../crates/bushlark-core/src/history.rs) | 历史会话固定提交起点并持续分页。按需选用拓扑顺序、日期顺序、第一父提交和条件筛选。跨页保留父节点所在列 |
| [commit](../../../crates/bushlark-core/src/commit.rs) | 根据历史 ID 和提交 ID 读取说明、真实父提交与文件。以 `diff-tree -r -M --raw -z` 识别状态和重命名 |
| [inspect](../../../crates/bushlark-core/src/inspect.rs) | 查询作者与提交者、包含分支、签名、文件树、逐行注释、工作区和历史文件内容。[逐行注释](../../../crates/bushlark-core/src/inspect/blame.rs)解析 Git 的引号与转义路径。由当前行选区映射到 HEAD，避免 `git log -L` 使用超出文件范围的行号 |
| [diff](../../../crates/bushlark-core/src/diff.rs)、[documents](../../../crates/bushlark-core/src/documents.rs) | 分开提供 HEAD 到索引、索引到工作树的实际补丁，以及可用的完整文本。区块索引始终指向 Git 原始补丁 |
| [operations](../../../crates/bushlark-core/src/operations.rs) | 读取分支、工作树、远程、上游状态、贮藏和推送预览。远程地址的凭据不显示在界面中 |

日志中的「我」在每个工作树开始查询时通过 `git var GIT_AUTHOR_IDENT` 取得生效的作者邮箱。用尖括号限定完整邮箱，正则模式下转义邮箱中的特殊字符。分页沿用本次查询的条件。

[仓库身份设置](../../../crates/bushlark-core/src/identity.rs)只读写本地 Git 配置中的姓名、邮箱、签名格式、签名密钥标识与签名开关。应用不扫描用户密钥目录。保存前重新读取原值，拒绝覆盖已改变的设置。每个键通过单独的 `git config --local` 命令更新，后续命令失败时报告已经保存的键。

## 提交和部分暂存

[record](../../../crates/bushlark-core/src/record.rs) 接收四种提交来源。

| 来源 | 内容 |
| --- | --- |
| `Index` | 整个真实暂存区 |
| `Selected` | 勾选的文件。一个文件两侧都有变化时，取其暂存版本 |
| `Partial` | 完整文件与从指定补丁侧选取的区块和行 |
| `MessageOnly` | 修订最近一次的消息，不带入其他已暂存的文件 |

`prepare_commit` 绑定所选文件、原始 HEAD、当前 Git 操作、索引树和计划提交的树。按选择生成临时索引并执行启用的[提交检查](../../../crates/bushlark-core/src/record/checks.rs)。`commit_prepared` 在写入前重建并核对计划。对未选中的文件不执行整仓重置。部分提交结束后把需要同步的变更写回真实索引。若提交已生成但索引同步失败，返回 `commit_needs_review`。此时须先核对实际提交和暂存区，不自动重试提交或发起推送。

批量暂存和取消暂存通过 `update_files` 先检查全部目标及路径冲突，再用 NUL 分隔的字面路径一次写入。批量还原只接受已跟踪文件的未暂存修改、删除或类型变化。`preview_discard` 记录工作树、目标文件和完整补丁。`discard_files` 在确认后重新检查每一份补丁和路径，再用一次 `git apply --reverse` 将确认过的差异从工作区移除。不会写入索引或删除未跟踪文件。

[selection](../../../crates/bushlark-core/src/selection.rs) 将原始 Git 区块转换为只包含选定行的补丁。先检查补丁可应用，再执行暂存、取消暂存或还原工作区内容。三栏索引编辑核对两侧补丁和模式，以 `hash-object` 写入对象，通过 `update-index --index-info -z` 更新所选索引项。该操作不会保存工作区文件。

## 操作与恢复

- [integration](../../../crates/bushlark-core/src/integration.rs) 读取当前工作树对应的 Git 操作目录。继续、跳过与中止前重新核对操作类型、位置、索引、相关文件内容和待办序列。重置支持 soft、mixed、hard 与 keep。通过 `--onto` 更换基底时，重放范围由上游决定，受保护历史的判断以实际新基底为准。遇到合并提交，拣选和还原先核对所选主线父提交的对象 ID。[路径检查](../../../crates/bushlark-core/src/integration/paths.rs)覆盖重置、重放、外部变基的标签和根提交，避免覆盖被忽略文件。
- [rewrite](../../../crates/bushlark-core/src/integration/rewrite.rs) 为线性变基固定提交列表。Git 生成的原始计划与预览一致后，才应用新的顺序和动作。变基说明与执行命令分开传递。
- [按文件拆分与移除](../../../crates/bushlark-core/src/integration/rewrite/files.rs)在临时索引中反向应用选中的文件，再正向应用并核对原始树。拆分保留作者信息，以原始对象核对补丁和末端文件树。移除要求没有已跟踪文件的本地修改，经 `git rebase --onto` 重放后续提交。使用 `git commit-tree` 时显式遵循签名配置，跳过常规提交钩子。撤销前检查当前分支、新末端、已发布范围和操作状态。目标路径检查与实际写入均读取原始 Git 对象。对照忽略文件时使用相同的 Unicode 规范化和大小写处理。
- [conflict](../../../crates/bushlark-core/src/integration/conflict.rs) 读取基准、阶段 2 和阶段 3，确认前重新核对冲突。变基时阶段 2 是上游和已重放内容，阶段 3 是正在重放的提交。选中不存在的一侧意味着删除。符号链接取链接目标字节。子模块按 `160000` 模式写入父仓库索引，跳过嵌套仓库签出。
- [分支批量更新](../../../crates/bushlark-core/src/operations/branches.rs)按远程获取，跳过无法快进的分支和关联工作树正在使用的分支。拉取先获取再集成。切换或合并保护本地忽略文件。强制推送使用绑定目标版本的显式租约，并保护 main 与 master。[远程删除](../../../crates/bushlark-core/src/operations/refs.rs)将租约绑定到完整对象。附注标签使用标签对象 ID。远程分支通过配置的抓取规则定位，映射不唯一时拒绝删除。推送预览禁用本地替换对象。
- [discovery](../../../crates/bushlark-core/src/discovery.rs) 处理浅仓库、子模块和嵌套仓库查找。按索引中模式为 `160000` 的记录发现子模块，验证实际工作树根目录和当前提交后打开独立会话。会话在操作时检查根目录的 `.git`，避免外部取消初始化后 Git 向上查找到父仓库。添加子模块前拒绝在 HTTP 和 HTTPS 地址中嵌入凭据，避免写入并暂存到 `.gitmodules`。同时检查目标目录、`.gitmodules` 修改和进行中的 Git 操作。`git --literal-pathspecs submodule add` 让内部暂存命令按字面路径选择文件。更新与同步也按精确路径执行，操作前复查所选子模块。
- [项目设置检查](../../../crates/bushlark-core/src/inspect.rs)在打开项目和保存本地配置前检查 Git 索引及忽略规则。用户已从工作区删除受跟踪的 `.bushlark/.gitignore` 时，保留该删除。[移除工作树](../../../crates/bushlark-core/src/operations.rs)检查锁、未提交状态、忽略文件、进行中操作和未恢复的搁置记录。只有确认一起移除本地设置后，才允许目录中仅有内容与应用保存值逐字节一致的 `.gitignore` 和 `workspace.json`。即使 Git 只列出整个忽略目录，也会检查实际内容。
- [shelf](../../../crates/bushlark-core/src/shelf.rs) 将用户主动搁置的普通文本补丁保存在当前工作树 Git 目录的 `bushlark-shelves/`。恢复时校验原始版本，防止补丁落到另一处相似文本。[按文件恢复](../../../crates/bushlark-core/src/stored.rs)使用 Git 返回的 NUL 分隔文件名，对照补丁边界提取选中内容。按文件应用会保留原记录。历史提交支持正向与反向选择，重命名同时检查原路径和目标路径。

## 验收方法

环境见[客户端验收](overview.md#验收记录)。从根目录运行 `cargo test --locked --release -p bushlark-core`。临时仓库由[测试入口](../../../crates/bushlark-core/tests/prototype.rs)创建。独立场景在[工作流测试](../../../crates/bushlark-core/tests/operations/)中。

- 使用空仓库、根提交、普通提交、合并、重命名、分离 HEAD、含换行和通配符的路径，核对选定引用、历史页、图线和差异。
- 分别检查 `git show HEAD:<路径>`、`git show :<路径>` 和工作树字节。覆盖已有暂存、同文件两侧变更、部分选择、提交检查、失败钩子、过期预览与索引编辑。
- 在独立关联工作树中中断并重开变基会话，分别走继续与中止。再覆盖编辑待办、跳过、重写说明、二进制冲突和重置确认失效。
- 以本地裸仓库核对推送预览、显式租约、上游设置和目标变化。验证搁置、按文件恢复贮藏、未跟踪二进制文件、工作树锁、子模块覆盖保护和浅历史补全。
