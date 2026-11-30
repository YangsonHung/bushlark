# 前端协作规则

- 新增或移动前端模块时，按 FSD 层与业务切片放置。工作台能力放在 `features/workbench/<能力>`，页面装配放在 `pages`。 [前端分层](../docs/architecture/ARCHITECTURE.md#前端分层)
- 前端模块用 `@/` 导入。允许引用同一切片及下层模块。离开切片时通过目标切片的 `index.ts` 导入，工作台各能力也提供各自的入口。基础组件、配置与 Tauri 请求分别从 `shared` 中对应的目录导入。
- 界面放在 `ui`，独立 Hook 和状态放在 `model`，纯工具放在 `lib`。测试与被测模块放在同一切片。
- 调整目录或导入后，运行 `pnpm check:boundaries`、`pnpm test` 和 `pnpm build`。
