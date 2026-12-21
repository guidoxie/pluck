import { RotateCcw } from "lucide-react";
import { type KeyboardEvent, useEffect, useState } from "react";

const defaultShortcut = "Option+D";
const symbols = new Map([
  ["Control", "⌃"],
  ["Option", "⌥"],
  ["Shift", "⇧"],
  ["Command", "⌘"],
  ["Space", "空格"],
]);

export function KeyCaps({ value }: { value: string }) {
  const keys = value.split("+");
  return (
    <span className="inline-flex items-center gap-1">
      {keys.map((key) => (
        <kbd key={key} title={key}>
          {keys.length === 2 && key === "Option" ? "⌥ Option" : (symbols.get(key) ?? key)}
        </kbd>
      ))}
    </span>
  );
}

export function recordShortcut(
  event: Pick<KeyboardEvent, "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">,
) {
  const { code, ctrlKey, altKey, shiftKey, metaKey } = event;
  if (/^(Control|Alt|Shift|Meta)(Left|Right)$/.test(code)) return null;
  if (!ctrlKey && !altKey && !metaKey) {
    return { error: "请同时按住 Control、Option 或 Command。" };
  }
  // Option can produce a different character or a dead key on macOS.
  if (!/^(Key[A-Z]|Digit[0-9]|Space|F([1-9]|1[0-2]))$/.test(code)) {
    return { error: "请选择字母、数字、空格或 F1–F12。" };
  }
  const value = [
    ctrlKey && "Control",
    altKey && "Option",
    shiftKey && "Shift",
    metaKey && "Command",
    code.replace(/^(Key|Digit)/, ""),
  ]
    .filter(Boolean)
    .join("+");
  if (value === "Command+C") return { error: "Command+C 用于复制，请换一个快捷键。" };
  return { value };
}

interface Props {
  shortcut: string;
  active: boolean;
  busy: boolean;
  onChange: (value: string) => void;
}

export function ShortcutRecorder({ shortcut, active, busy, onChange }: Props) {
  const [recording, setRecording] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!recording) return;
    const cancel = () => setRecording(false);
    window.addEventListener("blur", cancel);
    return () => window.removeEventListener("blur", cancel);
  }, [recording]);

  function capture(event: KeyboardEvent<HTMLButtonElement>) {
    if (!recording || event.code === "Tab") return;
    event.preventDefault();
    if (event.repeat) return;
    if (event.code === "Escape") {
      setRecording(false);
      return;
    }
    const result = recordShortcut(event);
    if (!result) return;
    if (result.error) {
      setError(result.error);
      return;
    }
    if (result.value) onChange(result.value);
    setRecording(false);
  }

  return (
    <div className="grid grid-cols-[auto_auto] items-center gap-2 text-right">
      <button
        type="button"
        className="button text-muted text-xs"
        disabled={busy || shortcut === defaultShortcut}
        onClick={() => onChange(defaultShortcut)}
        title="恢复为 Option+D"
      >
        <RotateCcw size={13} /> 恢复默认
      </button>
      <button
        type="button"
        className="flex h-10 min-w-36 items-center justify-center rounded-lg border border-line bg-canvas px-2 text-xs hover:border-accent aria-pressed:border-accent aria-pressed:text-accent"
        aria-label={`录制划词快捷键，当前为 ${shortcut}`}
        disabled={busy}
        aria-pressed={recording}
        onClick={(event) => {
          event.currentTarget.focus();
          setError("");
          setRecording(!recording);
        }}
        onKeyDown={capture}
        onBlur={() => setRecording(false)}
      >
        {recording ? "请按组合键…" : <KeyCaps value={shortcut} />}
      </button>
      {recording ? (
        <p className="hint col-span-full" role="status">
          {error || "按 Esc 取消"}
        </p>
      ) : !active ? (
        <div className="col-span-full text-warning text-xs">
          未注册
          <button
            type="button"
            className="ml-2 text-accent underline"
            disabled={busy}
            onClick={() => onChange(shortcut)}
          >
            重试
          </button>
        </div>
      ) : null}
    </div>
  );
}
