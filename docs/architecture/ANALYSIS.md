# Bushlark 技术选型分析

Bushlark 采用 Rust、GPUI、GPUI Kit 和系统 Git。目标是让提交图、差异和索引操作直接使用同一份 Rust 仓库数据。[技术架构](ARCHITECTURE.md)

## 桌面框架

上一版界面运行在 Tauri 的 WKWebView 中。历史数据、文件选择和独立窗口要经过命令序列化与页面事件。原生版使用 GPUI 实体、后台任务和窗口句柄，保留了已有的 Rust 提交图和补丁解析。原生版的最近仓库与偏好改用独立文件，旧网页存储仍保留在原位置。

[GPUI Kit 的应用入口](https://gpui-kit.com/docs/getting-started/)提供相互匹配的 GPUI、组件和默认资源。选用 Kit 1.2.0 的 `gpui-pre` 后端，锁定官方 GPUI 0.3.0。数据密集的日志使用 `uniform_list`，用 `canvas` 画每行的提交节点与合并线。输入法、焦点、文本编辑、快捷键、命令面板和可拖动分栏由 GPUI 与 Kit 处理。

Kit 的补丁查看器只读。普通文本比较、选区、标记和行内差异使用它的 `DiffState`。工作区、暂存区及三方冲突结果由独立的 `EditorState` 编辑。区块写入仍以 Git 生成的补丁为准。Syntect 负责词法高亮，界面和编辑器共用 Bushlark 自定义的亮色或暗色配色。

## Git 后端

`bushlark-core` 继续调用 `/usr/bin/git`，保留系统 Git 的仓库格式、钩子、签名、凭据助手和冲突状态。所有命令使用参数数组，补丁和提交消息通过标准输入传递。在打开用户指定的仓库前清除可能重定向工作树、索引或对象库的 Git 环境变量。

命令行后端需要处理子进程、状态变化、非 UTF-8 路径和 Git 版本差异。交互式变基依赖系统 Git 的状态目录与序列编辑器约定。新增写入先通过临时仓库校验，覆盖失败后保留原内容与重新打开工作树后的恢复。参见 [Git status](https://git-scm.com/docs/git-status)、[git apply](https://git-scm.com/docs/git-apply)、[git rebase](https://git-scm.com/docs/git-rebase) 和 [git worktree](https://git-scm.com/docs/git-worktree)。

## 交互参考与许可

| 项目 | 对照内容 |
| --- | --- |
| [Rebased 1.1.24](https://github.com/DetachHead/rebased/blob/1.1.24/screenshot.png) | 提交图居中，左侧组织变更与提交说明，右侧分隔文件和提交详情 |
| [OpenIDEA 版本控制指南](https://github.com/l0ng-ai/openidea/blob/72676bb95c42daaee2fd0f343b2f083c97b03925/docs/zh/guide/vcs.mdx) | 提交勾选、变基计划、工作树、远程、文件历史和冲突处理 |
| [Winc Git 工作流](https://github.com/DEEIX-AI/Winc/tree/8ce3ed18d5ada89cba43bef327c3dc7606c77f4f/crates/winc-app/src/app/git) | 多仓库切换、暂存与勾选两种提交模式、组合差异和逐行注释 |

三个参考客户端的默认布局、键位和编辑器行为存在差异。Bushlark 沿用自己的产品名称、图标和界面代码。参考客户端的源码、商标与图标不随应用分发。项目随附字体和 vscode-icons 图标的声明保存在[许可目录](../../resources/licenses/)。
