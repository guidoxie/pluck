import { LoaderCircle, RefreshCw } from "lucide-react";
import type { ModelCatalog } from "../hooks/useAgentModels";
import type { AgentModel } from "../services/agentModels";
import { type Effort, effortLabels, isEffort, type ProviderConfig } from "../services/settings";
import { ModelCombobox } from "./ModelCombobox";

interface Props {
  values: ProviderConfig;
  catalog?: ModelCatalog;
  onChange: (changes: Partial<ProviderConfig>) => void;
}

function supportedEfforts(models: readonly AgentModel[], value: string) {
  return models.find((model) => model.id === value.trim())?.efforts;
}

export function modelChanges(models: readonly AgentModel[], model: string, effort: Effort) {
  const supported = supportedEfforts(models, model);
  return { model, effort: supported && !supported.includes(effort) ? ("" as const) : effort };
}

function hint(catalog: ModelCatalog) {
  switch (catalog.status) {
    case "idle":
      return "保存自定义执行路径后可读取列表，也可直接填写模型。";
    case "loading":
      return "正在读取模型列表…";
    case "error":
      return catalog.models.length
        ? "刷新失败，保留上次读取的模型列表。"
        : `${catalog.message}可手动填写模型或重试。`;
    case "ready":
      return catalog.models.length
        ? "可搜索或手填模型，留空跟随智能体。"
        : "暂无可选模型，可手动填写。";
  }
}

export function AgentModelFields({ values, catalog, onChange }: Props) {
  const models = catalog?.models ?? [];
  const { model, kind, effort } = values;
  const levels = supportedEfforts(models, model);
  const options: Effort[] = levels ?? ["low", "medium", "high"];
  const unlisted = !!effort && !options.includes(effort);
  const unsupported = unlisted && !!levels;
  const loading = catalog?.status === "loading";

  return (
    <>
      <div className="grid min-w-0 gap-1">
        <div className="flex min-w-0 items-center gap-2">
          <ModelCombobox
            value={model}
            models={models}
            onChange={(next) => onChange(modelChanges(models, next, effort))}
          />
          {catalog && catalog.status !== "idle" && (
            <button
              type="button"
              className="icon-button outline-button"
              title="刷新模型列表"
              aria-label="刷新模型列表"
              disabled={loading}
              onClick={catalog.refresh}
            >
              {loading ? (
                <LoaderCircle size={14} className="animate-spin" />
              ) : (
                <RefreshCw size={14} />
              )}
            </button>
          )}
        </div>
        {catalog && (
          <p
            role="status"
            className={`hint pl-19 ${catalog.status === "error" ? "text-warning!" : ""}`}
          >
            {hint(catalog)}
          </p>
        )}
      </div>
      <label className="field">
        推理强度
        <select
          className="h-8 min-w-0 rounded-md border border-line bg-canvas px-2 font-normal focus-visible:outline-accent disabled:text-muted"
          value={effort}
          disabled={!options.length && !effort}
          onChange={(event) => {
            const next = event.currentTarget.value;
            if (isEffort(kind, next)) onChange({ effort: next });
          }}
        >
          <option value="">{options.length ? "跟随智能体" : "此模型不支持调整"}</option>
          {unlisted && (
            <option disabled={unsupported} value={effort}>
              {effortLabels[effort]}
              {unsupported && "（当前模型不支持，请重选）"}
            </option>
          )}
          {options.map((level) => (
            <option key={level} value={level}>
              {effortLabels[level]}
            </option>
          ))}
        </select>
      </label>
    </>
  );
}
