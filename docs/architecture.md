# Pluck — macOS 划词工具基础架构方案

> Bundle Identifier：`com.code2mato.pluck`
>
> 目标平台：macOS（Apple Silicon `arm64`），超轻量、常驻菜单栏的 AI 划词与摘录工具。
>
> 前六节描述初始骨架与目标架构。当前实现范围见[第 7 节](#7-分阶段实现路线)，启动步骤见 [README](../README.md)。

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
  2. 读取选区（直接读取 → 按范围读取 → 按需启用辅助功能树并重试 → 备份、复制、校验与还原）
  3. 读取鼠标当前坐标（完成多屏与 Retina 缩放比换算及屏幕边界防溢出钳制）
  4. 定位并显示预热好的 toolbar（M1 先直接显示 popup）
  5. 向 popup 发送 pluck:selection，包含 { text, sourceApp, actionId, requiresConfirmation }
       │
       ▼
[React 前端层]
  6. 清空旧内容。requiresConfirmation 必须为布尔值，为 true 时先展示本地预览，等待用户确认
  7. 调用 start_ai_stream({ requestId, text, confirmed })，由 Rust 复核当前选区与确认状态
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
        │   ├── popup.rs          #   结果卡片在全屏桌面上的可见性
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
2. **剪贴板无损兜底**：模拟 `Cmd+C` 前按项备份每种格式的数据与 `changeCount`。在主线程访问 AppKit，等待复制与焦点检查在后台完成。临时缺失的格式在所有者不变时重试一次。仅对自动生成、临时内容、浏览器智能粘贴这三种标记允许无载荷，保留标记本身。受保护或无法备份的内容阻止模拟复制，检测到并发更新时不覆盖新内容。
3. **全屏覆盖与键盘焦点**：置顶层级只控制同一桌面内的顺序。预热时仅为结果卡片配置 `CanJoinAllSpaces` 和 `FullScreenAuxiliary`，macOS 13 及以上再加 `CanJoinAllApplications`，允许它出现在其他应用的全屏桌面。卡片显示时仍获取键盘焦点，支持 `Esc` 和失焦隐藏。M2 再为不激活应用的悬浮交互引入 `NSPanel`。
4. **多显示器与 Retina 坐标**：统一处理物理像素与逻辑像素（`scale_factor`）及屏幕边界钳制，防止悬浮窗在屏幕边缘被裁切。
5. **自动划词防误触（M2）**：鼠标按下到抬起需校验拖拽距离阈值（或短时双击）、排除拖拽标题栏/滚动条场景，并支持按 Bundle ID 配置应用黑名单。

---

## 7. 分阶段实现路线

### M1：快捷键划词翻译

- 采用第 1 节列出的前端依赖与三个核心插件。两个窗口 `settings` 和 `popup` 启动时隐藏。插件由 Rust 调用，两个窗口均可订阅和取消订阅事件。仅 `popup` 额外获准发起系统拖动和设置窗口位置。标题栏主键按下时由系统接管拖动。对于没有报告按键按住状态的输入，按帧合并位移，只保留最新目标。按钮和正文不参与拖动。
- **`Option+D` → 读取选区 → 在鼠标附近弹出结果卡片 → 流式翻译为简体中文**。首次保存模型服务之前，快捷键只打开设置。操作浮条和鼠标自动监听留到 M2。
- 按能力读取选区，不依赖应用标识。优先读取 `AXSelectedText`，空值或不支持时使用同一焦点元素的 `AXSelectedTextRange` 和 `AXStringForRange`。权限不足、安全输入、受保护控件或焦点切换时停止。
- 仍无文本时，检测前台应用是否提供 [Electron 辅助功能开关](https://www.electronjs.org/docs/latest/tutorial/accessibility)。仅在 `AXManualAccessibility` 明确关闭且可写时请求启用。每个运行中的应用实例成功请求一次，等待 50 毫秒后重新检查焦点并重试读取。
- 普通控件明确报告零长度选区时停止。虚拟编辑器和嵌入式终端可能使用隐藏输入框，此时允许走第 6 节的剪贴板兜底。仅接受本次复制的新内容，依据非空选区的 UTF-16 长度、终端特征或编辑器的 `vscode-editor-data` 判断。明确为空选区时拒绝，缺少依据、数据冲突、多项或可能自动复制整行时仅在本地预览。确认后才能请求模型。
- `commands/ai.rs` 提供命令入口，`streams.rs` 管理请求及取消，`ai/` 实现 Claude CLI 与 OpenAI 兼容接口。密钥与服务地址[一起保存在钥匙串中](adr/0001-bind-key-to-service.md)。选区和译文不写入 Pluck 的配置或历史。
- 卡片订阅完成后调用 `popup_ready`，Rust 才向 `popup` 定向发送第 3、4 节的事件。读取失败使用 `pluck:selection-error` 携带 `{ message }`，隐藏后发送 `pluck:popup-hidden` 清理界面。新选区与重试会替换前一次请求。停止保留已有译文，关闭或未钉住时失焦会取消请求并清空卡片。

### M2：完整划词体验

- 引入 `tauri-nspanel`，完善不抢焦点与全屏应用上方悬浮体验
- 实现全局鼠标划词监听（拖拽/双击触发 + 防误触 + 应用黑名单）
- 拆出 `toolbar` 迷你浮条，支持多个自定义 Prompt 动作（翻译 / 解释 / 润色 / 总结）并可分别绑定不同 Provider
- 完善辅助功能权限检测与引导页面

### M3：个人知识沉淀与扩展

- 引入 SQLite（`tauri-plugin-sql`）保存划词历史与生词本，支持搜索与导出 Markdown / Anki
- 支持开机自启、自定义快捷键
- 按需扩展：截图 OCR（`xcap` + 多模态模型）、TTS 朗读
