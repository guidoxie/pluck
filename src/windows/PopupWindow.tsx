import { Check, Copy, Feather, Pin, RotateCcw, Settings, Square, X } from "lucide-react";
import { useEffect } from "react";
import { ResizeHandles } from "../components/ResizeHandles";
import { useCardActions } from "../hooks/useCardActions";
import { subscribePopup } from "../services/popup";
import { useTranslation } from "../stores/translation";
import { TranslationBody } from "./TranslationBody";

export function PopupWindow() {
  const stage = useTranslation((s) => s.stage);

  useEffect(() => subscribePopup(useTranslation.getState()), []);

  return <ResultCard key={"requestId" in stage ? stage.requestId : stage.status} />;
}

function ResultCard() {
  const stage = useTranslation((s) => s.stage);
  const pinned = useTranslation((s) => s.pinned);
  const canCopy = useTranslation((s) => s.content.length > 0);
  const { feedback, perform, startDrag } = useCardActions();
  const busy = feedback.state === "busy";
  const working = stage.status === "streaming" || stage.status === "stopping";
  const pinTitle = pinned ? "取消钉住" : "钉住";
  const source = "selection" in stage ? stage.selection.sourceApp : "";

  return (
    <main className="relative h-full p-3">
      <article className="popup-card flex h-full flex-col overflow-hidden rounded-2xl border border-line bg-paper">
        <header
          onPointerDown={startDrag}
          className="flex cursor-default select-none items-center gap-1 border-line border-b py-2 pr-2 pl-4"
        >
          <Feather size={17} className="text-accent" />
          <h1 className="ml-1 max-w-52 truncate font-semibold">
            {"selection" in stage ? stage.selection.label : "Pluck"}
          </h1>
          <span className="hint mx-2 flex-1 truncate">{source}</span>
          <button
            className="icon-button"
            type="button"
            title={pinTitle}
            aria-label={pinTitle}
            aria-pressed={pinned}
            disabled={busy}
            onClick={() => perform("pin")}
          >
            <Pin size={16} />
          </button>
          <button
            className="icon-button"
            type="button"
            title="关闭 (Esc)"
            aria-label="关闭"
            disabled={busy}
            onClick={() => perform("hide")}
          >
            <X size={17} />
          </button>
        </header>
        <TranslationBody />
        {feedback.state === "error" && (
          <p role="alert" className="max-h-14 overflow-auto px-4 pb-2 text-warning text-xs">
            {feedback.message}
          </p>
        )}
        <footer className="mt-auto flex shrink-0 select-none items-center gap-2 border-line border-t py-2 pr-5 pl-2">
          <button
            className="icon-button mr-auto"
            type="button"
            title="打开设置"
            aria-label="打开设置"
            disabled={busy}
            onClick={() => perform("settings")}
          >
            <Settings size={16} />
            {stage.status === "selection-error" && "打开设置"}
          </button>
          {working ? (
            <button
              className="button outline-button"
              type="button"
              disabled={stage.status === "stopping"}
              onClick={useTranslation.getState().stop}
            >
              <Square size={11} fill="currentColor" />{" "}
              {stage.status === "stopping" ? "停止中…" : "停止"}
            </button>
          ) : (
            "selection" in stage && (
              <button
                className="button outline-button"
                type="button"
                disabled={busy}
                onClick={() => useTranslation.getState().submit(stage)}
              >
                <RotateCcw size={14} /> 重新执行
              </button>
            )
          )}
          {"selection" in stage && (
            <button
              className="button primary-button"
              type="button"
              disabled={busy || !canCopy}
              onClick={() => perform("copy")}
            >
              {feedback.state === "copied" ? (
                <>
                  <Check size={14} /> 已复制
                </>
              ) : (
                <>
                  <Copy size={14} /> 复制
                </>
              )}
            </button>
          )}
        </footer>
      </article>
      <ResizeHandles onStart={startDrag} />
    </main>
  );
}
