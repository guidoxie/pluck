import { LoaderCircle, TextCursorInput } from "lucide-react";
import { useLayoutEffect, useRef } from "react";
import { TranslationText } from "../components/Markdown";
import { useTranslation } from "../stores/translation";

export function TranslationBody() {
  const stage = useTranslation((s) => s.stage);
  const content = useTranslation((s) => s.content);
  const bottom = useRef<HTMLDivElement>(null);
  const follow = useRef(true);

  useLayoutEffect(() => {
    if (content && "selection" in stage && stage.selection.kind === "ai" && follow.current)
      bottom.current?.scrollIntoView({ block: "nearest" });
  }, [content, stage]);

  if (stage.status === "idle" || stage.status === "selection-error") {
    return (
      <div className="m-auto flex flex-col items-center gap-3 p-6 text-center text-muted">
        <TextCursorInput size={26} />
        <p role="status">{stage.status === "idle" ? "选中文字后按 ⌥D 选择动作" : stage.message}</p>
      </div>
    );
  }

  return (
    <div
      className="flex-1 overflow-auto px-4 py-3"
      onScroll={({ currentTarget: view }) => {
        follow.current = view.scrollHeight - view.clientHeight - view.scrollTop < 20;
      }}
    >
      <blockquote className="mb-3 line-clamp-2 border-accent/50 border-l-2 pl-2 text-muted text-xs leading-5">
        {stage.selection.text}
      </blockquote>
      {content &&
        (stage.selection.kind === "tool" ? (
          <pre className="select-text overflow-auto whitespace-pre rounded-lg bg-canvas p-3 font-mono text-[13px] leading-5">
            {content}
          </pre>
        ) : (
          <TranslationText text={content} />
        ))}
      {stage.status === "streaming" && !content && (
        <p role="status" className="flex items-center gap-1.5 text-accent">
          <LoaderCircle size={15} className="animate-spin" /> 正在处理…
        </p>
      )}
      {stage.status === "error" && (
        <p role="alert" className="mt-2 select-text text-warning">
          {stage.message}
        </p>
      )}
      {stage.status === "stopped" && <p className="hint mt-2">已停止执行</p>}
      <div ref={bottom} />
    </div>
  );
}
