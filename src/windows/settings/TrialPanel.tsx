import { LoaderCircle, Play, Square } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { TranslationText } from "../../components/Markdown";
import { errorMessage, newId } from "../../services/desktop";
import { type Action, cancelTestAction, testAction } from "../../services/settings";
import type { Trial } from "./draft";

type TrialResultProps = { kind: Action["kind"]; text: string };

type Stage =
  | { state: "idle" | "stopping" | "stopped" }
  | { state: "running"; label: string; stopError?: string }
  | { state: "error"; text: string }
  | ({ state: "done" } & TrialResultProps);

export function TrialResult({ kind, text }: TrialResultProps) {
  const content = text || "（空结果）";
  return (
    <div className="max-h-52 select-text overflow-auto rounded-lg bg-accent/5 p-3">
      {kind === "ai" ? (
        <TranslationText text={content} />
      ) : (
        <p className="whitespace-pre-wrap">{content}</p>
      )}
    </div>
  );
}

export function createTrialSession(setStage: (stage: Stage) => void) {
  let active: { id: string; label: string; stopping: boolean } | null = null;

  function dispose() {
    const id = active?.id;
    active = null;
    if (id) cancelTestAction(id).catch((error) => console.warn(errorMessage(error)));
  }

  async function run(trial: Trial, sample: string) {
    if (!sample.trim() || trial.kind === "blocked" || active) return;
    const request = { id: newId(), label: trial.button, stopping: false };
    active = request;
    setStage({ state: "running", label: request.label });
    try {
      const text = await testAction(request.id, trial.action, sample);
      if (active === request) setStage({ state: "done", kind: trial.action.kind, text });
    } catch (error) {
      if (active === request) setStage({ state: "error", text: errorMessage(error) });
    } finally {
      if (active === request) active = null;
    }
  }

  async function stop() {
    const request = active;
    if (!request || request.stopping) return;
    request.stopping = true;
    setStage({ state: "stopping" });
    try {
      await cancelTestAction(request.id);
      if (active !== request) return;
      active = null;
      setStage({ state: "stopped" });
    } catch (error) {
      if (active !== request) return;
      request.stopping = false;
      setStage({
        state: "running",
        label: request.label,
        stopError: `停止失败。${errorMessage(error)}`,
      });
    }
  }

  return { run, stop, dispose };
}

export function TrialPanel({ trial }: { trial: Trial }) {
  const [sample, setSample] = useState("");
  const [stage, setStage] = useState<Stage>({ state: "idle" });
  const [session] = useState(() => createTrialSession(setStage));
  const output = useRef<HTMLDivElement>(null);
  const busy = stage.state === "running" || stage.state === "stopping";
  const stopError = stage.state === "running" ? stage.stopError : undefined;
  const error = stage.state === "error" ? stage.text : stopError;

  useEffect(() => session.dispose, [session]);

  useEffect(() => {
    if (stage.state === "done" || error) {
      output.current?.scrollIntoView({ block: "nearest" });
    }
  }, [stage.state, error]);

  return (
    <section className="grid min-w-0 gap-2 border-line border-t pt-3">
      <div className="flex min-w-0 items-center justify-between gap-3">
        <label className="shrink-0 font-semibold" htmlFor="trial-sample">
          样例文字
        </label>
        {busy ? (
          <span className="flex min-w-0 items-center gap-2 text-xs text-muted">
            <LoaderCircle className="shrink-0 animate-spin" size={14} />
            <span className="truncate">{stage.state === "running" ? stage.label : "停止中…"}</span>
            <button
              type="button"
              className="button outline-button"
              onClick={session.stop}
              disabled={stage.state === "stopping"}
            >
              <Square size={13} /> {stopError ? "重试停止" : "停止"}
            </button>
          </span>
        ) : trial.kind === "ready" ? (
          <button
            type="button"
            className="button outline-button h-auto! min-h-8 max-w-[80%] py-1 text-xs text-accent"
            disabled={!sample.trim()}
            onClick={() => session.run(trial, sample)}
          >
            <Play className="shrink-0" size={13} />
            {trial.button}
          </button>
        ) : (
          <span className="hint flex min-h-8 items-center text-warning!">{trial.message}</span>
        )}
      </div>
      <textarea
        className="h-18 min-h-16 [@media(max-height:580px)]:h-16 min-w-0 resize-y select-text rounded-lg border border-line bg-canvas p-3 leading-5 focus-visible:outline-accent"
        id="trial-sample"
        placeholder="手动输入样例，试运行当前编辑的动作"
        spellCheck={false}
        disabled={busy}
        value={sample}
        onChange={(event) => {
          setSample(event.currentTarget.value);
          setStage({ state: "idle" });
        }}
      />
      <div ref={output} aria-live="polite" className="min-w-0 empty:hidden">
        {error && <p className="select-text text-xs text-warning">{error}</p>}
        {stage.state === "stopped" && <p className="hint">已停止试运行</p>}
        {stage.state === "done" && (
          <>
            <h3 className="mb-1 font-medium">上次试运行结果</h3>
            <TrialResult kind={stage.kind} text={stage.text} />
          </>
        )}
      </div>
    </section>
  );
}
