import { CirclePersonArmsSpread, Keyboard, Power } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { ControlIcon } from "../../components/ActionIcon";
import { errorMessage } from "../../services/desktop";
import { type LoginItem, loginItem } from "../../services/system";
import { AccessStatus } from "../AccessStatus";
import { ShortcutRecorder } from "./ShortcutRecorder";

interface Props {
  shortcut: string;
  active: boolean;
  binding: { state: "idle" | "saving" | "saved" } | { state: "error"; message: string };
  onChange: (value: string) => void;
}

export function General(props: Props) {
  return (
    <section className="sheet min-w-0 flex-1 overflow-y-auto">
      <div className="mx-auto max-w-3xl px-5 pt-3 pb-5">
        <h2 className="editor-heading justify-start! font-semibold text-sm">
          <ControlIcon name="settings" /> 通用
        </h2>
        <div className="grid grid-cols-[auto_1fr_auto] items-center gap-x-3 border-line border-b py-6">
          <Keyboard size={19} className="text-accent" />
          <div className="grid gap-1">
            <h3 className="font-semibold">划词快捷键</h3>
            <p className="hint" role="status">
              {props.binding.state === "saving"
                ? "正在更换快捷键…"
                : "点击右侧按键录制新组合，录制后立即生效。"}
            </p>
          </div>
          <ShortcutRecorder
            shortcut={props.shortcut}
            active={props.active}
            busy={props.binding.state === "saving"}
            onChange={props.onChange}
          />
          {props.binding.state === "error" && (
            <p className="col-span-2 col-start-2 mt-2 text-warning text-xs" role="alert">
              {props.binding.message}
              {props.active && " 原快捷键仍然有效。"}
            </p>
          )}
        </div>
        <div className="grid grid-cols-[auto_1fr_auto] items-center gap-x-3 border-line border-b py-6">
          <CirclePersonArmsSpread size={19} className="text-accent" />
          <div className="grid gap-1">
            <h3 className="font-semibold">辅助功能</h3>
            <p className="hint">允许 Pluck 在按下快捷键时读取其他应用中选中的文字。</p>
          </div>
          <AccessStatus />
        </div>
        <AutoStart />
      </div>
    </section>
  );
}

type Status =
  | { state: "checking" }
  | { state: "ready" | "saving"; item: LoginItem }
  | { state: "error"; message: string };

const hints: Record<LoginItem, string> = {
  enabled: "登录 Mac 时自动在菜单栏启动 Pluck。更改立即生效。",
  disabled: "登录 Mac 时自动在菜单栏启动 Pluck。更改立即生效。",
  requiresApproval: "尚未生效。请在「系统设置 → 通用 → 登录项」中允许 Pluck。",
  notFound: "系统未找到登录项。开启后将尝试注册 Pluck。",
  unsupported: "开机自启需要 macOS 13 或更高版本。",
  unbundled: "请从打包后的 Pluck.app 中设置开机自启。",
};

function AutoStart() {
  const [status, setStatus] = useState<Status>({ state: "checking" });
  const revision = useRef(0);
  const saving = useRef(false);

  const update = useCallback(async (current?: LoginItem) => {
    if (saving.current) return;
    const id = ++revision.current;
    if (current) {
      saving.current = true;
      setStatus({ state: "saving", item: current });
    } else {
      setStatus({ state: "checking" });
    }
    try {
      const item = await loginItem(
        current ? current === "disabled" || current === "notFound" : null,
      );
      if (id === revision.current) setStatus({ state: "ready", item });
    } catch (error) {
      if (id === revision.current) setStatus({ state: "error", message: errorMessage(error) });
    } finally {
      if (current) saving.current = false;
    }
  }, []);

  useEffect(() => {
    const refresh = () => void update();
    refresh();
    window.addEventListener("focus", refresh);
    return () => {
      revision.current++;
      window.removeEventListener("focus", refresh);
    };
  }, [update]);

  const item = "item" in status ? status.item : undefined;
  const checked = item === "enabled" || item === "requiresApproval";
  return (
    <div className="grid grid-cols-[auto_1fr_auto] items-center gap-x-3 py-6">
      <Power size={19} className="text-accent" />
      <div className="grid gap-1">
        <h3 className="font-semibold">开机自启</h3>
        {status.state === "error" ? (
          <p role="alert" className="text-warning text-xs">
            {status.message}
          </p>
        ) : (
          <p className="hint" role="status">
            {status.state === "saving" ? "正在更改登录项…" : item ? hints[item] : "正在检查登录项…"}
          </p>
        )}
      </div>
      {status.state === "error" ? (
        <button type="button" className="button outline-button" onClick={() => void update()}>
          重新检查
        </button>
      ) : (
        <button
          type="button"
          role="switch"
          aria-label="开机自启"
          aria-checked={checked}
          disabled={status.state !== "ready" || item === "unsupported" || item === "unbundled"}
          onClick={() => void update(item)}
          className="flex h-6 w-10 items-center rounded-full bg-muted/50 p-0.5 aria-checked:bg-accent"
        >
          <span
            className={`size-5 rounded-full bg-paper shadow-sm transition-transform ${checked ? "translate-x-4" : ""}`}
          />
        </button>
      )}
    </div>
  );
}
