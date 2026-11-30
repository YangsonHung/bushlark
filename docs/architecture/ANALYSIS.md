# Bushlark 技术选型分析

Bushlark 采用 Rust 核心、系统 Git 和 Tauri 2，面向 macOS 提供提交图、区块暂存和交互式 rebase 恢复。 [技术架构](ARCHITECTURE.md)

分析基线是 **Rebased `1.1.24`**。它基于 IntelliJ Community，随应用分发 JetBrains Runtime。Fetch、Push 和常规 rebase 通过外部 `git` 进程执行。独立的 Rust 客户端需要自行提供 IntelliJ 原本负责的提交图、编辑器、文件状态跟踪和操作恢复。 [发行页面](https://github.com/DetachHead/rebased/releases/tag/1.1.24) [构建配置](https://github.com/DetachHead/rebased/blob/1.1.24/build/src/org/jetbrains/intellij/build/RebasedProperties.kt) [Git 命令实现](https://github.com/DetachHead/rebased/blob/1.1.24/plugins/git4idea/backend/src/commands/GitImpl.java)

| 功能 | 设计依据 |
| --- | --- |
| **提交图** | 用 `git rev-list --topo-order --parents` 读取提交关系，在 Rust 中计算分支线与合并线。固定查询的起始引用，让翻页前后的线条保持连续。界面只渲染可见行，选中提交后再加载文件和 diff。 [上游图布局实现](https://github.com/DetachHead/rebased/blob/1.1.24/platform/vcs-log/graph/src/com/intellij/vcs/log/graph/impl/facade/PermanentGraphImpl.kt) |
| **区块暂存** | 分别表示 `HEAD`、暂存区和工作区。同一个文件可以同时有已暂存和未暂存的修改。用 `git status --porcelain=v2 -z` 读取状态，应用所选区块前校验补丁仍然适用。 [Git 状态格式](https://git-scm.com/docs/git-status#_porcelain_format_version_2) [上游部分提交测试](https://github.com/DetachHead/rebased/blob/1.1.24/plugins/git4idea/tests/git4idea/tests/GitPartialCommitTest.kt) |
| **交互式 rebase 恢复** | Git 执行历史重写。应用重开后，从当前工作树读取操作状态，恢复继续和中止入口。rebase 中 `ours` 指向上游和已经重放的提交，解释冲突内容时要保留这层含义。 [上游交互式 rebase](https://github.com/DetachHead/rebased/blob/1.1.24/plugins/git4idea/backend/src/rebase/interactive/GitInteractiveRebaseUsingLog.kt) [Git rebase 文档](https://git-scm.com/docs/git-rebase) |

## 桌面框架

Tauri 2 支持 TypeScript 界面，CodeMirror 6 提供文本选择和 diff 编辑器。GPUI 可用于全 Rust 界面，需要单独验证长列表、文本选择、diff 和三方编辑的实现成本。提交图、区块暂存和 rebase 状态读取由独立的 Rust 核心提供，两种界面可以共用。 [Tauri 进程模型](https://tauri.app/concept/process-model/) [CodeMirror Merge](https://github.com/codemirror/merge) [GPUI 官方说明](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md)

## Git 后端

系统 Git 沿用用户配置的 hooks、SSH、凭据助手和签名。`git2` 提供 rebase API，`gix` 提供纯 Rust 的仓库与对象操作。如果进程调用成为历史读取的瓶颈，可以针对该只读路径评估替代实现。 [git2 Rebase API](https://docs.rs/git2/latest/git2/struct.Rebase.html) [gitoxide 能力清单](https://github.com/GitoxideLabs/gitoxide/blob/main/crate-status.md)

## 上游参考

Bushlark 使用独立的项目名、图标和界面。使用上游源码或资产时，按具体文件核对许可并保留适用的版权和 NOTICE。 [上游构建条款](https://github.com/DetachHead/rebased/blob/1.1.24/LICENSE.txt) [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0#redistribution) [上游贡献政策](https://github.com/DetachHead/rebased/blob/1.1.24/CONTRIBUTING.md#ai-code-policy)
