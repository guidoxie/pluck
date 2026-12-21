import { Pin, Settings, Square, X } from "lucide-react";
import { useEffect } from "react";
import pluckIcon from "../assets/pluck.svg";
import { FollowUpComposer } from "../components/FollowUpComposer";
import { ResizeHandles } from "../components/ResizeHandles";
import { useCardActions } from "../hooks/useCardActions";
import { subscribePopup } from "../services/popup";
import { hasInitialDone, isWorking, lastTurn, useTranslation } from "../stores/translation";
import { TranslationBody } from "./TranslationBody";

export function PopupWindow() {
  const key = useTranslation((s) =>
    s.stage.status === "active" ? s.stage.selection.selectionId : s.stage.status,
  );

  useEffect(() => subscribePopup(useTranslation.getState()), []);

  return <ResultCard key={key} />;
}

function CardComposer() {
  const draft = useTranslation((s) => s.draft);

  return (
    <FollowUpComposer
      value={draft}
      onChange={(value) => useTranslation.getState().setDraft(value)}
      onSubmit={() => useTranslation.getState().followUp(useTranslation.getState().draft)}
    />
  );
}

function ResultCard() {
  const label = useTranslation((s) =>
    s.stage.status === "active" ? s.stage.selection.label : "Pluck",
  );
  const source = useTranslation((s) =>
    s.stage.status === "active" ? s.stage.selection.sourceApp : "",
  );
  const working = useTranslation((s) => isWorking(s.stage));
  const stopping = useTranslation(
    (s) => s.stage.status === "active" && lastTurn(s.stage.turns)?.status === "stopping",
  );
  const showComposer = useTranslation((s) => hasInitialDone(s.stage) && !isWorking(s.stage));
  const pinned = useTranslation((s) => s.pinned);
  const pinError = useTranslation((s) => s.pinError);
  const { feedback, copiedTurnId, perform, copyTurn, startDrag } = useCardActions();
  const busy = feedback.state === "busy";
  const errorBanner = feedback.state === "error" ? feedback.message : pinError;
  const pinTitle = pinned ? "取消钉住" : "钉住";

  return (
    <main className="relative h-full p-3">
      <article className="popup-card flex h-full flex-col overflow-hidden rounded-2xl border border-line bg-paper">
        <header
          onPointerDown={startDrag}
          className="flex cursor-default select-none items-center gap-0.5 border-line border-b py-1.5 pr-2 pl-3.5"
        >
          <img src={pluckIcon} alt="" draggable={false} className="size-5 shrink-0" />
          <h1 className="ml-1 max-w-48 truncate font-semibold">{label}</h1>
          <span className="hint mx-2 flex-1 truncate">{source}</span>
          <button
            className="icon-button h-7 min-w-7"
            type="button"
            title="打开设置"
            aria-label="打开设置"
            disabled={busy}
            onClick={() => perform("settings")}
          >
            <Settings size={15} />
          </button>
          <button
            className="icon-button h-7 min-w-7"
            type="button"
            title={pinTitle}
            aria-label={pinTitle}
            aria-pressed={pinned}
            disabled={busy}
            onClick={() => perform("pin")}
          >
            <Pin size={15} />
          </button>
          <button
            className="icon-button h-7 min-w-7"
            type="button"
            title="关闭 (Esc)"
            aria-label="关闭"
            disabled={busy}
            onClick={() => perform("hide")}
          >
            <X size={16} />
          </button>
        </header>
        <TranslationBody
          copiedTurnId={copiedTurnId}
          busy={busy}
          onCopyTurn={copyTurn}
          onRetryLast={useTranslation.getState().retryLast}
          onOpenSettings={() => perform("settings")}
        />
        {errorBanner && (
          <p role="alert" className="max-h-14 overflow-auto px-4 pb-2 text-warning text-xs">
            {errorBanner}
          </p>
        )}
        {working && (
          <div className="flex shrink-0 justify-end px-3.5 pt-1 pb-2.5">
            <button
              className="button outline-button h-7 px-2.5 text-xs"
              type="button"
              disabled={stopping}
              onClick={useTranslation.getState().stop}
            >
              <Square size={10} fill="currentColor" /> {stopping ? "停止中…" : "停止"}
            </button>
          </div>
        )}
        {showComposer && <CardComposer />}
      </article>
      <ResizeHandles onStart={startDrag} />
    </main>
  );
}
