# Bushlark 可行性分析

**可以用 Rust 重写 Rebased。建议保留它的核心 Git 工作流，首版采用 Rust 核心、系统 Git 和 Tauri 2，先做 macOS。** 最值得复现的是提交图、区块暂存和交互式 rebase。这三项也最能检验重写后的产品是否好用。

我以 **Rebased `1.1.24`** 为分析基线。它是裁剪后的 IntelliJ Community 发行版，仍携带 JetBrains Runtime，Apple Silicon 安装包约 **318 MB**。源码里，Fetch、Push 和常规 Rebase 已经通过外部 `git` 进程执行。Rust 重写的主要工作量会落在重新实现 IntelliJ 提供的提交图、编辑器、文件状态跟踪和操作恢复。 [发行页面](https://github.com/DetachHead/rebased/releases/tag/1.1.24) [构建配置](https://github.com/DetachHead/rebased/blob/1.1.24/build/src/org/jetbrains/intellij/build/RebasedProperties.kt) [Git 命令实现](https://github.com/DetachHead/rebased/blob/1.1.24/plugins/git4idea/backend/src/commands/GitImpl.java)

| 功能 | Rust 重写的关键点 |
| --- | --- |
| **提交图** | 用 `git rev-list --topo-order --parents` 读取提交关系，在 Rust 中计算分支线与合并线。固定查询的起始引用，让翻页前后的线条保持连续。界面只渲染可见行，选中提交后再加载文件和 diff。 [上游图布局实现](https://github.com/DetachHead/rebased/blob/1.1.24/platform/vcs-log/graph/src/com/intellij/vcs/log/graph/impl/facade/PermanentGraphImpl.kt) |
| **区块暂存** | 分别表示 `HEAD`、暂存区和工作区。同一个文件可以同时有已暂存和未暂存的修改。用 `git status --porcelain=v2 -z` 读取状态，应用所选区块前校验补丁仍然适用。 [Git 状态格式](https://git-scm.com/docs/git-status#_porcelain_format_version_2) [上游部分提交测试](https://github.com/DetachHead/rebased/blob/1.1.24/plugins/git4idea/tests/git4idea/tests/GitPartialCommitTest.kt) |
| **交互式 rebase 与冲突** | 界面编辑 Git 生成的 todo，Git 执行历史重写。应用重开后，从当前 worktree 读取操作状态，恢复继续、中止和冲突处理入口。冲突编辑器应标注两侧实际来源，因为 rebase 中 `ours` 指向上游和已经重放的提交。 [上游交互式 rebase](https://github.com/DetachHead/rebased/blob/1.1.24/plugins/git4idea/backend/src/rebase/interactive/GitInteractiveRebaseUsingLog.kt) [Git rebase 文档](https://git-scm.com/docs/git-rebase) |

**桌面框架取决于界面是否也要用 Rust。** 接受 TypeScript 界面，我会选 **Tauri 2 + CodeMirror 6**，用现成的文本编辑和双栏 diff 能力做首版，三方冲突工作流由应用实现。界面也要求用 Rust，我会选 **GPUI** 先做 macOS 原型，重点验证长列表、文本选择和三方编辑。GPUI 仍处于 1.0 前，升级成本也要计入。两条路线都可以共用同一个 Rust 核心。 [Tauri 进程模型](https://tauri.app/concept/process-model/) [CodeMirror Merge](https://github.com/codemirror/merge) [GPUI 官方说明](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md)

**Git 后端首版选系统 Git。** 这样可以沿用用户配置的 hooks、SSH、凭据助手和签名。`git2` 有 rebase API，`gix` 提供纯 Rust 的仓库与对象操作。如果实测显示进程调用拖慢了历史读取，可以先评估替换这条读路径，写操作继续由 Git 执行。 [git2 Rebase API](https://docs.rs/git2/latest/git2/struct.Rebase.html) [gitoxide 能力清单](https://github.com/GitoxideLabs/gitoxide/blob/main/crate-status.md)

按一名熟悉 Rust 和桌面开发的工程师、macOS 首发、沿用已配置的 Git 凭据估算：

| 阶段 | 交付和验收 | 估算 |
| --- | --- | --- |
| 技术原型 | 在真实大仓库验证提交图首屏与滚动。在临时仓库验证区块暂存，以及 rebase 冲突后重开应用并继续。 | 3–5 天 |
| 日常可用版 | 打开仓库、切分支、看提交图和 diff、按区块暂存、提交、fetch 和 push。 | 从启动算约 6–10 周 |
| Rebased 核心体验 | 从提交图发起交互式 rebase，支持重排、改消息、合并提交，以及三方冲突编辑、继续和中止。 | 再约 4–8 周 |

我用本机 Git `2.51.2` 在临时仓库验证了三种行为：同一文件同时存在已暂存和未暂存修改、文件名含换行时的重命名解析、linked worktree 中 rebase 冲突后的继续与中止。工期是规划估算。桌面方案的冷启动、内存、安装包大小和大仓库交互需要以原型实测为准。Windows/Linux 分发、IntelliJ 的 changelist 和 shelf、插件兼容各自会扩大交付范围。

发布时建议使用独立项目名、图标和界面。如果转写上游源码，按具体文件核对许可并保留适用的版权和 NOTICE。上游贡献政策明确排除 AI 生成代码，因此独立项目更适合这条重写路线。 [上游构建条款](https://github.com/DetachHead/rebased/blob/1.1.24/LICENSE.txt) [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0#redistribution) [上游贡献政策](https://github.com/DetachHead/rebased/blob/1.1.24/CONTRIBUTING.md#ai-code-policy)
