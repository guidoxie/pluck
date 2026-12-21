import type { ModelCatalog } from "../hooks/useAgentModels";
import type { AgentKind, ProviderConfig } from "../services/settings";
import { AgentModelFields } from "./AgentModelFields";

interface Props {
  values: ProviderConfig;
  catalog?: ModelCatalog;
  detectedPath?: string | null;
  keyStatus: "none" | "saved" | "different-address";
  apiKey: string | null | undefined;
  onKeyChange: (key: string | null | undefined) => void;
  onChange: (changes: Partial<ProviderConfig>) => void;
}

export function AgentNotice({ agent }: { agent?: AgentKind }) {
  return (
    <p className="hint">
      {agent === "codex" && (
        <>
          Codex 使用内置默认值和登录账户，跳过 <code>config.toml</code> 中的自定义服务地址等配置。
          <br />
        </>
      )}
      {agent === "agy" && (
        <>
          Antigravity 会在本机写入会话记录；对话或试运行结束时 Pluck
          会尝试清理，但仍可能留有本地日志副本。
          <br />
        </>
      )}
      {agent
        ? "请先在终端登录，模型可用性以试运行为准。"
        : "检测仅查找本机命令。选择智能体后将启动它来读取模型列表。"}
      <br />
      选区和样例可能会发送至远端并产生费用。
    </p>
  );
}

export function ProviderFields({
  values,
  catalog,
  detectedPath,
  keyStatus,
  apiKey,
  onKeyChange,
  onChange,
}: Props) {
  const clearing = apiKey === null;
  const agent = values.kind === "openai-compatible" ? null : values.kind;
  const usesCommand = values.command.trim() === agent;
  return (
    <div className="grid min-w-0 gap-3.5">
      <label className="field">
        服务名称
        <input
          value={values.name}
          className="font-[inherit]!"
          placeholder="用于在动作中选择服务"
          onChange={(event) => onChange({ name: event.currentTarget.value })}
        />
      </label>
      {agent ? (
        <div className="grid min-w-0 gap-1">
          <label className="field">
            执行路径
            <input
              spellCheck={false}
              autoCapitalize="none"
              value={values.command}
              onChange={(event) => onChange({ command: event.currentTarget.value })}
              placeholder={`/opt/homebrew/bin/${agent}`}
            />
          </label>
          <p className="hint pl-19">
            {usesCommand && detectedPath ? (
              <>
                已检测到 <code className="select-text">{detectedPath}</code>
              </>
            ) : usesCommand && detectedPath === null ? (
              <span className="text-warning">未检测到 {agent}，请填写可执行文件的绝对路径。</span>
            ) : (
              <>填写 {agent} 或可执行文件的绝对路径。</>
            )}
          </p>
        </div>
      ) : (
        <label className="field">
          接口地址
          <input
            type="url"
            spellCheck={false}
            autoCapitalize="none"
            value={values.baseUrl}
            onChange={(event) => onChange({ baseUrl: event.currentTarget.value })}
            placeholder="https://api.openai.com/v1"
          />
        </label>
      )}
      {agent ? (
        <>
          <AgentModelFields values={values} catalog={catalog} onChange={onChange} />
          <AgentNotice agent={agent} />
        </>
      ) : (
        <>
          <label className="field">
            模型
            <input
              spellCheck={false}
              autoCapitalize="none"
              value={values.model}
              onChange={(event) => onChange({ model: event.currentTarget.value })}
              placeholder="gpt-4o-mini"
            />
          </label>
          <div className="flex items-center gap-3">
            <label className="field flex-1">
              接口密钥
              <input
                type="password"
                autoComplete="new-password"
                disabled={clearing}
                value={apiKey ?? ""}
                onChange={(event) => onKeyChange(event.currentTarget.value || undefined)}
                placeholder={
                  clearing ? "保存后移除密钥" : keyStatus === "saved" ? "已保存，留空保留" : "可选"
                }
              />
            </label>
            {keyStatus !== "none" && !apiKey && (
              <button
                className="text-xs text-accent"
                type="button"
                onClick={() => onKeyChange(clearing ? undefined : null)}
              >
                {clearing ? "撤销" : "移除旧密钥"}
              </button>
            )}
          </div>
          {keyStatus === "different-address" && apiKey === undefined && (
            <p className="text-warning text-xs">地址已更改，请重新填写密钥或选择“移除旧密钥”。</p>
          )}
          <p className="hint">
            填写以 /v1 等路径结尾的基础地址。密钥按服务分别存入 macOS 钥匙串。
            <br />
            选区和样例会发送至此接口，可能产生费用。
          </p>
        </>
      )}
    </div>
  );
}
