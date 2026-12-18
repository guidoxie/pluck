import { ArrowUpRight, CircleAlert, CircleCheck, CirclePersonArmsSpread } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage, openAccessibility } from "../services/desktop";
import { getStatus } from "../services/settings";

type Status =
  | { state: "checking" | "opening" }
  | { state: "ready"; trusted: boolean; shortcutError: string | null }
  | { state: "error"; message: string };

export function AccessStatus() {
  const [status, setStatus] = useState<Status>({ state: "checking" });
  const revision = useRef(0);
  const refresh = useCallback(async () => {
    const id = ++revision.current;
    try {
      const result = await getStatus();
      if (id === revision.current) setStatus({ state: "ready", ...result });
    } catch (error) {
      if (id === revision.current) setStatus({ state: "error", message: errorMessage(error) });
    }
  }, []);

  useEffect(() => {
    void refresh();
    window.addEventListener("focus", refresh);
    return () => {
      revision.current++;
      window.removeEventListener("focus", refresh);
    };
  }, [refresh]);

  async function authorize() {
    const id = ++revision.current;
    setStatus({ state: "opening" });
    try {
      await openAccessibility();
      if (id === revision.current) await refresh();
    } catch (error) {
      if (id === revision.current) setStatus({ state: "error", message: errorMessage(error) });
    }
  }

  return (
    <div className="max-w-40 text-xs">
      {status.state === "ready" ? (
        status.trusted ? (
          <span className="flex items-center gap-1.5 text-accent">
            <CircleCheck size={15} /> 辅助功能已授权
          </span>
        ) : (
          <button
            className="button outline-button text-accent"
            type="button"
            title="打开“系统设置 → 隐私与安全性 → 辅助功能”，允许 Pluck 读取选区。"
            onClick={authorize}
          >
            <CirclePersonArmsSpread size={15} /> 授权辅助功能 <ArrowUpRight size={13} />
          </button>
        )
      ) : status.state === "error" ? (
        <button className="button outline-button" type="button" onClick={refresh}>
          重新检查权限
        </button>
      ) : (
        <span className="hint">{status.state === "opening" ? "打开中…" : "检查权限中…"}</span>
      )}
      {((status.state === "ready" && status.shortcutError) || status.state === "error") && (
        <p
          role="alert"
          className="mt-1 flex max-h-16 items-start gap-1.5 overflow-auto text-warning"
        >
          <CircleAlert size={15} className="shrink-0" />
          {status.state === "error" ? status.message : status.shortcutError}
        </p>
      )}
    </div>
  );
}
