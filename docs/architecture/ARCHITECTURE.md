# Bushlark 技术架构

Bushlark 采用 **Tauri 2、React 19、Rust 核心和系统 Git**，在 Apple Silicon Mac 上以 `.app` 分发。应用从工作树读取提交图与文件变更，并通过 Git 执行区块暂存和交互式 rebase 恢复。 [技术选型分析](ANALYSIS.md)

## 桌面框架

Tauri 2 在 macOS 上使用系统 WKWebView，Vite 构建的静态资源随 `.app` 分发。React 通过 Tauri 命令从 Rust 批量读取图数据和工作树状态。提交图首屏分别测量 Git 读取、Rust 布局和 IPC 到界面绘制的耗时。 [Tauri 进程模型](https://v2.tauri.app/concept/process-model/) [Tauri 命令](https://v2.tauri.app/develop/calling-rust/#returning-data)

GPUI 提供 Rust 界面、GPU 绘制和 `uniform_list` 定高虚拟列表，能直接使用核心的图数据。评估时固定依赖版本，验证文本选择、diff 编辑和三方冲突交互。若 Tauri 在批量传输和虚拟列表生效后仍因 IPC 或绘制超时，用同一份 Rust 图数据做 GPUI 对照。 [GPUI README](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md) [GPUI `uniform_list`](https://docs.rs/gpui/latest/gpui/fn.uniform_list.html)

## 工具链与依赖版本

工具链与依赖版本以配置、清单和锁文件为准。

| 技术 | 版本 | 用途 |
| --- | --- | --- |
| Rust 工具链 | `1.100.1` stable | 编译 Rust 核心和桌面应用。 [Rust 发布公告](https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/) |
| Tauri | `tauri`、`@tauri-apps/api`、`@tauri-apps/cli` 均为 `2.13.0`，`tauri-build` 为 `2.8.0` | 桌面壳、Rust 命令桥接和 `.app` 打包。 [Tauri 发布记录](https://github.com/tauri-apps/tauri/releases/tag/tauri-v2.13.0) |
| Tauri Dialog | `tauri-plugin-dialog` 和 `@tauri-apps/plugin-dialog` 均为 `2.8.4` | 原生目录选择。macOS 构建关闭插件默认 GTK 功能，以解决 Cargo 的 GTK 依赖冲突。 |
| React | `react` 和 `react-dom` 均为 `19.3.1` | 在 WKWebView 中渲染界面。 [React 包](https://registry.npmjs.org/react/19.3.1) |
| TypeScript | `7.0.2` | 前端和 Tauri 命令数据类型。 [Vite React 官方模板](https://github.com/vitejs/vite/blob/v8.4.0/packages/create-vite/template-react-ts/package.json) |
| Vite | `8.4.0`，`@vitejs/plugin-react` 为 `6.3.0` | 构建 React 前端静态资源。 [Vite 包](https://registry.npmjs.org/vite/8.4.0) |
| Vitest | `5.1.2` | 测试前端逻辑。 [Vitest 包](https://registry.npmjs.org/vitest/5.1.2) |
| Node.js 和 pnpm | Node.js `24.22.3` LTS，pnpm `12.23.0` | 管理前端依赖并运行构建和测试。 [Node.js 发布公告](https://nodejs.org/en/blog/release/v24.22.3) [pnpm 包](https://registry.npmjs.org/pnpm/12.23.0) |
| 界面组件 | `radix-ui` `1.8.1`，`react-resizable-panels` `4.27.0` | 确认对话框与可拖动分栏。样式由项目内的界面组件维护。 [Radix 包](https://registry.npmjs.org/radix-ui/1.8.1) [分栏组件](https://registry.npmjs.org/react-resizable-panels/4.27.0) |
| CodeMirror 6 | `@codemirror/merge` `6.13.0`、`@codemirror/state` `6.7.6`、`@codemirror/view` `6.44.2` | 在 diff 标签页显示左右并排或单列的只读比较。 [CodeMirror Merge](https://codemirror.net/docs/ref/#merge) |
| CodeMirror 语言支持 | `@codemirror/language` `6.13.1`、`@codemirror/language-data` `6.5.2` | 按文件名匹配语言，按需加载本地解析器。语法颜色由当前 CodeMirror 主题提供。 [CodeMirror 语言目录](https://github.com/codemirror/language-data) |
| CodeMirror 主题 | `@uiw/codemirror-themes-all` `4.25.12`、`@lezer/highlight` `1.2.5` | 文本 Diff 可单独选择 45 款 UIW 主题。跟随界面时，配套的 UIW 主题沿用现有定义，其余配色从界面颜色变量生成。Lezer 标签用于设置语法颜色。 [UIW 主题集](https://github.com/uiwjs/react-codemirror) [Lezer 高亮](https://github.com/lezer-parser/highlight) |
| 文件图标 | `@vscode-icons/vscode-icons-api` `1.0.4` | 提交文件树与工作区变更列表共用文件名映射和本地图标。 [vscode-icons API](https://github.com/vscode-icons/vscode-icons-api) |
| 字体 | Inter `3.019` 与 JetBrains Mono `2.304` | 英文界面与代码的内置字体。设置中心为各区域保存字体偏好。 [Inter 许可证](../../src-tauri/licenses/inter.txt) [JetBrains Mono 许可证](../../src-tauri/licenses/jetbrains-mono.txt) |
| Tailwind CSS | `tailwindcss` 和 `@tailwindcss/vite` 均为 `4.3.5` | 定义界面样式。 [Tailwind CSS 包](https://registry.npmjs.org/tailwindcss/4.3.5) |

本机验收环境为 macOS `26.6.2`（`arm64`），`/usr/bin/git` 为 Apple Git `2.50.1`（Apple Git-155）。WKWebView 随系统提供，Tailwind CSS 4 要求 Safari 16.4 对应的 WebKit 或更新版本。 [Tailwind CSS 兼容性](https://tailwindcss.com/docs/compatibility)

工程使用 `rust-toolchain.toml`、`.nvmrc` 和 `package.json` 指定 Rust、Node.js 和 pnpm 版本。

## 模块与数据流

```mermaid
flowchart LR
    ui["React 19 / WKWebView"] -->|"invoke"| shell["Tauri 2"]
    shell --> core["Rust 核心"]
    core -->|"git -C"| git["系统 Git"]
    git --> tree["当前工作树"]
```

| 模块 | 职责 |
| --- | --- |
| `src/` | React 渲染提交图、提交详情、工作树变更、diff 标签页和 rebase 控件。维护历史范围、视口和文件选择。 |
| `src-tauri/` | 打开目录、接收异步 `invoke` 命令、运行后台任务并返回结构化结果。 |
| `crates/bushlark-core` | 确定工作树根目录，构造 Git 参数、解析输出、计算提交图布局、校验暂存补丁并读取 rebase 状态。 |
| 系统 Git | 维护 `HEAD`、暂存区、工作区文件和当前 worktree 的 rebase 状态。 |

Rust 通过 `git rev-parse --show-toplevel` 确定工作树根目录，后续用 `git -C` 执行命令。写入绑定操作发起时的工作树，同一工作树内的应用写操作串行执行。操作结束后从 Git 重读状态，界面采用当前工作树的最新结果。 [Git `rev-parse`](https://git-scm.com/docs/git-rev-parse)

## 前端分层

`src/` 使用 Feature-Sliced Design（FSD）。依赖从 `app`、`pages`、`widgets`、`features`、`entities` 向下到 `shared`，上层可引用任意下层。

| 层 | 职责 |
| --- | --- |
| `app` | React 入口、应用窗口状态、主题上下文和全局样式。 |
| `pages` | 仓库启动页和工作台页面装配。 |
| `widgets/workbench` | 工作台分栏、标签页、文件选择和跨能力协调。 |
| `features` | 设置中心，以及 `workbench` 下的 `history`、`worktree` 和 `diff` 能力。 |
| `entities` | 工作树会话、最近仓库、提交选择和文件行等可跨能力使用的模型与显示组件。 |
| `shared` | 类型化 Tauri 请求、主题偏好、应用配置和基础按钮。 |

前端内部使用 `@/` 导入，同层不同切片互相独立。跨切片使用 `index.ts`，工作台能力各自提供入口。CodeMirror 仅在文本 diff 打开后加载。用 `pnpm check:boundaries` 检查顶层目录、TypeScript 模块的导入方向和切片入口。 [前端协作规则](../../src/AGENTS.md)

## 桌面界面

启动页从本地记录加载最近仓库，也可调用系统 Git 新建或克隆仓库。工作台左侧可在分支树与变更之间切换，中央默认打开提交记录，右侧显示所选提交的文件树与详情。双击文件或按 Enter 在中央打开 diff。rebase 进行中时，顶部显示冲突状态和恢复入口。 [Rebased 布局迭代](../features/2026-11-30-MacOSClient/overview.md#rebased-布局迭代)

按钮使用项目内的样式组件，确认框使用 Radix UI，分栏使用 `react-resizable-panels`。React 用 Rust 返回的提交 ID、父提交 ID 和线段位置渲染提交图。文本 diff 默认使用 CodeMirror 的左右并排视图，也可切成单列。区块暂存使用 Rust 为 Git 补丁生成的区块标识。应用名称、图标和界面独立设计。 [CodeMirror Merge](https://codemirror.net/docs/ref/#merge)

设置中心由应用根组件挂载，启动页和工作台共用一个入口。根组件用设置草稿预览主题、语言和各区域字体，应用时一起保存。CSS 变量控制工作区配色与字体，Tauri 同步原生窗口的明暗外观，CodeMirror 通过 `Compartment` 应用编辑器主题。 [Tauri 窗口主题](https://v2.tauri.app/reference/javascript/api/namespacewindow/#settheme)

Diff 默认打开在工作台标签页。独立 Diff 窗口由 Tauri 按需创建并复用，使用与标签页相同的查看器。工作台保有当前工作树会话及比较数据，独立窗口通过定向事件接收比较内容，并将视图切换、移动和区块暂存操作交回工作台。

## Git 工作流

### 提交图

打开工作树时固定 `HEAD` 的完整提交 ID。用户也可选择本地分支、远程跟踪分支或标签作为只读历史范围。每个范围用一个后台 `git log --topo-order` 进程读取可达历史，最多 1,000 条。Rust 以 NUL 分隔解析提交 ID、父提交 ID、摘要、作者和提交时间。读满 200 条或遇到 EOF 时返回首批，滚动接近末尾时接读下一批。 [Git `log`](https://git-scm.com/docs/git-log)

Rust 在批次间保留尚未显示的父提交所在列。React 只挂载视口及上下各至多 20 行。图加载独立于文件状态扫描和提交详情。提交详情与历史 diff 绑定到当前历史会话，使用第一父提交作为比较基准，根提交与空树比较。 [只读接口](../features/2026-11-30-MacOSClient/backend-implementation.md#布局迭代的只读接口)

### 区块暂存

`git status --porcelain=v2 -z` 提供文件状态。已暂存 diff 比较 `HEAD` 与暂存区，未暂存 diff 比较暂存区与工作区。对两侧文件模式一致的已跟踪普通文本文件，可按单个 `@@` 区块暂存。 [Git `status`](https://git-scm.com/docs/git-status#_porcelain_format_version_2)

点击**暂存区块**后，Rust 重读该文件的未暂存 diff。内容变化时刷新视图并等待重新选择。内容一致时，从原始补丁保留文件头和所选区块的字节，用 `git apply --cached --check --whitespace=nowarn -` 校验，再用 `git apply --cached --whitespace=nowarn -` 更新暂存区。两条命令都从标准输入读取同一补丁。命令失败时显示 Git 错误。操作后刷新两侧 diff。 [Git `apply`](https://git-scm.com/docs/git-apply)

### 交互式 rebase 恢复

交互式 rebase 由用户在终端发起。打开或刷新工作树时，Rust 用 `git rev-parse --path-format=absolute --git-path rebase-merge` 定位该工作树的 merge backend rebase 目录。目录存在时，用 Git 状态中的 `u` 条目识别冲突。普通工作树和 linked worktree 都从 Git 的磁盘状态恢复入口。 [Git `worktree`](https://git-scm.com/docs/git-worktree#_details) [Git rebase 状态路径](https://github.com/git/git/blob/v2.50.1/builtin/rebase.c)

用户可在外部编辑器解决冲突，再用终端暂存解决结果。刷新后点击**继续 rebase**，Rust 使用 `GIT_EDITOR=/usr/bin/true` 执行 `git rebase --continue`，沿用 Git 准备的提交说明。确认**中止 rebase**后执行 `git rebase --abort`。命令结束后重读 `HEAD` 和工作树状态，后续冲突也由 Git 状态驱动界面。 [Git `rebase`](https://git-scm.com/docs/git-rebase)

## 构建与验收

使用 `pnpm package:macos` 生成 macOS 验收包。打包从锁定的 Apple 芯片 Cargo 依赖图生成 Rust 第三方声明，并附上适用 MPL 的依赖源码。项目许可证、前端依赖声明、字体许可证及 Rust 声明均位于应用包的 `Contents/Resources/licenses/`。界面以发布版 `.app` 验收，Git 写入用临时仓库复验。 [构建安装包](../../README.zh-CN.md#构建安装包) [实施与验收](../features/2026-11-30-MacOSClient/overview.md#实施与验收)

Cargo 发行包省略许可文件时，按 crate 名称与锁定版本查询补充声明。objc2 系列使用对应提交的上游许可说明和 MIT 正文，`alloc-stdlib` 使用对应提交的 BSD 声明。来自 registry 的 MPL 源码使用原始归档，并按 `Cargo.lock` 核对 SHA-256。 [版本映射](../../src-tauri/licenses/rust-license-overrides.json) [objc2 源码许可](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md) [alloc-stdlib 源码许可](https://github.com/dropbox/rust-alloc-no-stdlib/blob/0a81fd6928ea3b33c8cd484aa4575d50ffb98012/LICENSE)
