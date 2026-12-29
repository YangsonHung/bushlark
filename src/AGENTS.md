# 前端协作规则

- 原生前端沿用 FSD 分层。页面放在 `pages`，工作台装配与跨能力协调放在 `widgets/workbench`，各项能力放在 `features/workbench/<能力>`。 [前端分层](../docs/architecture/ARCHITECTURE.md#前端分层)
- 跨层使用 `crate::<层名>` 导入，每个层单独导入。允许引用同一切片和下层模块。切片通过 `mod.rs` 暴露入口，内部模块保持私有。通用控件与偏好放在 `shared`，可复用的界面模型放在 `entities`。
- Git 命令和仓库状态校验放在 `bushlark-core`。界面在后台任务中调用核心，按发起操作的工作树接收结果。
- 调整目录或导入后，运行 `node scripts/check-fsd-boundaries.mjs`、`cargo test --locked --workspace --release` 和 `cargo build --locked --release`。
