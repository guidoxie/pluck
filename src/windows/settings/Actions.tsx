import { ArrowDown, ArrowUp, Plus } from "lucide-react";
import { useEffect, useRef } from "react";
import { ActionIcon } from "../../components/ActionIcon";
import { newId } from "../../services/desktop";
import type { Action, SavedSettings } from "../../services/settings";
import { ActionEditor } from "./ActionEditor";
import { type Draft, moveAction, newAction } from "./draft";

interface Props {
  draft: Draft;
  saved: SavedSettings;
  id: string;
  select: (id: string) => void;
  onChange: (actions: Action[]) => void;
}

export function Actions({ draft, saved, id, select, onChange }: Props) {
  const { actions } = draft.values;
  const index = Math.max(
    0,
    actions.findIndex((item) => item.id === id),
  );
  const action = actions[index];
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.children[index]?.scrollIntoView({ block: "nearest" });
  }, [index]);

  function move(offset: -1 | 1) {
    select(action.id);
    onChange(moveAction(actions, index, offset));
  }

  function append(item: Action) {
    onChange([...actions, item]);
    select(item.id);
  }

  function replace(item: Action) {
    onChange(actions.map((entry) => (entry.id === item.id ? item : entry)));
  }

  function remove() {
    const next = actions.filter((item) => item.id !== action.id);
    onChange(next);
    select(next[Math.min(index, next.length - 1)]?.id ?? "");
  }

  return (
    <>
      <aside className="flex w-56 shrink-0 flex-col border-line border-r px-3 py-3">
        <div className="mb-2 flex items-center justify-between pl-2">
          <h2 className="font-semibold">浮条顺序</h2>
          <div>
            <button
              type="button"
              className="icon-button"
              title="上移所选动作"
              aria-label="上移所选动作"
              disabled={index === 0}
              onClick={() => move(-1)}
            >
              <ArrowUp size={15} />
            </button>
            <button
              type="button"
              className="icon-button"
              title="下移所选动作"
              aria-label="下移所选动作"
              disabled={index >= actions.length - 1}
              onClick={() => move(1)}
            >
              <ArrowDown size={15} />
            </button>
          </div>
        </div>
        <div className="min-h-0 flex-1 space-y-1 overflow-y-auto" ref={list}>
          {actions.map((item, i) => {
            const name = item.label || "未命名动作";
            return (
              <div
                key={item.id}
                className={`flex items-center rounded-lg pr-2.5 ${i === index ? "bg-accent/10 text-accent" : "hover:bg-track/60"}`}
              >
                <button
                  className={`flex h-10 min-w-0 flex-1 items-center gap-2.5 rounded-lg px-2.5 text-left font-medium ${item.enabled ? "" : "opacity-60"}`}
                  type="button"
                  title={name}
                  aria-pressed={i === index}
                  onClick={() => select(item.id)}
                >
                  <ActionIcon action={item} />
                  <span className="truncate">{name}</span>
                </button>
                <label className="flex cursor-pointer items-center py-2">
                  <input
                    type="checkbox"
                    className="peer sr-only"
                    aria-label={`启用${name}`}
                    checked={item.enabled}
                    onChange={() => replace({ ...item, enabled: !item.enabled })}
                  />
                  <span className="flex h-4 w-7 items-center rounded-full bg-muted/50 p-0.5 transition-colors after:size-3 after:rounded-full after:bg-white after:shadow-sm after:transition-transform peer-checked:bg-accent peer-checked:after:translate-x-3 peer-focus-visible:outline-2 peer-focus-visible:outline-accent" />
                </label>
              </div>
            );
          })}
        </div>
        <div className="mt-3 grid gap-2 border-line border-t pt-3">
          <button
            type="button"
            className="button outline-button"
            onClick={() => append(newAction("ai"))}
          >
            <Plus size={15} /> 新建 AI 动作
          </button>
          <button
            type="button"
            className="button outline-button"
            onClick={() => append(newAction("tool"))}
          >
            <Plus size={15} /> 新建本地工具
          </button>
        </div>
      </aside>
      {action ? (
        <ActionEditor
          key={action.id}
          action={action}
          draft={draft}
          saved={saved}
          onChange={replace}
          onCopy={() => append({ ...action, id: newId(), label: `${action.label} 副本` })}
          onDelete={remove}
        />
      ) : (
        <p className="hint m-auto">新建动作后即可编辑和试运行。</p>
      )}
    </>
  );
}
