# Pluck — macOS 划词工具基础架构方案

> Bundle Identifier：`com.code2mato.pluck`
>
> 目标平台：macOS（Apple Silicon `arm64`），超轻量、常驻菜单栏的 AI 划词与摘录工具。

---

## 1. 当前已初始化基线（实机状态）

项目已通过 `bun create tauri-app` 完成骨架初始化，基线版本如下：

| 项目                  | 当前基线                                                                                  |
| :-------------------- | :---------------------------------------------------------------------------------------- |
| **包管理 / 运行脚本** | Bun (`bun run dev` / `bun run build` / `bun run tauri dev`)                               |
| **前端框架**          | React `^19.1.0` + TypeScript `~6.0.3` + Vite `^8.0.16`                                    |
| **前端开发端口**      | `http://localhost:1420`（`vite.config.ts` 已配好 `strictPort: true`）                     |
| **桌面层**            | Tauri `v2`（`tauri` `2` / `@tauri-apps/api` `^2` / `edition = "2024"` / lib `pluck_lib`） |
| **已预装插件**        | `tauri-plugin-opener`（`@tauri-apps/plugin-opener`）                                      |
| **已存在文档结构**    | `AGENTS.md`、`docs/agents/`（后续架构/ADR 可沿用 `docs/` 布局）                           |

### 接下来需按阶段补装的依赖

- **前端 UI（M1）**
  - `tailwindcss` + `@tailwindcss/vite`（适配 Vite 8，写悬浮条与卡片极快）
  - `lucide-react`（图标）
  - `react-markdown`（AI 流式 Markdown 渲染）
  - `zustand`（轻量配置与流式状态管理）
- **Tauri v2 官方插件**
  - `tauri-plugin-global-shortcut`：全局快捷键触发（M1 核心）
  - `tauri-plugin-store`：本地持久化配置（Provider、动作 Prompt、快捷键、应用黑名单）
  - `tauri-plugin-clipboard-manager`：剪贴板兜底读写
  - `tauri-plugin-autostart`：开机自启（M3）
  - `tauri-plugin-sql`：SQLite 本地存储历史与生词本（M3 可选）
- **Rust 侧依赖**
  - `tokio`（`process` / `io-util` / `sync` / `time`）+ `reqwest`（`stream` / `json`）：在 Rust 侧统一处理 HTTP SSE 与本地 CLI 子进程流式输出，彻底规避 WebView CORS
  - `tauri` 需开启 `tray-icon` 与 `macos-private-api`（透明窗 / `NSPanel` 所需）feature
  - `get-selected-text`（或自封装 macOS `AXUIElement` + `Cmd+C` 无损兜底）：读取前台 App 选中文本
  - `tauri-nspanel`（M2）：将悬浮窗转为原生 `NSPanel`，实现**不抢焦点 + 覆盖全屏应用桌面**
  - `core-graphics` / `rdev`（M2）：全局鼠标划词监听与防误触

---

## 2. 多窗口架构设计

为了做到**毫秒级弹出**，悬浮窗口采用**预创建并隐藏（Pre-warm）**策略，而不是每次划词时临时新建 WebView。

全应用由 **3 个窗口 + 1 个菜单栏托盘** 组成（前端沿用单一 Vite 入口 `src/main.tsx`，通过 `getCurrentWebviewWindow().label` 路由到对应视图）：

1. **`toolbar`（划词迷你浮条）**
   - 形态：无边框、透明背景、圆角胶囊条，放置高频动作图标（翻译 / 解释 / 总结 / 润色 / 复制）。
   - 行为：转为 `NSPanel`，弹出时**不抢当前应用焦点**；点击外部或按键自动隐藏。
2. **`popup`（AI 结果卡片）**
   - 形态：无边框透明底 + 卡片阴影，固定宽度、内容区域可滚动。
   - 行为：实时渲染流式 Markdown 输出，支持「钉住（Pin）」「停止生成」「重新生成」「复制」「收藏」；未钉住时点击外部自动隐藏。
3. **`settings`（主设置与历史窗口，可复用或替换当前默认的 `main` 窗口）**
   - 形态：标准 macOS 窗口，默认隐藏；通过菜单栏托盘打开。
   - 行为：点左上角关闭按钮时拦截 `CloseRequested`，**仅隐藏窗口，不退出应用进程**。
4. **菜单栏托盘（Tray）**
   - 启动时设置 `ActivationPolicy::Accessory` 隐藏 Dock 图标，仅常驻顶部菜单栏。
   - 菜单项：打开设置、暂停/恢复自动划词、检查辅助功能权限、退出 Pluck。

> **配置改动提醒**：
>
> - `src-tauri/tauri.conf.json`：把当前单窗口 `main` 扩展为 `settings`、`popup`、`toolbar`（后两个初始 `visible: false`、`decorations: false`、`transparent: true`、`alwaysOnTop: true`），并开启 `"app": { "macOSPrivateApi": true }`。
> - `src-tauri/capabilities/default.json`：当前只授权了 `"windows": ["main"]`，新增窗口后务必把 `settings` / `popup` / `toolbar` 和新插件权限一并加入。

---

## 3. 核心交互与数据流

```text
用户选中文本（M1: 按全局快捷键 / M2: 鼠标划词抬起）
       │
       ▼
[Rust 系统层]
  1. 校验前台 App 是否在黑名单（如密码管理器 / 游戏 / 绘图软件）
  2. 获取选中文本（优先 macOS Accessibility API；失败则备份剪贴板 → 模拟 Cmd+C → 读取 → 还原剪贴板）
  3. 读取鼠标当前坐标（完成多屏与 Retina 缩放比换算及屏幕边界防溢出钳制）
  4. 定位并显示预热好的 toolbar（M1 先直接显示 popup）
  5. 通过 Tauri Event 通知前端：emit("pluck:selection", { text, sourceApp, actionId })
       │
       ▼
[React 前端层]
  6. 接收事件，清空旧内容并进入加载态
  7. 调用 Rust Command 发起 AI 流式请求（带 requestId，支持随时取消上一次生成）
  8. 监听统一流式事件逐块渲染 Markdown
```

---

## 4. 统一 AI Provider 抽象（同时支持 HTTP API 与本地 CLI）

所有 AI 请求统一收口到 Rust 侧（`src-tauri/src/commands/ai.rs`），前端不关心底层是调远端 API 还是本机 CLI。

### 统一流式事件协议

- `pluck:stream-chunk`：`{ requestId, delta }`
- `pluck:stream-done`：`{ requestId }`
- `pluck:stream-error`：`{ requestId, message }`
- 取消机制：前端调用 `invoke("cancel_ai_stream", { requestId })` 时，HTTP 取消 Future，CLI 直接 `kill` 子进程。

### 支持两类 Provider（可按动作分别绑定）

1. **`openai-compatible`（HTTP API）**：兼容 OpenAI / DeepSeek / 豆包 / 本地 Ollama（`http://127.0.0.1:11434/v1`）等，走 Rust 侧 `reqwest` SSE 流式解析，无 CORS 问题。
2. **`cli`（本地命令行工具，免配 API Key）**：直接复用本机已登录的 `claude`、`gemini`、`codex`、`ollama` 或自定义脚本，通过 `tokio::process::Command` 拉起子进程并实时转发 `stdout`。

配置示例：

```json
{
  "providers": [
    {
      "id": "claude-cli-fast",
      "name": "Claude CLI (快速)",
      "type": "cli",
      "command": "/opt/homebrew/bin/claude",
      "args": ["-p", "--model", "haiku", "--output-format", "stream-json"],
      "inputMode": "stdin",
      "timeoutSec": 30
    },
    {
      "id": "ollama-local",
      "name": "Ollama (本地零延迟)",
      "type": "openai-compatible",
      "baseUrl": "http://127.0.0.1:11434/v1",
      "model": "qwen2.5:7b"
    }
  ],
  "actions": [
    {
      "id": "translate",
      "label": "翻译",
      "providerId": "ollama-local",
      "prompt": "将以下内容翻译为自然流畅的中文，只输出译文：\n\n{{text}}"
    },
    {
      "id": "explain",
      "label": "解释",
      "providerId": "claude-cli-fast",
      "prompt": "简明扼要地解释以下内容的核心含义：\n\n{{text}}"
    }
  ]
}
```

### 本地 CLI 模式避坑约束

1. **首字延迟（TTFT）控制**：Agent 类 CLI 冷启动可能耗时 2~5 秒，建议为高频翻译/查词动作绑定轻量模型或本地 Ollama，深度解释再走重型 CLI；CLI 调用优先加非交互/禁用工具/快速模型参数。
2. **macOS `.app` 丢失 `PATH` 问题**：从 Finder 或开机自启打开的 `.app` 不会加载 `~/.zshrc`。配置支持绝对路径，同时 Rust 启动子进程时主动合并常见路径（`/opt/homebrew/bin:/usr/local/bin:$HOME/.local/bin:$HOME/.cargo/bin`）。
3. **严禁拼接 Shell 命令**：划词内容常包含引号、换行、`$()`、反引号等特殊字符，禁止使用 `sh -c`。必须用 `Command::new(bin).args(args)` 直接传参，并优先通过 **`stdin` 管道**传入 Prompt 与选中文本。
4. **过滤终端控制符与错误输出**：子进程注入 `NO_COLOR=1`、`TERM=dumb`；仅流式转发 `stdout`（支持纯文本透传与 `stream-json` 解析），`stderr` 仅在退出码非 0 时作为错误提示展示。

---

## 5. 目录结构规划（基于当前已有骨架）

```text
pluck/
├── AGENTS.md                     # [已有] Agent 协作规范
├── docs/
│   ├── agents/                   # [已有] Agent 流程说明
│   └── architecture.md           # [本文档] 架构方案
├── package.json                  # [已有] React 19 + Vite 8 + Tauri 2
├── vite.config.ts                # [已有] 端口 1420
├── index.html                    # [已有]
├── src/
│   ├── main.tsx                  # [已有] 改造为按窗口 label 分发视图
│   ├── windows/                  # [新增]
│   │   ├── ToolbarWindow.tsx     #   划词迷你浮条 (M2)
│   │   ├── PopupWindow.tsx       #   AI 流式结果卡片 (M1)
│   │   └── SettingsWindow.tsx    #   Provider、动作与历史设置页 (M1)
│   ├── components/               # [新增] Markdown 渲染、按钮等通用 UI
│   ├── services/                 # [新增] Tauri invoke/listen 类型安全封装
│   └── stores/                   # [新增] 配置与动作状态
└── src-tauri/
    ├── Cargo.toml                # [已有] edition 2024, pluck_lib
    ├── tauri.conf.json           # [已有] identifier: com.code2mato.pluck
    ├── capabilities/default.json # [已有] 扩展多窗口与插件权限
    └── src/
        ├── main.rs               # [已有]
        ├── lib.rs                # [已有] 注册插件、托盘、预热窗口与命令
        ├── tray.rs               # [新增] 菜单栏托盘
        ├── windows.rs            # [新增] 窗口预热、多屏防越界定位、显隐控制
        ├── macos/                # [新增]
        │   ├── mod.rs
        │   ├── accessibility.rs  #   辅助功能权限检测 + 引导跳转系统设置
        │   ├── selection.rs      #   选区文本读取（AX API + 剪贴板无损兜底）
        │   ├── panel.rs          #   (M2) NSPanel 封装（不抢焦点、全屏置顶）
        │   └── monitor.rs        #   (M2) 全局鼠标划词监听与防误触过滤
        └── commands/             # [新增]
            ├── mod.rs
            ├── ai.rs             #   统一流式 AI Provider（HTTP SSE + 本地 CLI）
            └── system.rs         #   系统权限、CLI 路径检测等指令
```

---

## 6. macOS 开发核心避坑清单

1. **辅助功能权限（Accessibility）**：读取选区和全局鼠标监听都需要用户授予「系统设置 → 隐私与安全性 → 辅助功能」权限；启动时通过 `AXIsProcessTrustedWithOptions` 检测并引导授权。
2. **剪贴板无损兜底**：模拟 `Cmd+C` 前记录当前剪贴板文本与 `changeCount`，读取选区后短延迟还原原剪贴板内容，不破坏用户日常复制。
3. **不抢焦点与全屏覆盖**：普通窗口在 macOS 全屏应用上方弹出时会触发桌面切换，必须使用 `NSPanel`（`NonactivatingPanel` + `canJoinAllSpaces`）。
4. **多显示器与 Retina 坐标**：统一处理物理像素与逻辑像素（`scale_factor`）及屏幕边界钳制，防止悬浮窗在屏幕边缘被裁切。
5. **自动划词防误触（M2）**：鼠标按下到抬起需校验拖拽距离阈值（或短时双击）、排除拖拽标题栏/滚动条场景，并支持按 Bundle ID 配置应用黑名单。

---

## 7. 分阶段实现路线

### M1：最小可用闭环（直接从当前骨架开始）

- 补装前端基础依赖（Tailwind CSS、`lucide-react`、`react-markdown`、`zustand`）与核心 Tauri 插件（`global-shortcut`、`store`、`clipboard-manager`）
- 配置菜单栏托盘、隐藏 Dock 图标，并将默认窗口改为 `settings` + 新增预热隐藏的 `popup` 窗口
- 实现 Rust 侧 `macos/selection.rs`（选区读取）与 `commands/ai.rs`（先支持至少 1 个本地 CLI Provider + 1 个 OpenAI 兼容 Provider，支持流式输出与取消）
- 实现核心闭环：**全局快捷键（如 `Option + D`）→ 读取当前选中文本 → 鼠标附近弹出 `popup` → 实时流式展示结果**

### M2：完整划词体验

- 引入 `tauri-nspanel`，完善不抢焦点与全屏应用上方悬浮体验
- 实现全局鼠标划词监听（拖拽/双击触发 + 防误触 + 应用黑名单）
- 拆出 `toolbar` 迷你浮条，支持多个自定义 Prompt 动作（翻译 / 解释 / 润色 / 总结）并可分别绑定不同 Provider
- 完善辅助功能权限检测与引导页面

### M3：个人知识沉淀与扩展

- 引入 SQLite（`tauri-plugin-sql`）保存划词历史与生词本，支持搜索与导出 Markdown / Anki
- 支持开机自启、自定义快捷键
- 按需扩展：截图 OCR（`xcap` + 多模态模型）、TTS 朗读
