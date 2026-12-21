import { ArrowUp } from "lucide-react";
import { useLayoutEffect, useRef } from "react";

interface Props {
  value: string;
  onChange: (value: string) => void;
  onSubmit: () => void;
}

export function FollowUpComposer({ value, onChange, onSubmit }: Props) {
  const textarea = useRef<HTMLTextAreaElement>(null);
  const canSend = value.trim().length > 0;

  useLayoutEffect(() => {
    const el = textarea.current;
    if (!el) return;
    el.style.height = "auto";
    if (value) {
      el.style.height = `${Math.min(el.scrollHeight, 80)}px`;
    }
  }, [value]);

  return (
    <div className="shrink-0 px-4 pt-1 pb-3.5">
      <div className="flex items-end gap-2 rounded-xl border border-line bg-paper py-1.5 pr-1.5 pl-3 transition-shadow focus-within:border-accent focus-within:ring-2 focus-within:ring-accent/15">
        <textarea
          ref={textarea}
          rows={1}
          value={value}
          placeholder="继续提问"
          aria-label="继续提问"
          className="composer-input max-h-20 min-h-7 flex-1 resize-none select-text border-0 bg-transparent py-1 text-[13px] leading-5 placeholder:text-muted/75"
          onChange={(event) => onChange(event.currentTarget.value)}
          onKeyDown={(event) => {
            if (
              event.key === "Enter" &&
              !event.shiftKey &&
              !event.nativeEvent.isComposing &&
              event.keyCode !== 229
            ) {
              event.preventDefault();
              if (canSend) onSubmit();
            }
          }}
        />
        <button
          type="button"
          title="发送 (Enter)"
          aria-label="发送"
          disabled={!canSend}
          onClick={onSubmit}
          className={`grid size-7 shrink-0 place-items-center rounded-full transition-colors ${
            canSend ? "primary-button" : "bg-track text-muted"
          }`}
        >
          <ArrowUp size={15} />
        </button>
      </div>
    </div>
  );
}
