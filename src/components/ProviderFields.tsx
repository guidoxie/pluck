import type { ProviderConfig } from "../services/settings";

interface Props {
  values: ProviderConfig;
  keyStatus: "none" | "saved" | "different-address";
  apiKey: string | null | undefined;
  onKeyChange: (key: string | null | undefined) => void;
  onChange: (changes: Partial<ProviderConfig>) => void;
}

export function ProviderFields({ values, keyStatus, apiKey, onKeyChange, onChange }: Props) {
  const clearing = apiKey === null;
  const cli = values.kind === "claude";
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
      {cli ? (
        <label className="field">
          执行路径
          <input
            spellCheck={false}
            autoCapitalize="none"
            value={values.command}
            onChange={(event) => onChange({ command: event.currentTarget.value })}
            placeholder="/opt/homebrew/bin/claude"
          />
        </label>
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
      <label className="field">
        模型
        <input
          spellCheck={false}
          autoCapitalize="none"
          value={values.model}
          onChange={(event) => onChange({ model: event.currentTarget.value })}
          placeholder={cli ? "留空使用 Claude 默认模型" : "gpt-4o-mini"}
        />
      </label>
      {cli ? (
        <p className="hint">
          请先在终端登录 Claude。执行路径可填写 claude 或可执行文件的绝对路径。
          <br />
          选区和样例会通过本机命令行发送给 Claude，可能产生费用。
        </p>
      ) : (
        <>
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
