import type { KeyboardEvent, Ref } from "react";
import type { ToolbarAction } from "../services/toolbar";
import { ActionIcon } from "./ActionIcon";

interface Props {
  ref: Ref<HTMLDivElement>;
  actions: ToolbarAction[];
  sourceApp: string;
  canDisableApp: boolean;
  busy: boolean;
  onAction: (action: ToolbarAction) => void;
  onDisable: () => void;
  onSettings: () => void;
}

function navigate(event: KeyboardEvent<HTMLDivElement>) {
  const direction = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  if (!direction || !(event.target instanceof Element)) return;
  event.preventDefault();
  const items = Array.from(event.currentTarget.querySelectorAll("button:enabled"));
  const index = items.indexOf(event.target);
  const next = (index + direction + items.length) % items.length;
  if (items[next] instanceof HTMLButtonElement) items[next].focus();
}

const row =
  "flex h-[38px] w-full items-center gap-2 rounded-[7px] px-2.5 text-left whitespace-nowrap hover:enabled:bg-track/60 focus-visible:bg-track/60";

export function ToolbarMenu({
  ref,
  actions,
  sourceApp,
  canDisableApp,
  busy,
  onAction,
  onDisable,
  onSettings,
}: Props) {
  return (
    <div
      ref={ref}
      id="toolbar-menu"
      role="menu"
      aria-label="更多动作"
      onKeyDown={navigate}
      className="toolbar-surface invisible absolute z-10 w-max min-w-32 max-w-56 overflow-y-auto p-1 data-[placed]:visible"
    >
      {actions.length > 0 && (
        <>
          <div className="max-h-57 overflow-y-auto overscroll-contain">
            {actions.map((action) => (
              <button
                key={action.id}
                type="button"
                role="menuitem"
                className={row}
                disabled={busy}
                title={action.label}
                onClick={() => onAction(action)}
              >
                <ActionIcon action={action} />
                <span className="min-w-0 truncate">{action.label}</span>
              </button>
            ))}
          </div>
          <hr className="mx-2.5 my-1 border-line/75" />
        </>
      )}
      <button
        type="button"
        role="menuitem"
        className={row}
        disabled={busy || !canDisableApp}
        title={canDisableApp ? `将「${sourceApp}」加入应用黑名单` : "无法获取来源应用的标识"}
        onClick={onDisable}
      >
        在此应用中禁用
      </button>
      <button type="button" role="menuitem" className={row} disabled={busy} onClick={onSettings}>
        更多设置…
      </button>
    </div>
  );
}
