import { Copy, RotateCcw, Trash2 } from "lucide-react";
import { ActionIcon } from "../../components/ActionIcon";
import type { Action, SavedSettings } from "../../services/settings";
import { type Draft, prepareTrial } from "./draft";
import { TrialPanel } from "./TrialPanel";

interface Props {
  action: Action;
  draft: Draft;
  saved: SavedSettings;
  onChange: (value: Action) => void;
  onCopy: () => void;
  onDelete: () => void;
}

export function ActionEditor({ action, draft, saved, onChange, onCopy, onDelete }: Props) {
  const { providers, defaultProviderId } = draft.values;
  const preset = saved.presets.find(({ id }) => id === action.id);
  const ai = action.kind === "ai";
  const defaultProvider = providers.find(({ id }) => id === defaultProviderId);
  const missing = action.providerId && !providers.some(({ id }) => id === action.providerId);
  const content = ai ? "systemPrompt" : "script";

  return (
    <section className="sheet min-w-0 flex-1 overflow-y-auto">
      <div className="mx-auto grid max-w-3xl gap-4 px-5 pt-3 pb-4 [@media(max-height:580px)]:gap-2">
        <div className="editor-heading">
          <h2 className="flex min-w-0 items-center gap-1.5 font-semibold">
            <ActionIcon action={action} />
            <span className="truncate text-sm">{action.label || "未命名动作"}</span>
            <span className="shrink-0 border-line border-l pl-2 font-normal text-muted text-xs">
              {preset ? "预置" : "自定义"}
              {ai ? " AI 动作" : "本地工具"}
            </span>
          </h2>
          <div className="flex shrink-0 text-muted text-xs">
            <button className="button" type="button" onClick={onCopy}>
              <Copy size={14} /> 复制动作
            </button>
            {preset ? (
              <button className="button" type="button" onClick={() => onChange(preset)}>
                <RotateCcw size={14} /> 恢复预置
              </button>
            ) : (
              <button
                className="button text-warning hover:bg-warning/10"
                type="button"
                onClick={onDelete}
              >
                <Trash2 size={14} /> 删除动作
              </button>
            )}
          </div>
        </div>
        <div className="flex min-w-0 gap-3">
          <label className="grid min-w-0 flex-1 gap-1.5 font-medium">
            动作名称
            <input
              className="h-8 min-w-0 select-text rounded-md border border-line bg-canvas px-2.5 font-normal"
              value={action.label}
              onChange={(event) => onChange({ ...action, label: event.currentTarget.value })}
              placeholder="显示在浮条上"
            />
          </label>
          {ai && (
            <label className="grid w-[51%] min-w-0 gap-1.5 font-medium">
              模型服务
              <select
                className="h-8 min-w-0 rounded-md border border-line bg-canvas px-2 font-normal focus-visible:outline-accent"
                value={action.providerId ?? ""}
                onChange={(event) =>
                  onChange({ ...action, providerId: event.currentTarget.value || null })
                }
              >
                <option value="">跟随默认（{defaultProvider?.name || "未设置"}）</option>
                {missing && (
                  <option disabled value={action.providerId ?? ""}>
                    服务已失效
                  </option>
                )}
                {providers.map(({ id, name }) => (
                  <option key={id} value={id}>
                    {name || "未命名服务"}
                  </option>
                ))}
              </select>
            </label>
          )}
        </div>
        <label className="grid min-w-0 gap-1.5 font-medium">
          {ai ? "系统提示词" : "JavaScript 函数"}
          <textarea
            className={`h-[min(16rem,100vh_-_500px)] min-h-22 min-w-0 resize-y select-text rounded-lg border border-line bg-canvas p-3 font-normal leading-5 focus-visible:outline-accent ${ai ? "" : "font-mono text-xs"}`}
            spellCheck={false}
            autoCorrect="off"
            autoCapitalize="none"
            value={action[content]}
            onChange={(event) => onChange({ ...action, [content]: event.currentTarget.value })}
            placeholder={
              ai
                ? "描述任务和输出要求，例如“仅输出原文的英文译文”。"
                : "function transform(text) { return text; }"
            }
          />
          <span className="hint font-normal">
            {ai
              ? "选区作为单独的用户消息发送，无需在提示词中插入原文。"
              : "transform 接收并返回文字。脚本仅在本机运行，无法访问网络或文件。"}
          </span>
        </label>
        <TrialPanel trial={prepareTrial(action, draft, saved)} />
      </div>
    </section>
  );
}
