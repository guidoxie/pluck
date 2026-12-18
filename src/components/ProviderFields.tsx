import { Braces, SquareTerminal } from "lucide-react";
import type { Settings } from "../services/settings";

interface Props {
  values: Settings;
  keyStatus: "none" | "saved" | "different-address";
  apiKey: string | null;
  onKeyChange: (key: string | null) => void;
  onChange: (changes: Partial<Settings>) => void;
}

const providers = [
  { value: "claude", label: "Claude CLI", icon: SquareTerminal },
  { value: "openai-compatible", label: "OpenAI 兼容接口", icon: Braces },
] as const;

export function ProviderFields({ values, keyStatus, apiKey, onKeyChange, onChange }: Props) {
  const clearing = apiKey === "";
  const hasApiKey = keyStatus === "saved";
  return (
    <fieldset className="grid gap-3">
      <legend className="mb-2 font-semibold">模型服务</legend>
      <div className="grid grid-cols-2 rounded-[10px] bg-track p-[3px]">
        {providers.map(({ value, label, icon: Icon }) => (
          <label className="cursor-pointer" key={value}>
            <input
              className="peer sr-only"
              type="radio"
              name="provider"
              value={value}
              checked={values.provider === value}
              onChange={() => onChange({ provider: value })}
            />
            <span className="flex h-8 items-center justify-center gap-2 rounded-lg font-medium text-muted transition-colors hover:text-ink peer-checked:bg-paper peer-checked:text-accent peer-checked:shadow-sm peer-focus-visible:outline-2 peer-focus-visible:outline-accent">
              <Icon size={16} /> {label}
            </span>
          </label>
        ))}
      </div>
      {values.provider === "claude" ? (
        <div className="sheet grid gap-3 p-4">
          <label className="field">
            执行路径
            <input
              required
              spellCheck={false}
              autoCapitalize="none"
              value={values.command}
              onChange={(event) => onChange({ command: event.currentTarget.value })}
              placeholder="/opt/homebrew/bin/claude"
            />
          </label>
          <p className="hint">
            填写 <code>claude</code> 或可执行文件的绝对路径。请先在终端登录 Claude。
            <br />
            选区会通过本机命令行发送给 Claude，可能产生费用。
          </p>
        </div>
      ) : (
        <div className="sheet grid gap-2.5 p-4">
          <label className="field">
            接口地址
            <input
              required
              type="url"
              spellCheck={false}
              autoCapitalize="none"
              value={values.baseUrl}
              onChange={(event) => onChange({ baseUrl: event.currentTarget.value })}
              placeholder="https://api.openai.com/v1"
            />
          </label>
          <label className="field">
            模型
            <input
              required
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
                onChange={(event) => onKeyChange(event.currentTarget.value || null)}
                placeholder={clearing ? "保存后移除密钥" : hasApiKey ? "已保存，留空保留" : "可选"}
              />
            </label>
            {hasApiKey && !apiKey && (
              <button
                className="text-xs text-accent"
                type="button"
                onClick={() => onKeyChange(clearing ? null : "")}
              >
                {clearing ? "撤销" : "移除密钥"}
              </button>
            )}
          </div>
          {keyStatus === "different-address" ? (
            <p className="text-warning text-xs">保存新地址会移除旧密钥。如需密钥，请重新填写。</p>
          ) : (
            <p className="hint">填写以 /v1 等路径结尾的基础地址。密钥保存在 macOS 钥匙串中。</p>
          )}
        </div>
      )}
    </fieldset>
  );
}
