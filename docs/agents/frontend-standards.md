# 前端编码规范（React / TypeScript / Tauri）

修改 `src/` 下代码时遵循本规范。基础编译与静态规则以 `tsconfig.json`、`biome.json`、`package.json` 为准，此处仅约束工具配置之外的设计与可维护性规则。

## 目录与组件分层

- `src/windows/`：顶层窗口入口（`ToolbarWindow`、`PopupWindow`、`SettingsWindow`），负责组合状态、布局与窗口级事件。
- `src/components/`：纯展示与通用交互组件，通过 props 接收数据与回调，保持与业务 Store 和 Tauri `invoke` 解耦。
- `src/services/`：所有 Tauri `invoke` / `listen` / 插件 API 的唯一封装层，对外暴露强类型函数与事件订阅器。
- `src/stores/`：Zustand 状态切片，承载跨组件共享状态与动作。
- 单组件超过约 150 行或嵌套过深时，拆出子组件或自定义 hook（`src/hooks/`）。

## TypeScript 类型约束

- 保持全量精确类型：外部输入（事件 payload、配置读取、JSON 解析）先用 `unknown` 接收并通过类型守卫或校验函数收敛，不使用 `any`、`as unknown as ...` 强转或 `@ts-ignore`（确需例外时在同处写明一句话原因）。
- 用**判别联合类型**表达互斥状态机（如 `{ status: "idle" } | { status: "streaming"; requestId: string; content: string } | { status: "error"; message: string }`），替代多个互相依赖的布尔标记（`isLoading` / `isError` / `isDone`）。
- 跨端 DTO 字段采用 `camelCase`，与 Rust 侧 `#[serde(rename_all = "camelCase")]` 严格对应。

## React Hooks 与 Effect 纪律

- 能在渲染期间由现有 props / state 派生的值直接计算，不为派生数据引入冗余 `useState` + `useEffect`。
- 仅在与外部系统同步（Tauri 事件监听、键盘快捷键、DOM 焦点、定时器）时使用 `useEffect`，且每个监听或定时器必须在清理函数中释放（调用 `unlisten()` / `clearTimeout()`），防止预热窗口反复显隐造成监听泄漏。
- 如实声明 `useEffect` 的全部依赖；需要稳定引用时用 `useCallback` / `useRef` 明确语义，不通过注释绕过依赖检查。

## Tauri 多窗口与流式状态

- `toolbar`、`popup`、`settings` 是**各自独立的 WebView 运行时**，Zustand 内存状态不会跨窗口自动同步；跨窗口共享配置以 Rust / `tauri-plugin-store` 为单一真相，通过 Tauri Event 通知各窗口刷新。
- 订阅 AI 流式事件（`pluck:stream-chunk` / `done` / `error`）时，必须按当前 `requestId` 过滤，忽略已取消或过期请求的分片，防止快速连续划词时内容串台。
- 读取 Zustand 状态使用细粒度选择器（`useStore((s) => s.field)`），避免订阅整个 store 导致流式输出逐字到达时整棵组件树高频重渲染。

## 样式与交互边界

- 使用 Tailwind CSS 工具类表达布局与视觉，避免散落内联 `style` 和全局冲突 CSS。
- 透明悬浮窗（`toolbar` / `popup`）保持根容器背景透明，并为阴影预留内边距，防止窗口边界裁切投影。
- 每个异步调用与流式请求都需显式处理加载态、空态、错误提示与取消/重试路径，不静默吞掉 `catch`。
