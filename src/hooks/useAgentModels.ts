import { useEffect, useState } from "react";
import { type AgentModel, cancelAgentModels, listAgentModels } from "../services/agentModels";
import { errorMessage, newId } from "../services/desktop";
import type { ProviderConfig } from "../services/settings";

type State =
  { status: "idle" | "loading" } | { status: "ready" } | { status: "error"; message: string };

export type ModelCatalog = State & { models: AgentModel[]; refresh: () => void };

export function useAgentModels(current?: ProviderConfig, saved?: ProviderConfig): ModelCatalog {
  const [revision, setRevision] = useState(0);
  const refresh = () => setRevision((value) => value + 1);
  const kind = current?.kind;
  const command = current?.command.trim();
  const allowed =
    kind &&
    kind !== "openai-compatible" &&
    command &&
    (command === kind || command === saved?.command);
  const key = allowed ? JSON.stringify([current?.id, kind, command]) : null;
  const [result, setResult] = useState<{
    key: string;
    revision: number;
    models: AgentModel[];
    value: State;
  }>();

  useEffect(() => {
    if (!key || !kind || kind === "openai-compatible" || !command) return;
    let active = true;
    let pending = false;
    const id = newId();
    // Skip transient edits and React's initial setup/cleanup pass.
    const timer = window.setTimeout(async () => {
      pending = true;
      try {
        const models = await listAgentModels(kind, command, id);
        if (active) setResult({ key, revision, models, value: { status: "ready" } });
      } catch (error) {
        if (active) {
          setResult((previous) => ({
            key,
            revision,
            models: previous?.key === key ? previous.models : [],
            value: { status: "error", message: errorMessage(error) },
          }));
        }
      } finally {
        pending = false;
      }
    }, 100);
    return () => {
      active = false;
      window.clearTimeout(timer);
      if (pending) {
        // Rust also enforces a deadline and reaps the process if cancellation fails.
        cancelAgentModels(id).catch((error) => console.warn(errorMessage(error)));
      }
    };
  }, [key, kind, command, revision]);

  if (!key) return { status: "idle", refresh, models: [] };
  if (result?.key !== key) return { status: "loading", refresh, models: [] };
  if (result.revision !== revision) return { status: "loading", refresh, models: result.models };
  return { ...result.value, refresh, models: result.models };
}
