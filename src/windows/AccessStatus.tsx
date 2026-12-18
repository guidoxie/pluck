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
    setStatus({ state: "opening" });
    try {
      await openAccessibility();
      await refresh();
    } catch (error) {
      setStatus({ state: "error", message: errorMessage(error) });
    }
  }

  return (
    <div className="grid gap-2">
      <div className="sheet flex items-center gap-3 px-4 py-3.5">
        <CirclePersonArmsSpread size={24} className="text-accent" />
        <div className="flex-1">
          <h2 className="font-semibold">辅助功能权限</h2>
          <p className="hint mt-0.5">允许 Pluck 读取其他应用中选中的文本。</p>
        </div>
        {status.state === "ready" ? (
          status.trusted ? (
            <span className="flex items-center gap-1.5 text-accent">
              <CircleCheck size={16} /> 已授权
            </span>
          ) : (
            <button className="button outline-button" type="button" onClick={authorize}>
              前往授权 <ArrowUpRight size={14} />
            </button>
          )
        ) : status.state === "error" ? (
          <button className="button outline-button" type="button" onClick={refresh}>
            重新检查
          </button>
        ) : (
          <span className="hint">{status.state === "opening" ? "打开中…" : "检查中…"}</span>
        )}
      </div>
      {((status.state === "ready" && status.shortcutError) || status.state === "error") && (
        <p role="alert" className="flex items-center gap-1.5 text-warning">
          <CircleAlert size={15} />{" "}
          {status.state === "error" ? status.message : status.shortcutError}
        </p>
      )}
    </div>
  );
}
