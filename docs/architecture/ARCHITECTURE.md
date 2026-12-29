# Bushlark 技术架构

Bushlark 是原生 macOS Git 客户端。根包 `bushlark` 负责窗口、交互、后台任务和本地偏好。`crates/bushlark-core` 负责仓库会话、Git 协议、图布局和写入校验。两者直接交换 Rust 类型。[技术选型分析](ANALYSIS.md)

## 工具链

| 依赖 | 用途 |
| --- | --- |
| Rust 2024、Cargo resolver 3 | 版本随本机默认工具链，安装要求见 [rust-toolchain.toml](../../rust-toolchain.toml) |
| [GPUI Kit](https://github.com/longbridge/gpui-kit) 1.2.0 | 使用 `gpui-pre`、`component`、`assets`、`syntect`。组件包含输入、菜单、分栏、命令面板和差异查看器 |
| [GPUI](https://github.com/zed-industries/gpui) 0.3.0 | Kit 锁定并重新导出官方 GPUI。macOS 后端用 AppKit 和 Metal，支持运行时着色器编译 |
| `notify`、`async-channel` | 接收工作树和 Git 目录事件，合并连续通知 |
| `chrono`、`serde_json` | 本地时区显示、偏好和内置主题资源 |
| `similar`、`tempfile` | 将编辑器选区映射到已提交行，在原目录写入编辑结果，为历史拆分提供隔离索引 |
| `icu_normalizer` | 比较本地和目标路径前执行 Unicode NFC 规范化，识别 macOS 同名路径 |
| `/usr/bin/git` | 执行读写命令，保留 Git 对凭据、签名、钩子和操作恢复的支持 |
| Node.js | 用标准库运行分层检查、原生回归驱动和发布打包脚本 |

版本以 [Cargo.toml](../../Cargo.toml)、[核心清单](../../crates/bushlark-core/Cargo.toml) 和 [Cargo.lock](../../Cargo.lock) 为准。运行和构建应用无需前端开发服务、JavaScript 运行时或浏览器。Node.js 的版本记录在 [`.nvmrc`](../../.nvmrc)。

## 前端分层

原生界面沿用 FSD 的分层和业务切片。跨层使用 `crate::` 路径，切片以 `mod.rs` 暴露入口。下层通过 GPUI 事件通知装配层。[前端协作规则](../../src/AGENTS.md)

| 目录 | 职责 |
| --- | --- |
| `src/app` | 初始化 Kit、图标、字体、主题、菜单和主窗口 |
| `src/pages` | 启动页、目录选择、仓库标签和关闭确认 |
| `src/widgets/workbench` | 组合工作台、管理各仓库请求、执行操作、处理子视图事件 |
| `src/features/workbench` | 历史、分支对比、推送预览、逐行注释、文件树、变更分组、差异、索引编辑、冲突编辑和变基计划 |
| `src/features/settings` | 预览外观、字体、语言和 Git 选项，应用或取消草稿 |
| `src/entities` | 文件树、文件图标、按行选择和文件系统观察 |
| `src/shared` | 通用控件、主题、偏好、快捷键与原生菜单项 |
| `resources/` | 应用图标、字体、文件图标映射、主题和第三方许可 |

`node scripts/check-fsd-boundaries.mjs` 检查原生目录和显式 `crate::` 导入。Rust 模块可见性控制私有实现的访问。

## 状态归属

```mermaid
flowchart LR
    Window["GPUI 窗口"] --> Workspace["Workspace"]
    Workspace --> Workbench["每棵工作树一个 Workbench"]
    Workbench --> Session["Arc&lt;WorktreeSession&gt;"]
    Workbench --> Views["历史、差异和编辑器实体"]
    Session --> Git["SystemGit"]
    Git --> Disk["HEAD、索引、工作区和操作目录"]
    Disk --> Notify["文件系统事件"]
    Notify --> Workbench
```

`Workspace` 根据 Git 返回的工作树根目录复用已打开的仓库。每个 `Workbench` 拥有自己的历史范围、选中项、提交说明、待提交行、标签和写入状态。关联工作树保留独立索引和操作目录，共用同一 Git 公共目录的应用内写锁。

同步 Git 工作在 GPUI 后台执行器中运行。主线程通过弱实体句柄接收结果。写入开始和结束时切换请求代次。历史首批查询和翻页串行，筛选变化时用最新参数重新开始。提交详情还要匹配历史 ID 与提交 ID。独立窗口和标签页使用同一差异实体。独立窗口发起写入前先激活来源工作树。编辑器保存期间停止接收编辑，写入或关闭操作用实体 ID 定位目标。

Git 状态是界面显示的依据。目录变更和窗口重新激活都会触发刷新。写入出错也要重新读取状态，因为 Git 可能已进入冲突、更新引用或完成提交。显式提交后再推送时，只有发起仓库仍处于活动状态才打开推送预览。

偏好、近期仓库、书签、更改列表和最近提交说明写入 `~/Library/Application Support/com.yangsonhung.bushlark/settings.json`。旧网页存储不自动导入。用户主动搁置的补丁位于当前工作树 Git 目录的 `bushlark-shelves/`。

## Git 工作流

- **提交图。** `git log` 固定起点，按 NUL 分隔字段，普通历史每批读取 200 条，按需续读到结束。图布局保留尚未遇到的父节点所在列。筛选结果在后台确定可见提交集合，避免把线段连接到已过滤的父节点。按路径查询时，详情另取真实父提交。根提交与空树比较，合并提交使用第一父提交。
- **暂存与部分提交。** `git status --porcelain=v2 -z` 区分索引和工作区。选取行或区块时保存来源和对应补丁。提交前比对真实状态、计划和树对象，按勾选项生成临时索引。未选中的工作区内容和已暂存内容分别保留。提交成功后若同步真实索引失败，返回 `commit_needs_review`，停止后续推送。
- **历史重写。** 线性计划固定完整的提交列表，Git 生成的待办序列必须匹配原列表。变基命令和改写说明分开传递。继续、跳过、中止和重置在锁内重查操作状态。文件内容、索引或计划改变时拒绝过期确认。按文件拆分在临时索引里核对文件树，重建提交后用原对象 ID 约束引用更新。从提交中移除文件则由 Git 变基重放后续提交。
- **远程与工作树。** 分支推送固定源对象 ID、目标、远程地址及本地已知目标版本。强制推送使用显式租约，保护 `main` 和 `master`。推送预览按原始提交对象加载文件。拉取先获取再集成。批量快进按上游去重，多仓库获取按公共目录去重。移除关联工作树前检查未跟踪、忽略文件、未结束的 Git 操作与搁置记录。

完整范围和测试约束见[客户端验收](../features/2026-11-30-MacOSClient/overview.md)及[核心实现](../features/2026-11-30-MacOSClient/backend-implementation.md)。

## 构建与分发

`cargo build --locked --release` 生成应用二进制。仅在调试验收时启用 `driver`，使用 GPUI Kit 进程内输入和 Metal 截图，分发包不启用该特性。

`node scripts/package-macos.mjs` 组装 `target/macos/Bushlark.app`，生成 Info.plist，检查架构、临时签名和启动首帧，再生成 DMG、校验和与本地 cask。打包工具按锁定的 macOS 依赖图生成许可正文，校验适用 MPL 的源码归档。缺失的许可文件通过[版本映射](../../resources/licenses/rust-license-overrides.json)定位。详见[安装包说明](../../README.zh-CN.md#构建安装包)。
