import { Braces, Network, Plus, SquareTerminal, Trash2 } from "lucide-react";
import { useEffect, useRef } from "react";
import { ProviderFields } from "../../components/ProviderFields";
import { keyStatus, type ProviderConfig, type SavedSettings } from "../../services/settings";
import { type Draft, editProvider, newProvider } from "./draft";

interface Props {
  draft: Draft;
  saved: SavedSettings;
  id: string;
  select: (id: string) => void;
  onChange: (next: Draft) => void;
}

export function Providers({ draft, saved, id, select, onChange }: Props) {
  const { values } = draft;
  const { providers, defaultProviderId } = values;
  const index = Math.max(
    0,
    providers.findIndex((item) => item.id === id),
  );
  const current = providers[index];
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.children[index]?.scrollIntoView({ block: "nearest" });
  }, [index]);

  function add(kind: ProviderConfig["kind"]) {
    const item = newProvider(kind, providers);
    onChange({
      ...draft,
      values: {
        ...values,
        providers: [...providers, item],
        defaultProviderId: providers.length || saved.providers.length ? defaultProviderId : item.id,
      },
    });
    select(item.id);
  }

  function setKey(key: string | null | undefined) {
    const keys = new Map(draft.keys);
    if (key === undefined) keys.delete(current.id);
    else keys.set(current.id, key);
    onChange({ values, keys });
  }

  const cli = current?.kind === "claude";
  const Icon = cli ? SquareTerminal : Braces;
  const bindings = values.actions.filter((action) => action.providerId === current?.id);

  return (
    <>
      <aside className="flex w-56 shrink-0 flex-col border-line border-r px-3 py-3">
        <h2 className="mb-2 flex h-8 items-center pl-2 font-semibold">模型服务</h2>
        <div className="min-h-0 flex-1 space-y-1 overflow-y-auto" ref={list}>
          {providers.map((item) => {
            const ServiceIcon = item.kind === "claude" ? SquareTerminal : Braces;
            return (
              <button
                type="button"
                className="flex h-10 w-full items-center gap-2 rounded-lg px-2.5 text-left font-medium hover:bg-track/60 aria-pressed:bg-accent/10 aria-pressed:text-accent"
                key={item.id}
                title={item.name}
                aria-pressed={current.id === item.id}
                onClick={() => select(item.id)}
              >
                <ServiceIcon size={16} className="shrink-0" />
                <span className="flex-1 truncate">{item.name || "未命名服务"}</span>
                {defaultProviderId === item.id && <span className="text-accent text-xs">默认</span>}
              </button>
            );
          })}
          {!providers.length && <p className="hint px-2">尚未添加服务</p>}
        </div>
        <div className="mt-3 grid gap-2 border-line border-t pt-3">
          <button type="button" className="button outline-button" onClick={() => add("claude")}>
            <Plus size={15} /> 添加 Claude CLI
          </button>
          <button
            type="button"
            className="button outline-button"
            onClick={() => add("openai-compatible")}
          >
            <Plus size={15} /> 添加 OpenAI 兼容接口
          </button>
        </div>
      </aside>
      <section className="flex min-w-0 flex-1 overflow-y-auto bg-paper" key={current?.id}>
        {!current ? (
          <div className="m-auto grid justify-items-center gap-2.5 text-center">
            <Network size={30} strokeWidth={1.5} className="text-accent" />
            <h2 className="font-semibold">为 AI 动作添加模型服务</h2>
            <p className="hint">
              从左下角选择服务类型。{!saved.providers.length && "首个服务会设为默认。"}
              <br />
              本地工具无需配置服务即可使用。
            </p>
          </div>
        ) : (
          <div className="mx-auto grid h-fit w-full min-w-0 max-w-3xl gap-5 px-6 pt-3 pb-5">
            <div className="flex items-center justify-between">
              <h2 className="flex items-center gap-2 font-semibold">
                <Icon size={16} className="text-accent" />
                {cli ? "Claude CLI" : "OpenAI 兼容接口"}
              </h2>
              <button
                className="button text-xs text-warning hover:bg-warning/10"
                type="button"
                onClick={() => onChange(editProvider(draft, current.id, null))}
              >
                <Trash2 size={14} /> 删除服务
              </button>
            </div>
            <ProviderFields
              values={current}
              keyStatus={keyStatus(
                saved.providers.find((item) => item.id === current.id),
                current.baseUrl,
              )}
              apiKey={draft.keys.get(current.id)}
              onKeyChange={setKey}
              onChange={(patch) => onChange(editProvider(draft, current.id, patch))}
            />
            <div className="grid gap-1.5 border-line border-t pt-4">
              <label className="flex w-fit cursor-pointer items-center gap-2 font-medium">
                <input
                  type="checkbox"
                  className="size-4 accent-accent"
                  checked={defaultProviderId === current.id}
                  onChange={(event) =>
                    onChange({
                      ...draft,
                      values: {
                        ...values,
                        defaultProviderId: event.currentTarget.checked ? current.id : null,
                      },
                    })
                  }
                />
                设为默认模型服务
              </label>
              <p className="hint">选择“跟随默认”的 AI 动作会使用默认服务。</p>
              {bindings.length > 0 && (
                <p className="hint">
                  已指定此服务的动作有{bindings.map(({ label }) => `「${label}」`).join("、")}
                  。删除后需重新选择。
                </p>
              )}
            </div>
          </div>
        )}
      </section>
    </>
  );
}
