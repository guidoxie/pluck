# Rust & Tauri 编码规范

修改 `src-tauri/` 下代码时遵循本规范。Edition 与构建配置以 `src-tauri/Cargo.toml` 为准，此处约束架构分层、安全护栏与并发可靠性。

## 模块分层与入口克制

- `src/lib.rs` 只做应用组装（注册插件、托管 `State`、初始化托盘与预热窗口、挂载 `invoke_handler`），不堆砌业务逻辑。
- `src/commands/` 只做薄 Tauri Command 入口：校验输入、提取托管状态、调用领域模块、返回序列化结果；核心业务与系统逻辑放入对应领域模块（`macos/`、AI Provider、配置等），使其不依赖 Tauri Runtime 即可测试。
- `src/macos/` 封装平台相关调用并对外暴露安全、窄接口；所有 `unsafe` 块收缩到最小语句范围，并在紧邻上方写明 `// SAFETY: ...` 说明依赖的不变式。

## 错误处理（零 panic 原则）

- 生产路径一律返回 `Result<T, E>`，使用结构化错误枚举（如 `thiserror`）表达领域错误，并在 Command 边界转为可序列化、前端可展示的错误类型。
- 生产代码禁止 `.unwrap()`、`.expect()`、`panic!()`、`todo!()`（应用启动组装与 `#[cfg(test)]` 测试代码除外）；优先使用 `?`、`ok_or_else`、`unwrap_or_default` 或显式 `match` 处理。

## 异步、并发与取消安全

- 网络请求、子进程执行、文件/系统阻塞操作统一走 `async` command 或 `tokio::task::spawn_blocking`，确保不阻塞主线程与 UI 事件循环。
- 短临界区状态使用 `std::sync::Mutex` 并立刻释放锁，不跨 `.await` 持有 `std::sync::MutexGuard`；需要跨 `.await` 共享状态时使用 `tokio::sync` 原语或消息通道。
- 每个流式 AI 任务（HTTP SSE 或本地 CLI 子进程）在托管状态中按 `request_id` 登记取消句柄；前端取消或新请求覆盖时，必须取消 Future 并 `kill` + `wait` 子进程，防止孤儿进程驻留。

## 本地 CLI 与 macOS 安全护栏

- 启动本地 CLI 必须使用 `tokio::process::Command::new(bin).args(args)` 直接传参，并优先通过 `stdin` 管道传入 Prompt 与选区文本；严禁经由 `sh -c` 拼接用户输入，避免特殊字符注入。
- 启动子进程时显式合并常见可执行路径（`/opt/homebrew/bin`、`/usr/local/bin`、`$HOME/.local/bin`、`$HOME/.cargo/bin`）以应对 macOS `.app` 丢失 `PATH` 的问题，并注入 `NO_COLOR=1`、`TERM=dumb` 抑制控制符。
- 剪贴板兜底读取选区时必须先备份原剪贴板内容并在读取后还原，不覆盖用户剪贴板。

## Tauri v2 契约与权限

- 所有跨端输入输出结构体统一标注 `#[serde(rename_all = "camelCase")]`，保持与 TypeScript 命名一致。
- 新增窗口、Command 或 Tauri 插件能力时，同步更新 `src-tauri/tauri.conf.json` 与 `src-tauri/capabilities/default.json`，按最小权限原则仅授予必要能力。

## 测试与静态检查

- 纯逻辑模块（SSE / `stream-json` 解析、Prompt 模板替换、应用黑名单匹配、多屏坐标钳制、错误映射）必须编写同文件 `#[cfg(test)] mod tests` 单元测试。
- 修复 Clippy 警告本身，不随手用 `#[allow(...)]` 压制（确需例外时在同处写明一句话原因）；交付前按 `AGENTS.md` 跑通全部检查命令。
