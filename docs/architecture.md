# Pluck — macOS 划词工具基础架构方案

> Bundle Identifier：`com.code2mato.pluck`
>
> 目标平台：macOS（Apple Silicon `arm64`），常驻菜单栏的划词工具，支持 AI 动作和本地工具动作。
>
> 当前实现到 M2。分阶段范围见[第 7 节](#7-分阶段实现路线)，启动步骤见 [README](../README.md)。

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

### 关键依赖

- **前端 UI（M1）**
  - `tailwindcss` + `@tailwindcss/vite`（适配 Vite 8，写悬浮条与卡片极快）
  - `lucide-react`（图标）
  - `react-markdown` 和 `remark-gfm`（AI 流式 Markdown 渲染，支持表格）
  - `zustand`（轻量配置与流式状态管理）
- **Tauri v2 官方插件**
  - `tauri-plugin-global-shortcut`：全局快捷键触发（M1 核心）
  - `tauri-plugin-clipboard-manager`：剪贴板兜底读写
  - `tauri-plugin-sql`：SQLite 本地存储历史与生词本（M3 可选）
- **Rust 侧依赖**
  - `serde_json` 和 `tempfile` 用于在应用数据目录中读取配置和原子替换文件
  - `tokio`（`process` / `io-util` / `sync` / `time`）+ `reqwest`（`stream` / `json`）：在 Rust 侧统一处理 HTTP SSE 与本地 CLI 子进程流式输出，彻底规避 WebView CORS
  - `tauri` 需开启 `tray-icon` 与 `macos-private-api`（透明窗 / `NSPanel` 所需）feature
  - `get-selected-text`（或自封装 macOS `AXUIElement` + `Cmd+C` 无损兜底）：读取前台 App 选中文本
  - `objc2-app-kit` 和 `block2`（M2）用于原生 `NSPanel` 及浮条可见期间的外部点击和按键处理
  - macOS 13 起通过 `SMAppService.mainAppService` 查询和更改主应用登录项，使用已有的 `objc2` 绑定。
  - `rquickjs`（M2）在独立子进程中运行用户脚本，限制引擎内存及执行时间

---

## 2. 多窗口架构设计

三个窗口均在启动时预创建并隐藏，划词时复用已完成事件订阅的窗口。

全应用由 **3 个窗口 + 1 个菜单栏托盘** 组成（前端沿用单一 Vite 入口 `src/main.tsx`，通过 `getCurrentWebviewWindow().label` 路由到对应视图）：

1. **`toolbar`（划词浮条）**
   - 形态：浮条按设置顺序展示前四个已启用的动作，按名称分配宽度，整条上限为 640 逻辑点。右侧固定显示「…」。更多菜单在省略号下方展开，先列出其余动作，底部提供「在此应用中禁用」和「更多设置…」。菜单与浮条共用透明窗口，分别测量和绘制。保持浮条位置不变，屏幕右侧空间不足时菜单左移，下方空间不足时向上展开。
   - 行为：由原生 `NSPanel` 承载，弹出时不抢当前应用焦点。面板通过始终生效的原生跟踪区域处理悬停，灰底与按钮共用前端测量的边界。按下动作按钮、「…」或菜单时由网页处理，移出按钮也不会转为拖动。只有从浮条留白按下并移动至少 4 个逻辑点时才收起菜单，由 macOS 接管拖动，松手不触发点击。合成输入未报告主键按住时，面板根据拖动和松开事件的屏幕坐标保持抓取点跟随指针。菜单开合时根据面板当前位置和上次浮条偏移定位，隐藏时清空偏移。仅在浮条可见时观察外部点击和按键以收起浮条，不用这些事件读取选区。
2. **`popup`（结果卡片）**
   - 形态：透明无边框窗口，初始尺寸 440 × 340，最小尺寸 360 × 240。拖动标题栏移动窗口，拖动边缘或四角调整大小。复用窗口时沿用上次尺寸，换到较小的屏幕时按可用区域缩小。
   - 内容：AI 结果与试运行共用 Markdown 渲染器，表格过宽时独立横向滚动。链接与图片不激活，原始 HTML 不执行。复制时保留模型返回的原文。
   - 行为：AI 动作流式显示 Markdown，本地工具动作显示文本。AI 动作回答完成后在底部显示简洁的追问输入框，支持在同一张卡片中连续追问并由 Rust 内存维护上下文（见 [ADR 0005](adr/0005-in-memory-replay-for-card-follow-up.md)）；生成期间不显示输入框仅提供停止按钮，本地工具动作与试运行不支持追问。发出追问或输入追问文字时卡片自动转为钉住；`Esc` 依次执行停止生成、退出输入聚焦、关闭卡片。选区原文默认折叠为单行可展开，每条回复下方提供简洁的复制与（末轮）重试图标按钮。未钉住时点击外部自动隐藏。后续支持收藏。
3. **`settings`（主设置窗口）**
   - 形态：标准 macOS 窗口，默认隐藏；通过菜单栏托盘打开。M2 的「动作」列表统一管理预置动作和自定义动作。「通用」集中管理划词快捷键、辅助功能授权和开机自启。
   - 行为：点左上角关闭按钮时拦截 `CloseRequested`，**仅隐藏窗口，不退出应用进程**。
4. **菜单栏托盘（Tray）**
   - 启动时设置 `ActivationPolicy::Accessory` 隐藏 Dock 图标，仅常驻顶部菜单栏。
   - 菜单项：打开设置、检查辅助功能权限、退出 Pluck。

三个窗口只获准订阅和取消订阅事件，`popup` 另有拖动和定位权限。命令入口按窗口标识检查调用方。浮条不接收模型凭据或脚本源代码。

Rust 直接管理应用数据目录下的 `settings.json`，沿用 `actions-v2` 键。只有设置窗口可读取和保存完整配置。保存设置和追加黑名单都通过同一把锁串行执行，先在同一目录写入私有临时文件，替换成功后再更新缓存。写入失败时保留上次配置并回滚对应的钥匙串变更。跨窗口通知只定向发送必要字段，避免通过 `store://change` 广播用户脚本。

---

## 3. 核心交互与数据流

### M2 划词与执行

**选中文字 → 按划词快捷键（默认 `Option+D`）→ 在浮条中选择动作 → 查看结果卡片。**

划词快捷键是调出浮条的唯一入口。仅选中文字时，Pluck 不读取选区、不显示浮条，也不会清空已钉住的结果。

1. 按下快捷键时，取消上次请求并清空旧结果，包括已钉住的结果。先检查前台应用是否在黑名单中，命中时不读取选区、不模拟复制。
2. 通过辅助功能读取选区，必要时沿用第 6 节的剪贴板兜底。明确为空时停止。读取到文字后，所有应用统一显示动作浮条，不展示原文或选区确认提示。此时不请求模型，也不运行脚本。
3. 用户点击动作后，浮条收起，结果卡片展示该动作的输出。AI 动作完成后可在卡片底部继续追问同一模型服务；要换动作，需对选区再次按划词快捷键。仍不支持模型自行调用工具或串联多个动作。

获得辅助功能权限后，无需先保存模型配置即可划词并使用本地工具。用户选择 AI 动作后才检查对应模型服务。未配置时引导用户打开设置，配置完成后需重新划词，不补发原文。

### 通用设置

- `actions-v2.shortcut` 保存组合键字符串，旧配置缺少该字段时使用 `Option+D`。`get_settings` 和 `save_settings` 另返回仅运行时使用的 `shortcutActive`。录制或恢复默认时，设置窗口调用 `set_shortcut({ shortcut })`。在配置锁内先注册新组合，仅写入快捷键字段，成功后切换回调并注销旧组合。其他页面的草稿与密钥不受影响，`save_settings` 保留磁盘上的最新快捷键。失败时释放新组合。启动时注册失败则打开「通用」提示更换或重试。
- `get_status` 返回辅助功能授权布尔值。已授权时从托盘检查权限，通过 `pluck:show-general` 定向打开设置窗口的「通用」页。
- 只有设置窗口能调用 `login_item({ enabled })`。传入 `null` 查询，布尔值立即更改系统登录项，返回 `enabled`、`disabled`、`requiresApproval`、`notFound`、`unsupported` 或 `unbundled`。授权和登录项状态在窗口重新聚焦时刷新，不随设置草稿保存或撤销。

### M2 动作管理与试运行

- 动作有两个独立属性。来源决定能否恢复或删除，执行方式决定编辑系统提示词还是脚本。预置动作和自定义动作均可编辑、复制、排序和停用。预置动作可恢复初始内容，自定义动作可删除。
- 预置 AI 动作为「翻译」「解释」「总结」「润色」，预置本地工具动作为「时间戳转换」「JSON 格式化」。
- 本地工具编辑器预填 `function transform(text) { … }` 函数框架。每次执行只接收文本并返回文本，不保留前一次的变量，遵循[本地工具隔离决策](adr/0002-isolate-local-tool-actions.md)。
- 两类动作均可在设置中手动试运行。用户输入样例并点击试运行后查看结果或错误。AI 动作的试运行按钮标明接收样例的模型服务。

### 跨窗口协议

- 浮条完成订阅后调用 `toolbar_ready({ ready: true })`，失败时先清理监听，分别等待 250 毫秒和 1 秒重试。仍失败则报告 `ready: false`。结果卡片使用 `popup_ready` 报告就绪。
- 按下快捷键时只重载初始化失败的窗口。Rust 最多等待两个窗口 5 秒，核对前台应用和划词序号后才发送事件。浮条不可用时由结果卡片提示重试，卡片也不可用时通过 `pluck:window-error` 在设置页提示。重试需重新划词，旧选区不会补发。
- `pluck:toolbar` 的载荷为 `{ selectionId, actions: [{ id, label, kind }], sourceApp, canDisableApp }`，不包含选区原文。`size_toolbar` 接收浮条尺寸、相对浮条左上角的按钮区域 `buttons: [{ x, y, width, height }]`、交互通道和可选菜单尺寸及位置，返回两者在窗口内的偏移和菜单可用高度。
- 每次布局使用独立的 `interaction` 通道。主条悬停目标变化时发送 `{ kind: "hover", index }`，索引按按钮顺序从零开始，移出为 `null`。在菜单内移动时发送相对菜单左上角的 `{ kind: "menuHover", x, y }`。前端在菜单定位、指针移动和滚动时查找指针下的可用菜单项。展开状态只表示菜单可见，指针移出「…」就取消其悬停背景。拖动开始时发送 `{ kind: "drag" }`，前端立即收起菜单，系统拖动结束后再缩小透明窗口。重新布局或隐藏时释放旧通道。
- `disable_source_app({ selectionId })` 只使用读取选区时保存的应用标识，追加到黑名单后以 `pluck:app-disabled` 通知设置窗口。
- `choose_action({ selectionId, actionId })` 校验划词序号、非空原文和动作启用状态。用户只能选择一次。关闭浮条会使本次选择失效，`pluck:toolbar-hidden` 清空界面。
- Rust 将 `pluck:selection` 定向发送给 `popup`，内容为 `{ selectionId, actionId, label, kind, text, sourceApp }`。卡片用 `start_action({ selectionId, requestId })` 执行首轮动作，用 `follow_up({ selectionId, requestId, question })` 发起追问，用 `retry_last({ selectionId, requestId })` 重试最后一轮。原文、可执行配置与已完成问答历史均由 Rust 在内存中持有；追问中途停止或报错的轮次可重试，但若改发新追问则不带入后续上下文。
- 缺少模型服务时，`pluck:provider-needed` 携带 `{ actionId }` 打开设置。默认服务缺失时值为 `null`，指定服务失效时定位到对应动作。保存配置后取消旧任务，使之前的选区失效。
- 设置窗口用 `reserve_trial` 同步登记试运行，再调用 `test_action`，通过 `cancel_test_action` 停止。停止失败后保留请求标识，可重试停止或等待原任务完成。试运行与结果卡片的请求独立取消。
- 仅 `popup` 可调用 `resize_popup`。前端按帧合并拖动，提交抓取边缘、初始尺寸与屏幕坐标位移。Rust 在主线程按窗口最小尺寸和当前屏幕工作区限制变化，一次更新位置与尺寸，保持拖动边的对侧不动。

### 本地工具执行

主进程启动同一可执行文件的 `--pluck-tool-worker` 分支，通过标准输入传入脚本和文字。子进程清空继承的环境，在初始化 Tauri 前创建全新的 QuickJS 运行时。脚本源码和输入文本分开传递，原文只作为函数参数。只接受非空白字符串，结果按纯文本显示并复制。

脚本、输入、输出的上限分别为 128 KiB、1 MiB、2 MiB。引擎内存上限 24 MiB，栈上限 512 KiB，执行限时 1 秒。部分内置操作无法即时中断，执行结束后再次检查耗时，达到时限即丢弃结果并报告超时。父进程对收发和等待另设 2 秒超时，用户取消或超时时终止并回收子进程。

---

## 4. 统一 AI Provider 抽象（同时支持 HTTP API 与本地 CLI）

所有 AI 请求统一收口到 Rust 侧（`src-tauri/src/commands/ai.rs`），前端不关心底层是调远端 API 还是本机 CLI。

### 统一流式事件协议

- `pluck:stream-chunk`：`{ requestId, delta }`
- `pluck:stream-done`：`{ requestId }`
- `pluck:stream-error`：`{ requestId, message }`
- 取消机制：前端调用 `cancel_action({ requestId })` 时，取消 HTTP 请求或终止并回收对应子进程。本地工具也复用这些事件，成功时一次返回完整文本。

### 支持两类 Provider（可按 AI 动作分别绑定）

1. **`openai-compatible`（HTTP API）**：兼容 OpenAI / DeepSeek / 豆包 / 本地 Ollama（`http://127.0.0.1:11434/v1`）等，走 Rust 侧 `reqwest` SSE 流式解析，无 CORS 问题。
2. **智能体**：使用 `tokio::process::Command` 直接启动已登录的 Codex（`codex`）、Claude Code（`claude`）、Pi（`pi`）或 Antigravity（`agy`）。限制工具并优先关闭本机会话保存；对无关闭开关的 `agy` 在对话或试运行结束时尽力用官方命令清理会话（见 [ADR 0004](adr/0004-best-effort-cleanup-for-persistent-agents.md)）。各自解析输出，只向结果卡片发送回答正文。

M2 支持同时保存多套有名称的模型服务，包括多套使用相同接口的配置。服务不区分翻译、总结等用途。各套配置独立保存地址和模型名，密钥按服务分别存入钥匙串并[校验服务地址](adr/0001-bind-key-to-service.md)。

创建 AI 动作只需填写名称和系统提示词。用户可按名称指定服务，未指定时跟随默认模型服务。指定的服务失效时提示重新选择，不自动改发其他服务。

选区原文作为独立的用户消息传入，系统提示词不做 `{{text}}` 插值。OpenAI 兼容接口使用 `system` 与多轮 `user`/`assistant` 消息；Codex、Claude Code、Pi 独立传递系统提示词并从标准输入接收原文或追问上下文；Antigravity 通过 `stream-json` 标准输入发送包含指令与上下文的 `user` 事件。追问时系统提示词切换为 Pluck 内置的追问提示词，原动作指令与选区原文保留在上下文首轮中。

例如，默认服务是「本机模型」，「翻译」跟随默认服务，「总结」固定使用「云端模型」。更换默认服务只影响翻译。删除「云端模型」后，总结动作会提示重新选择服务，原文不会转交本机模型。

### 智能体检测与配置

「模型服务」保留左侧服务列表和右侧编辑区。点击「添加智能体」时，只有设置窗口可调用 `detect_agents`，返回四项 `{ kind, path }`，未找到时 `path` 为 `null`。Rust 检查文件及可执行权限，不启动智能体、不验证登录、不读取选区。下拉列表优先显示检测到的智能体，支持为未检测到的智能体手动指定路径。

检测、模型目录查询、试运行和划词共用执行路径解析规则。绝对路径只指向指定文件。自动查找 `codex` 时，独立安装的命令优先于 ChatGPT 内置版，即使后者在继承的 `PATH` 中排在前面。找不到独立版时，依次检查 `PATH` 中的内置版、`/Applications/ChatGPT.app` 和 `~/Applications/ChatGPT.app`。此规则仅用于定位 Codex，启动或调用失败时不切换版本重试。

选中智能体才创建模型服务草稿，预填唯一名称和命令名。模型与推理强度 `effort` 均可选，空字符串表示跟随智能体。旧配置缺少该字段时按空字符串处理，原有 Claude 服务标识、路径、模型及动作关联不变。服务类型保存后固定，重复添加同一智能体会得到新的服务标识。详见[智能体与模型服务的关系](adr/0003-bind-actions-to-services-not-cli-detection.md)。

进入智能体编辑区或手动刷新时，设置窗口调用 `list_agent_models({ requestId, kind, command })`。命令只接受对应的预设命令名或已保存的同类智能体绝对路径。Rust 在临时目录中运行 `codex debug models --bundled`、Claude Code 的 `initialize` 控制请求、Pi 的离线 `get_available_models` 请求或 `agy models`（按基础模型归类推理强度变体），不发送用户消息。只返回 `{ id, name, efforts }` 列表，不下发原始响应或将目录写入设置。查询独立于试运行，切换服务时用 `cancel_agent_models({ requestId })` 取消，超时或取消时终止进程组并回收子进程。

`efforts` 为 `null` 时表示档位未知，空数组表示不支持调节。选择已知模型时只显示它支持的档位，已有强度不兼容时恢复默认。手填未知模型仍可使用通用档位。刷新失败不改写草稿，当前服务可继续使用上次成功读取的目录。两端按智能体校验可选强度，避免将任意参数传入命令。

试运行与划词共用命令行适配器。每次启动都使用独立的临时工作目录和进程组。智能体无法启动、产生工具调用事件或未正常完成时报告错误。停止和超时会终止进程组并回收直接子进程，防止命令行包装程序退出后留下模型进程。

| 智能体 | 本机会话和工具限制 | 提示词、推理强度与输出 |
| --- | --- | --- |
| Codex | [`exec --ephemeral --ignore-user-config`](https://developers.openai.com/codex/noninteractive/)，关闭命令执行、网页搜索、插件等功能，使用只读沙箱并拒绝提权。跳过用户 `config.toml`，包括其中的服务地址和模型设置。 | 通过 [`developer_instructions`](https://developers.openai.com/codex/config-reference/) 和 `model_reasoning_effort` 传入配置，解析 `--json` 事件，等 `turn.completed` 后显示最终答案。 |
| Claude Code | `--safe-mode --tools "" --no-session-persistence` | 使用 `--system-prompt` 和 `--effort`，从 `stream-json` 提取正文增量，只有最终结果时一次显示。 |
| Pi | `--no-session --no-tools --no-mcp`，关闭扩展、技能、提示模板和项目上下文。 | 使用 `--system-prompt` 和 `--thinking`，从 `--mode json` 提取正文增量，核对最终消息并等待 `agent_settled`。 |
| Antigravity | `--sandbox --disable-slash-commands`，通过仅本次生效的 `--settings` 显式拒绝文件/命令/网页/MCP 权限，检测到工具或子智能体步骤立即中止。对话或试运行结束时尽力执行 `agy conversations clean -y <id>` 清理 Pluck 创建的会话。 | 使用 `--input-format stream-json --output-format stream-json` 与可选 `--model` / `--effort`，通过标准输入传入指令与上下文，提取 `agent_response` 增量并在无增量时回退 `result.response`。 |

### 本地 CLI 模式避坑约束

1. **首字延迟（TTFT）控制**：Agent 类 CLI 冷启动可能耗时 2~5 秒，建议为高频翻译/查词动作绑定轻量模型或本地 Ollama，深度解释再走重型 CLI；CLI 调用优先加非交互/禁用工具/快速模型参数。
2. **macOS `.app` 丢失 `PATH` 问题**：从 Finder 或开机自启打开的 `.app` 不会加载 `~/.zshrc`。配置支持绝对路径，同时 Rust 启动子进程时主动合并常见路径（`/opt/homebrew/bin:/usr/local/bin:$HOME/.local/bin:$HOME/.cargo/bin`）。
3. **严禁拼接 Shell 命令**：划词内容常包含引号、换行、`$()`、反引号等特殊字符，禁止使用 `sh -c`。必须用 `Command::new(bin).args(args)` 直接传参，并优先通过 **`stdin` 管道**传入 Prompt 与选中文本。
4. **过滤终端控制符与错误输出**。子进程注入 `NO_COLOR=1`、`TERM=dumb`。只从 `stdout` 事件提取正文，过滤推理和过程信息。退出失败时根据 `stderr` 区分参数不支持等情况，避免显示可能含原文或凭据的诊断内容。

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
│   │   ├── ToolbarWindow.tsx     #   划词浮条 (M2)
│   │   ├── PopupWindow.tsx       #   动作结果卡片
│   │   └── SettingsWindow.tsx    #   模型服务、动作与应用黑名单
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
        ├── actions.rs            #   选区、动作选择与执行分派
        ├── streams.rs            #   结果卡片、试运行及任务取消
        ├── config/               #   预置动作、配置校验与密钥变更
        ├── tools.rs              #   本地工具子进程与脚本运行时
        ├── tools/                #   预置脚本
        ├── tray.rs               # [新增] 菜单栏托盘
        ├── windows.rs            # [新增] 窗口预热、多屏防越界定位、显隐控制
        ├── macos/                # [新增]
        │   ├── mod.rs
        │   ├── accessibility.rs  #   辅助功能权限检测 + 引导跳转系统设置
        │   ├── selection.rs      #   选区文本读取（AX API + 剪贴板无损兜底）
        │   ├── popup.rs          #   结果卡片在全屏桌面上的可见性
        │   ├── resize.rs         #   结果卡片的边缘与角落缩放
        │   └── panel.rs          #   (M2) NSPanel 封装（不抢焦点、全屏置顶）
        └── commands/             # [新增]
            ├── mod.rs
            ├── ai.rs             #   执行动作、试运行与取消
            ├── toolbar.rs        #   浮条就绪、尺寸、选择与关闭
            └── system.rs         #   系统权限、CLI 路径检测等指令
```

---

## 6. macOS 开发核心避坑清单

1. **辅助功能权限（Accessibility）**：读取选区需要用户授予「系统设置 → 隐私与安全性 → 辅助功能」权限。通过 `AXIsProcessTrustedWithOptions` 检测并引导授权。
2. **剪贴板无损兜底**：模拟 `Cmd+C` 前按项备份每种格式的数据与 `changeCount`。在主线程访问 AppKit，等待复制与焦点检查在后台完成。临时缺失的格式在所有者不变时重试一次。仅对自动生成、临时内容、浏览器智能粘贴这三种标记允许无载荷，保留标记本身。受保护或无法备份的内容阻止模拟复制，检测到并发更新时不覆盖新内容。
3. **全屏覆盖与键盘焦点**：置顶层级只控制同一桌面内的顺序。预热时仅为结果卡片配置 `CanJoinAllSpaces` 和 `FullScreenAuxiliary`，macOS 13 及以上再加 `CanJoinAllApplications`，允许它出现在其他应用的全屏桌面。卡片显示时仍获取键盘焦点，支持 `Esc` 和失焦隐藏。M2 的浮条通过 `objc2-app-kit` 直接构造不激活应用的 `NSPanel`，沿用相同的全屏桌面规则。
4. **多显示器与 Retina 坐标**：统一处理物理像素与逻辑像素（`scale_factor`）及屏幕边界钳制，防止悬浮窗在屏幕边缘被裁切。
5. **应用黑名单（M2）**：按应用标识（Bundle ID）匹配，在读取选区前拦截黑名单内的应用。

---

## 7. 分阶段实现路线

### M1：快捷键划词翻译

- 采用第 1 节列出的前端依赖与三个核心插件。两个窗口 `settings` 和 `popup` 启动时隐藏。插件由 Rust 调用，两个窗口均可订阅和取消订阅事件。仅 `popup` 额外获准发起系统拖动和设置窗口位置。标题栏主键按下时由系统接管拖动。对于没有报告按键按住状态的输入，按帧合并位移，只保留最新目标。按钮和正文不参与拖动。
- **`Option+D` → 读取选区 → 在鼠标附近弹出结果卡片 → 流式翻译为简体中文**。首次保存模型服务之前，快捷键只打开设置。划词浮条留到 M2。
- 按能力读取选区，不依赖应用标识。优先读取 `AXSelectedText`，空值或不支持时使用同一焦点元素的 `AXSelectedTextRange` 和 `AXStringForRange`。权限不足、安全输入、受保护控件或焦点切换时停止。
- 仍无文本时，检测前台应用是否提供 [Electron 辅助功能开关](https://www.electronjs.org/docs/latest/tutorial/accessibility)。仅在 `AXManualAccessibility` 明确关闭且可写时请求启用。每个运行中的应用实例成功请求一次，等待 50 毫秒后重新检查焦点并重试读取。
- 普通控件明确报告零长度选区时停止。虚拟编辑器和嵌入式终端可能使用隐藏输入框，此时允许走第 6 节的剪贴板兜底。仅接受本次复制的新内容，依据非空选区的 UTF-16 长度、终端特征或编辑器的 `vscode-editor-data` 判断。明确为空选区时拒绝。M1 对无法核实的文字先显示本地预览，M2 已改为第 3 节的统一动作浮条。
- `commands/ai.rs` 提供命令入口，`streams.rs` 管理请求及取消，`ai/` 实现 Claude CLI 与 OpenAI 兼容接口。密钥与服务地址[一起保存在钥匙串中](adr/0001-bind-key-to-service.md)。选区和译文不写入 Pluck 的配置或历史。
- 卡片订阅完成后调用 `popup_ready`，Rust 才向 `popup` 定向发送选区和流式事件。读取失败使用 `pluck:selection-error` 携带 `{ message }`，隐藏后发送 `pluck:popup-hidden` 清理界面。新选区与重试会替换前一次请求。停止保留已有译文，关闭或未钉住时失焦会取消请求并清空卡片。

### M2：快捷键浮条与可配置动作

1. **动作配置与执行**。实现第 3 节的动作管理、系统提示词和 JavaScript 脚本编辑、模型服务选择与手动试运行。
2. **划词浮条与结果卡片**。按划词快捷键调出 `toolbar`，选择一个动作，在 `popup` 中查看结果。
3. **系统交互**。完善浮条不抢焦点、全屏应用上方悬浮、应用黑名单和辅助功能权限引导。

### M3：个人知识沉淀与扩展

- 引入 SQLite（`tauri-plugin-sql`）保存划词历史与生词本，支持搜索与导出 Markdown / Anki
- 按需扩展：截图 OCR（`xcap` + 多模态模型）、TTS 朗读
