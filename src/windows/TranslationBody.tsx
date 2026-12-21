import {
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  LoaderCircle,
  RotateCcw,
  Settings,
  TextCursorInput,
} from "lucide-react";
import { memo, useLayoutEffect, useRef, useState } from "react";
import { TranslationText } from "../components/Markdown";
import { isWorking, lastTurn, type Turn, useTranslation } from "../stores/translation";

interface Props {
  copiedTurnId: string | null;
  busy: boolean;
  onCopyTurn: (turnId: string, text: string) => void;
  onRetryLast: () => void;
  onOpenSettings: () => void;
}

const TurnItem = memo(function TurnItem({
  turn,
  kind,
  isLast,
  working,
  busy,
  copied,
  onCopy,
  onRetry,
}: {
  turn: Turn;
  kind: "ai" | "tool";
  isLast: boolean;
  working: boolean;
  busy: boolean;
  copied: boolean;
  onCopy: (turnId: string, text: string) => void;
  onRetry: () => void;
}) {
  const finished = turn.status !== "streaming" && turn.status !== "stopping";
  const showCopy = finished && turn.content.length > 0;
  const showRetry = isLast && finished && !working;

  return (
    <section className={turn.question !== null ? "mt-3 border-line border-t pt-3" : ""}>
      {turn.question !== null && (
        <div className="mb-2.5 flex justify-end">
          <p className="max-w-[88%] select-text whitespace-pre-wrap rounded-xl bg-track/80 px-3 py-1.5 text-[13px] leading-5 text-ink">
            {turn.question}
          </p>
        </div>
      )}
      {turn.content &&
        (kind === "tool" ? (
          <pre className="select-text overflow-auto whitespace-pre rounded-lg bg-canvas p-3 font-mono text-[13px] leading-5">
            {turn.content}
          </pre>
        ) : (
          <TranslationText text={turn.content} />
        ))}
      {turn.status === "streaming" && !turn.content && (
        <p role="status" className="flex items-center gap-1.5 text-accent">
          <LoaderCircle size={15} className="animate-spin" /> 正在处理…
        </p>
      )}
      {turn.status === "error" && (
        <p role="alert" className="mt-2 select-text text-warning">
          {turn.error}
        </p>
      )}
      {turn.status === "stopped" && <p className="hint mt-2">已停止执行</p>}
      {(showCopy || showRetry) && (
        <div className="mt-1.5 flex items-center gap-0.5 text-muted">
          {showCopy && (
            <button
              type="button"
              className="grid size-7 place-items-center rounded-md hover:bg-track hover:text-ink"
              title={copied ? "已复制" : "复制"}
              aria-label={copied ? "已复制" : "复制"}
              disabled={busy}
              onClick={() => onCopy(turn.id, turn.content)}
            >
              {copied ? <Check size={14} className="text-accent" /> : <Copy size={14} />}
            </button>
          )}
          {showRetry && (
            <button
              type="button"
              className="grid size-7 place-items-center rounded-md hover:bg-track hover:text-ink"
              title={turn.question !== null ? "重试" : "重新执行"}
              aria-label={turn.question !== null ? "重试" : "重新执行"}
              disabled={busy}
              onClick={onRetry}
            >
              <RotateCcw size={14} />
            </button>
          )}
        </div>
      )}
    </section>
  );
});

export function TranslationBody({
  copiedTurnId,
  busy,
  onCopyTurn,
  onRetryLast,
  onOpenSettings,
}: Props) {
  const stage = useTranslation((s) => s.stage);
  const [expanded, setExpanded] = useState(false);
  const bottom = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const previousTurnCount = useRef(0);

  const turnCount = stage.status === "active" ? stage.turns.length : 0;
  const last = stage.status === "active" ? lastTurn(stage.turns) : undefined;
  const lastContent = last?.content ?? "";
  const lastStatus = last?.status ?? "";
  const working = isWorking(stage);

  useLayoutEffect(() => {
    if (stage.status !== "active" || stage.selection.kind !== "ai") return;
    if (turnCount > previousTurnCount.current) {
      follow.current = true;
    }
    previousTurnCount.current = turnCount;
    if (follow.current && (lastContent || turnCount > 1 || lastStatus === "error")) {
      bottom.current?.scrollIntoView({ block: "nearest" });
    }
  }, [stage, turnCount, lastContent, lastStatus]);

  if (stage.status === "idle" || stage.status === "selection-error") {
    return (
      <div className="m-auto flex flex-col items-center gap-3 p-6 text-center text-muted">
        <TextCursorInput size={26} />
        <p role="status">
          {stage.status === "idle" ? "选中文字后按划词快捷键选择动作" : stage.message}
        </p>
        {stage.status === "selection-error" && (
          <button
            type="button"
            className="button outline-button text-ink"
            disabled={busy}
            onClick={onOpenSettings}
          >
            <Settings size={14} /> 打开设置
          </button>
        )}
      </div>
    );
  }

  return (
    <div
      className="flex-1 overflow-auto px-4 pt-3 pb-2"
      onScroll={({ currentTarget: view }) => {
        follow.current = view.scrollHeight - view.clientHeight - view.scrollTop < 20;
      }}
    >
      <button
        type="button"
        aria-expanded={expanded}
        onClick={() => setExpanded((value) => !value)}
        className="mb-2.5 flex w-full items-start gap-1 border-accent/50 border-l-2 pl-2 text-left text-muted text-xs leading-5 hover:text-ink"
      >
        {expanded ? (
          <ChevronDown size={14} className="mt-0.5 shrink-0" />
        ) : (
          <ChevronRight size={14} className="mt-0.5 shrink-0" />
        )}
        <span className={expanded ? "select-text whitespace-pre-wrap" : "line-clamp-1"}>
          {stage.selection.text}
        </span>
      </button>
      {stage.turns.map((turn, index) => (
        <TurnItem
          key={turn.id}
          turn={turn}
          kind={stage.selection.kind}
          isLast={index === stage.turns.length - 1}
          working={working}
          busy={busy}
          copied={copiedTurnId === turn.id}
          onCopy={onCopyTurn}
          onRetry={onRetryLast}
        />
      ))}
      <div ref={bottom} />
    </div>
  );
}
