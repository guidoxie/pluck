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
    if (content && follow.current) bottom.current?.scrollIntoView({ block: "nearest" });
  }, [content]);

  if (stage.status === "idle" || stage.status === "selection-error") {
    return (
      <div className="m-auto flex flex-col items-center gap-3 p-6 text-center text-muted">
        <TextCursorInput size={26} />
        <p role="status">{stage.status === "idle" ? "选中文本后按 ⌥ D 翻译" : stage.message}</p>
      </div>
    );
  }

  if (stage.status === "preview") {
    return (
      <section className="flex min-h-0 flex-1 flex-col gap-2 px-4 py-3">
        <p role="status" className="text-warning">
          无法确认选区。请核对下方内容，确认后才会发送给模型服务。
        </p>
        <pre className="flex-1 overflow-auto whitespace-pre-wrap rounded-lg border border-line bg-canvas p-2.5 font-mono text-xs leading-5">
          {stage.selection.text}
        </pre>
      </section>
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
      {content && <TranslationText text={content} />}
      {stage.status === "streaming" && !content && (
        <p role="status" className="flex items-center gap-1.5 text-accent">
          <LoaderCircle size={15} className="animate-spin" /> 正在翻译…
        </p>
      )}
      {stage.status === "error" && (
        <p role="alert" className="mt-2 select-text text-warning">
          {stage.message}
        </p>
      )}
      {stage.status === "stopped" && <p className="hint mt-2">翻译已停止</p>}
      <div ref={bottom} />
    </div>
  );
}
