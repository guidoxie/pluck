## Coding standards

### Architecture & module boundaries

- 涉及窗口模型、目录归属、事件协议或 macOS 系统能力时，先阅读 `docs/architecture.md` 并遵循其分层。
- **薄跨端边界**：外部网络请求、AI Provider 调用、本地 CLI 进程与 macOS 系统 API 全部收口在 `src-tauri/`；前端（`src/`）只负责界面展示、交互状态与触发调用。
- **单一契约定义**：前端对 Tauri `invoke` / `listen` 的调用统一封装在 `src/services/`，不在组件或 Store 中散落原始命令名与事件字符串；跨端事件名与 payload 字段修改时同步更新两侧类型。
- **模块克制与可测性**：单文件保持单一职责，超过约 300 行或承担多种职责时拆分为子模块；将纯逻辑（模板渲染、流式解析、坐标钳制、黑名单匹配等）与框架/系统 I/O 分离，使核心逻辑可直接单元测试；新增依赖（npm 包或 Cargo crate）前确认现有依赖与标准库无法满足。

### Language-specific standards

- **修改前端代码（`src/`）前**：阅读 `docs/agents/frontend-standards.md`。
- **修改 Rust / Tauri 代码（`src-tauri/`）前**：阅读 `docs/agents/rust-standards.md`。

### Verification gate

提交最终改动前，在仓库根目录跑通对应检查，不留调试输出（`console.log` / `dbg!`）、未使用代码或无说明的警告抑制：

- 仅改 `src/`：`bun run check:web`（Biome 格式与 Lint + `tsc` 类型检查 + Vite 构建）。
- 仅改 `src-tauri/`：`bun run check:rust`（`cargo fmt --check` + `cargo clippy -D warnings` + `cargo test`）。
- 跨端改动或最终交付：`bun run check`（前后端全量检查）；自动格式化与安全修复用 `bun run lint:fix`。

## Agent skills

### Issue tracker

本仓库使用 GitHub Issues（通过 `gh` CLI 操作）管理 Issue 和需求规格。详见 `docs/agents/issue-tracker.md`。

### Triage labels

使用默认的 5 个标准分诊标签（`needs-triage`、`needs-info`、`ready-for-agent`、`ready-for-human`、`wontfix`）。详见 `docs/agents/triage-labels.md`。

### Domain docs

采用单上下文（single-context）布局（根目录 `GLOSSARY.md` 与 `docs/adr/`）。详见 `docs/agents/domain.md`。
