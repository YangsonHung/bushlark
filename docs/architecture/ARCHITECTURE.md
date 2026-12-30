# Bushlark 技术架构

Bushlark 是原生 macOS Git 客户端。根包 `bushlark` 负责窗口、交互、后台任务和本地偏好。`crates/bushlark-core` 负责仓库会话、Git 协议、图布局和写入校验。两者直接交换 Rust 类型。[技术选型分析](ANALYSIS.md)

## 工具链

| 依赖 | 用途 |
| --- | --- |
| Rust 2024、Cargo resolver 3 | 版本随本机默认工具链，安装要求见 [rust-toolchain.toml](../../rust-toolchain.toml) |
| [GPUI Kit](https://github.com/longbridge/gpui-kit) 1.2.0 | 使用 `gpui-pre`、`component`、`assets`、`syntect`。组件包含输入、菜单、分栏、命令面板和差异查看器 |
| [GPUI](https://github.com/zed-industries/gpui) 0.3.0 | Kit 锁定并重新导出官方 GPUI。macOS 后端用 AppKit 和 Metal，支持运行时着色器编译 |
| `alacritty_terminal` 0.26 | 为每个本地终端会话创建伪终端，解析终端控制序列，维护屏幕缓冲和滚动历史 |
| `notify`、`async-channel` | 接收工作树和 Git 目录事件，合并连续通知 |
| `chrono`、`serde_json` | 本地时区显示、偏好、文件图标和语法高亮样式 |
| `similar`、`tempfile` | 将编辑器选区映射到已提交行，在原目录写入编辑结果，为历史拆分提供隔离索引 |
| `icu_normalizer` | 比较本地和目标路径前执行 Unicode NFC 规范化，识别 macOS 同名路径 |
| `/usr/bin/git` | 执行读写命令，保留 Git 对凭据、签名、钩子和操作恢复的支持 |
| [xtask](../../xtask/Cargo.toml) | 独立的 Rust 工作区成员，负责原生窗口回归、应用打包和依赖许可证收集 |

版本以 [Cargo.toml](../../Cargo.toml)、[核心清单](../../crates/bushlark-core/Cargo.toml) 和 [Cargo.lock](../../Cargo.lock) 为准。应用和开发工具共用 Rust 工具链与锁文件。[Cargo 别名](../../.cargo/config.toml)通过 `--locked` 运行 [xtask](../../xtask/src/main.rs)。应用不依赖工具包。

## 原生界面模块

窗口级交互由 `Workspace` 处理。每个工作树的状态、操作和视图归同一个 `Workbench` 管理。模块入口使用同名 Rust 文件，子模块放在同名目录里。例如，提交记录的状态在 [history.rs](../../src/workbench/history.rs)，查询和列表交互在 [history/log.rs](../../src/workbench/history/log.rs)。

| 入口 | 职责 |
| --- | --- |
| [src/main.rs](../../src/main.rs) | 解析启动参数，初始化 GPUI Kit、字体、主题、菜单和主窗口 |
| [src/workspace.rs](../../src/workspace.rs) | 启动页、目录选择、工作树打开和关闭确认 |
| [src/workspace/windows.rs](../../src/workspace/windows.rs) | 管理项目窗口、激活目标工作树、跨仓库获取和退出检查 |
| [src/workspace/switcher.rs](../../src/workspace/switcher.rs) | 标题栏项目入口、已打开项目、最近项目和键盘筛选 |
| [src/workbench.rs](../../src/workbench.rs) | 持有 Git 会话，调度后台请求，监听工作树变化，协调面板和编辑器 |
| [src/workbench/layout.rs](../../src/workbench/layout.rs) | 组合左侧分栏、日志、右侧通知和底部工具区，按可用空间调整可见面板 |
| [src/workbench/rail.rs](../../src/workbench/rail.rs) | 工具图标的拖放换位、分组和布局重置。按工作树保存排列，活动工具由窗口维护 |
| [src/workbench/dock.rs](../../src/workbench/dock.rs) | 切换工具窗口、管理终端标签页、显示 Git 控制台和通知 |
| [src/workbench/terminal.rs](../../src/workbench/terminal.rs) | 运行本地 Shell，处理[输入](../../src/workbench/terminal/input.rs)及[屏幕绘制](../../src/workbench/terminal/screen.rs) |
| [src/workbench/search.rs](../../src/workbench/search.rs) | 在项目文件、引用、已加载提交和命令中查询并跳转 |
| [src/workbench/changes.rs](../../src/workbench/changes.rs) | 变更分组、更改列表、暂存和提交。变更面板与差异编辑器共用[提交选择](../../src/workbench/selection.rs) |
| [src/workbench/changes/groups.rs](../../src/workbench/changes/groups.rs) | 合并单一子目录链，为分组和目录记录后代文件范围，生成可见行序列 |
| [src/workbench/changes/tree.rs](../../src/workbench/changes/tree.rs) | 虚拟列表、目录展开与折叠、键盘和鼠标选行、勾选与目标定位 |
| [src/workbench/changes/toolbar.rs](../../src/workbench/changes/toolbar.rs) | 按暂存层和筛选结果确定操作范围，调度批量写入、预览和视图选项 |
| [src/workbench/history.rs](../../src/workbench/history.rs) | 提交图、日志、分支对比、提交详情和按文件重写历史 |
| [src/workbench/diff.rs](../../src/workbench/diff.rs) | 文本和图片差异、补丁选区、索引编辑 |
| [src/workbench/tabs.rs](../../src/workbench/tabs.rs) | 工作树内的文档标签、独立窗口和编辑器事件 |
| [src/settings.rs](../../src/settings.rs) | 偏好、最近仓库和更改列表的读写，以及[设置面板](../../src/settings/panel.rs) |
| [src/shortcuts.rs](../../src/shortcuts.rs) | 键盘操作、快捷键绑定和原生菜单 |
| [src/ui.rs](../../src/ui.rs) | 通用控件、表单、主题和图标 |
| `resources/` | 应用图标、字体、文件图标映射和第三方许可 |

## 状态归属

```mermaid
flowchart LR
    Window["GPUI 窗口"] --> Workspace["Workspace"]
    Workspace --> Projects["Projects 窗口列表"]
    Projects --> Workbench["每棵工作树一个 Workbench"]
    Workbench --> Session["Arc&lt;WorktreeSession&gt;"]
    Workbench --> Views["历史、差异和编辑器实体"]
    Session --> Git["SystemGit"]
    Git --> Disk["HEAD、索引、工作区和操作目录"]
    Disk --> Notify["文件系统事件"]
    Notify --> Workbench
```

每个项目窗口只显示一棵工作树。`Projects` 按 Git 返回的工作树根目录查找窗口，重复打开时激活原窗口。独立差异窗口不参与项目切换。[菜单](../../src/workspace/switcher.rs)使用窗口列表中的路径和分支信息。GPUI 根据渲染时访问的实体决定回调所在窗口，菜单直接读取其他窗口的 `Workbench` 会改变回调归属。每个 `Workbench` 拥有自己的历史范围、选中项、提交说明、待提交行、标签和写入状态。关联工作树保留独立索引和操作目录，共用同一 Git 公共目录的应用内写锁。

终端首次打开时从工作树根目录启动 Shell。每个标签有独立的 PTY 读写线程和 GPUI 实体，面板换位或隐藏只改变视图。关闭会话时释放对应实体，通知读写线程结束。终端输入、输出和进程状态不写入偏好文件。用户在终端运行的命令与其他外部 Git 进程一样，由工作树监听触发刷新。

同步 Git 工作在 GPUI 后台执行器中运行。主线程通过弱实体句柄接收结果。写入开始和结束时切换请求代次。历史首批查询和翻页串行，筛选变化时用最新参数重新开始。提交详情还要匹配历史 ID 与提交 ID。独立窗口和标签页使用同一差异实体。独立窗口发起写入前先激活来源工作树。编辑器保存期间停止接收编辑，写入或关闭操作用实体 ID 定位目标。

Git 状态是界面显示的依据。目录变更和窗口重新激活都会触发刷新。写入出错也要重新读取状态，因为 Git 可能已进入冲突、更新引用或完成提交。显式提交后再推送时，只有发起仓库仍处于活动状态才打开推送预览。

偏好、近期仓库、书签、更改列表和最近提交说明写入 `~/Library/Application Support/com.yangsonhung.bushlark/settings.json`。旧网页存储不自动导入。用户主动搁置的补丁位于当前工作树 Git 目录的 `bushlark-shelves/`。

[主题模块](../../src/ui/theme.rs)为亮色和暗色分别定义一套配色，[外观面板](../../src/settings/panel/colors.rs)分别维护两种模式的主题色、背景色、文字色、新增色和删除色。每种颜色可单独覆盖和重置。根据背景亮度生成表面色、按钮前景和焦点色。编辑器还要计算新增或删除行与行内高亮叠加后的对比度。设置草稿只存在于内存。主题、字体和语言可以跨窗口预览，提交方式和其他行为选项在点击“应用”后生效。其他窗口更新最近仓库、快捷选项或更改列表时，保存操作只写入已确认的设置。

## Git 工作流

- **提交图。** `git log` 固定起点，按 NUL 分隔字段，普通历史每批读取 200 条，按需续读到结束。图布局保留尚未遇到的父节点所在列。筛选结果在后台确定可见提交集合，避免把线段连接到已过滤的父节点。按路径查询时，详情另取真实父提交。根提交与空树比较，合并提交使用第一父提交。
- **暂存与部分提交。** `git status --porcelain=v2 -z` 区分索引和工作区。选取行或区块时保存来源和对应补丁。提交前比对真实状态、计划和树对象，按勾选项生成临时索引。未选中的工作区内容和已暂存内容分别保留。提交成功后若同步真实索引失败，返回 `commit_needs_review`，停止后续推送。
- **历史重写。** 线性计划固定完整的提交列表，Git 生成的待办序列必须匹配原列表。变基命令和改写说明分开传递。继续、跳过、中止和重置在锁内重查操作状态。文件内容、索引或计划改变时拒绝过期确认。按文件拆分在临时索引里核对文件树，重建提交后用原对象 ID 约束引用更新。从提交中移除文件则由 Git 变基重放后续提交。
- **远程与工作树。** 分支推送固定源对象 ID、目标、远程地址及本地已知目标版本。强制推送使用显式租约，保护 `main` 和 `master`。推送预览按原始提交对象加载文件。拉取先获取再集成。批量快进按上游去重，多仓库获取按公共目录去重。移除关联工作树前检查未跟踪、忽略文件、未结束的 Git 操作与搁置记录。

完整范围和测试约束见[客户端验收](../features/2026-11-30-MacOSClient/overview.md)及[核心实现](../features/2026-11-30-MacOSClient/backend-implementation.md)。

## 构建与分发

`cargo build --locked --release` 生成应用二进制。仅在调试验收时启用 `driver`，使用 GPUI Kit 进程内输入和 Metal 截图，分发包不启用该特性。

`cargo xtask verify-native` 编译启用 `driver` 的调试版，在临时仓库执行[原生回归](../../xtask/src/native.rs)，用 Git 和磁盘内容核对界面操作。

`cargo xtask package-macos` 使用[打包模块](../../xtask/src/package.rs)组装 `target/macos/Bushlark.app`，生成 Info.plist，检查架构、临时签名和启动首帧，再生成 DMG、校验和与本地 cask。[许可证模块](../../xtask/src/notices.rs)从应用包出发遍历 Apple 芯片 macOS 目标的运行时依赖，排除工具、构建依赖和过程宏，按锁文件校验适用 MPL 的注册表源码归档。缺失的许可文件通过[版本映射](../../resources/licenses/rust-license-overrides.json)定位。详见[安装包说明](../../README.zh-CN.md#构建安装包)。
