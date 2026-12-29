# Bushlark

Bushlark 是受 Rebased 启发的独立 macOS Git 客户端。Rust 核心负责提交图、区块暂存和交互式 rebase 恢复。 [上游参考 Rebased 1.1.24](https://github.com/DetachHead/rebased/releases/tag/1.1.24)

## 开发入口

- 修改依赖或模块边界时，查阅技术架构。评估桌面框架或 Git 后端时，查阅选型分析。 [技术架构](docs/architecture/ARCHITECTURE.md) [技术选型分析](docs/architecture/ANALYSIS.md)
- 原生界面按 [Rust 模块职责](docs/architecture/ARCHITECTURE.md#原生界面模块)组织。Git 命令和仓库状态校验放在 `bushlark-core`。界面在后台任务中调用核心，按发起操作的工作树接收结果。
- 调整 `src/` 目录或导入后，运行 `cargo test --locked --workspace --release` 和 `cargo build --locked --release`。交互验证见[原生窗口回归](README.zh-CN.md#验证)。
- 实现 Git 写操作时，区分 `HEAD`、暂存区和工作区。以 Git 返回的仓库状态驱动界面，用临时仓库验证所改动的操作，覆盖区块暂存对未选改动的保留，以及 rebase 冲突后的继续与中止。
- 为独立产品设计名称、图标和界面。转写上游源码或采用其资产时，按具体文件核对许可，保留适用的版权和 NOTICE。
- 新建、移动或更新 `docs/` 下的文档时，按目录说明选择位置并维护引用。 [文档维护规则](docs/AGENTS.md)
