# Bushlark 技术架构

首个原型采用 **Tauri 2、React 19、Rust 核心和系统 Git**，在 Apple Silicon macOS 上交付可从 Finder 打开的 `.app`。单窗口打开一个本地工作树，验证大仓库提交图首屏、单区块暂存和交互式 rebase 冲突恢复。 [可行性分析](../ANALYSIS.md)

## 桌面框架

Tauri 2 在 macOS 上使用系统 WKWebView，Vite 构建的静态资源随 `.app` 分发。React 通过 Tauri 命令从 Rust 批量读取图数据和工作树状态。提交图首屏分别测量 Git 读取、Rust 布局和 IPC 到界面绘制的耗时。 [Tauri 进程模型](https://v2.tauri.app/concept/process-model/) [Tauri 命令](https://v2.tauri.app/develop/calling-rust/#returning-data)

GPUI 提供 Rust 界面、GPU 绘制和 `uniform_list` 定高虚拟列表，能直接使用核心的图数据。GPUI 仍处于 1.0 前，采用时需要考虑 API 升级和 diff 编辑的实现成本。若 Tauri 在批量传输和虚拟列表生效后仍因 IPC 或绘制超时，用同一份 Rust 图数据做 GPUI 对照。 [GPUI README](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md) [GPUI `uniform_list`](https://docs.rs/gpui/latest/gpui/fn.uniform_list.html)

## 工具链与依赖版本

以下为首个原型拟锁定的版本，依据 2026 年 11 月 29 日核对的发布记录和主要依赖约束。

| 技术 | 拟用版本 | 用途 |
| --- | --- | --- |
| Rust 工具链 | `1.100.1` stable | 编译 Rust 核心和桌面应用。 [Rust 发布公告](https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/) |
| Tauri | `tauri`、`@tauri-apps/api`、`@tauri-apps/cli` 均为 `2.13.0`，`tauri-build` 为 `2.8.0` | 桌面壳、Rust 命令桥接和 `.app` 打包。 [Tauri 发布记录](https://github.com/tauri-apps/tauri/releases/tag/tauri-v2.13.0) |
| React | `react` 和 `react-dom` 均为 `19.3.1` | 在 WKWebView 中渲染界面。 [React 包](https://registry.npmjs.org/react/19.3.1) |
| TypeScript | `7.0.2` | 前端和 Tauri 命令数据类型。 [Vite React 官方模板](https://github.com/vitejs/vite/blob/v8.4.0/packages/create-vite/template-react-ts/package.json) |
| Vite | `8.4.0`，`@vitejs/plugin-react` 为 `6.3.0` | 构建 React 前端静态资源。 [Vite 包](https://registry.npmjs.org/vite/8.4.0) |
| Vitest | `5.1.2` | 测试前端逻辑。 [Vitest 包](https://registry.npmjs.org/vitest/5.1.2) |
| Node.js 和 pnpm | Node.js `24.22.3` LTS，pnpm `12.23.0` | 管理前端依赖并运行构建和测试。 [Node.js 发布公告](https://nodejs.org/en/blog/release/v24.22.3) [pnpm 包](https://registry.npmjs.org/pnpm/12.23.0) |
| shadcn/ui | `shadcn` CLI `4.23.1`，Radix 预设使用 `radix-ui` `1.8.1`，`react-resizable-panels` `4.27.0` | 生成基础 UI 组件和可拖动分栏。组件源文件随项目维护。 [shadcn CLI](https://registry.npmjs.org/shadcn/4.23.1) [Radix 包](https://registry.npmjs.org/radix-ui/1.8.1) [分栏组件](https://registry.npmjs.org/react-resizable-panels/4.27.0) |
| Tailwind CSS | `tailwindcss` 和 `@tailwindcss/vite` 均为 `4.3.5` | 定义界面样式。 [Tailwind CSS 包](https://registry.npmjs.org/tailwindcss/4.3.5) |

本机验收环境为 macOS `26.6.2`（`arm64`），`/usr/bin/git` 为 Apple Git `2.50.1`（Apple Git-155）。WKWebView 随系统提供，Tailwind CSS 4 要求 Safari 16.4 对应的 WebKit 或更新版本。 [Tailwind CSS 兼容性](https://tailwindcss.com/docs/compatibility)

核对时，本机 Rust 和 Cargo 为 `1.94.1`、Node.js 为 `24.22.2`、pnpm 为 `10.33.2`。表中的工具链版本用于原型工程。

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
| `src/` | React 渲染提交图、文件变更、区块 diff 和 rebase 控件。维护视口、选中文件和选中区块等界面状态。 |
| `src-tauri/` | 打开目录、接收异步 `invoke` 命令、运行后台任务并返回结构化结果。 |
| `crates/bushlark-core` | 确定工作树根目录，构造 Git 参数、解析输出、计算提交图布局、校验暂存补丁并读取 rebase 状态。 |
| 系统 Git | 维护 `HEAD`、暂存区、工作区文件和当前 worktree 的 rebase 状态。 |

Rust 通过 `git rev-parse --show-toplevel` 确定工作树根目录，后续用 `git -C` 执行命令。写入绑定操作发起时的工作树，同一工作树内的应用写操作串行执行。操作结束后从 Git 重读状态，界面采用当前工作树的最新结果。 [Git `rev-parse`](https://git-scm.com/docs/git-rev-parse)

## 桌面界面

窗口采用紧凑的可拖动双栏布局。左栏显示提交图和提交摘要，右栏显示文件变更以及已暂存、未暂存的 diff。rebase 进行中时，顶部显示冲突状态及**继续 rebase**和**中止 rebase**入口。

按钮、右键菜单、提示、确认框和分栏使用 shadcn/ui。React 用 Rust 返回的提交 ID、父提交 ID 和线段位置渲染提交图，以只读文本呈现可暂存区块。需要双栏文本 diff 时评估 CodeMirror 6。应用名称、图标和界面独立设计。 [shadcn/ui 的 Vite 集成](https://ui.shadcn.com/docs/installation/vite) [可拖动分栏](https://ui.shadcn.com/docs/components/radix/resizable) [CodeMirror Merge](https://codemirror.net/docs/ref/#merge)

## Git 工作流

### 提交图

打开工作树时固定 `HEAD` 的完整提交 ID，用一个后台 `git log --topo-order` 进程读取可达历史，最多 1,000 条。Rust 以 NUL 分隔解析提交 ID、父提交 ID 和摘要。读满 200 条或遇到 EOF 时返回首批，滚动接近末尾时接读下一批。 [Git `log`](https://git-scm.com/docs/git-log)

Rust 在批次间保留尚未显示的父提交所在列。React 只挂载视口及上下各至多 20 行。图加载独立于文件状态扫描。切换工作树或 `HEAD` 变化时，关闭旧读取并重新计算图。

### 区块暂存

`git status --porcelain=v2 -z` 提供文件状态。已暂存 diff 比较 `HEAD` 与暂存区，未暂存 diff 比较暂存区与工作区。原型支持两侧文件模式一致的已跟踪普通文本文件，以单个 `@@` 区块为单位暂存。 [Git `status`](https://git-scm.com/docs/git-status#_porcelain_format_version_2)

点击**暂存区块**后，Rust 重读该文件的未暂存 diff。内容变化时刷新视图并等待重新选择。内容一致时，从原始补丁保留文件头和所选区块的字节，用 `git apply --cached --check --whitespace=nowarn -` 校验，再用 `git apply --cached --whitespace=nowarn -` 更新暂存区。两条命令都从标准输入读取同一补丁。命令失败时显示 Git 错误。操作后刷新两侧 diff。 [Git `apply`](https://git-scm.com/docs/git-apply)

### 交互式 rebase 恢复

原型从终端发起 `git rebase --interactive`。打开或刷新工作树时，Rust 用 `git rev-parse --path-format=absolute --git-path rebase-merge` 定位该工作树的 merge backend rebase 目录。目录存在时，用 Git 状态中的 `u` 条目识别冲突。普通工作树和 linked worktree 都从 Git 的磁盘状态恢复入口。 [Git `worktree`](https://git-scm.com/docs/git-worktree#_details) [Git rebase 状态路径](https://github.com/git/git/blob/v2.50.1/builtin/rebase.c)

用户可在外部编辑器解决冲突，再用终端暂存解决结果。刷新后点击**继续 rebase**，Rust 使用 `GIT_EDITOR=/usr/bin/true` 执行 `git rebase --continue`，沿用 Git 准备的提交说明。确认**中止 rebase**后执行 `git rebase --abort`。命令结束后重读 `HEAD` 和工作树状态，后续冲突也由 Git 状态驱动界面。 [Git `rebase`](https://git-scm.com/docs/git-rebase)

## 构建与原型验收

用 `pnpm tauri build --bundles app` 构建本地发布版。用 `pnpm exec vitest run` 检查虚拟列表的可见范围计算和 rebase 按钮的启用条件。 [Tauri macOS 应用包](https://v2.tauri.app/distribute/macos-application-bundle/) [Vitest CLI](https://vitest.dev/guide/cli)

| 验收项 | 通过条件 |
| --- | --- |
| 大仓库提交图 | 在 `HEAD` 可达至少 10 万条提交的真实仓库，以发布版 `.app` 测五次首屏。建议中位数 ≤ 1.5 秒，单次 ≤ 2.5 秒。滚动至第 1,000 条，提交 ID 与顺序和 Git 一致，跨批次合并线连续。 |
| 区块暂存 | 在临时仓库将同一文件两个未暂存区块中的一个暂存。用 `git diff --cached` 和 `git diff` 核对原有暂存改动、所选区块和未选区块，核对操作前后的 `HEAD` 和工作区文件哈希。点击暂存区块时若 diff 已变化，确认应用刷新视图并保留原有暂存内容。 |
| Rebase 恢复 | 在两套 linked worktree 用例中制造冲突，完全退出再打开 `.app`。一套解决冲突后继续，核对后续提交也已重放。另一套中止，核对原分支、原提交和文件内容。两套结束后工作树均干净。 |

Apple Git `2.50.1` 的临时仓库检查已覆盖提交记录顺序、单区块暂存，以及 linked worktree 的 rebase 继续和中止。完整 `.app` 构建、桌面首屏耗时和重开应用后的操作流程在原型阶段验收。 [macOS 技术原型方案](PROTOTYPE-01.md)
