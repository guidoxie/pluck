import { Check, Feather, LoaderCircle, LockKeyhole, Option } from "lucide-react";
import { type FormEvent, useCallback, useEffect, useState } from "react";
import { ProviderFields } from "../components/ProviderFields";
import { errorMessage } from "../services/desktop";
import {
  getSettings,
  keyStatus,
  type SavedSettings,
  type Settings,
  saveSettings,
} from "../services/settings";
import { AccessStatus } from "./AccessStatus";

type SettingsState =
  | { state: "loading" }
  | { state: "error"; message: string }
  | { state: "loaded"; settings: SavedSettings };

export function SettingsWindow() {
  const [config, setConfig] = useState<SettingsState>({ state: "loading" });
  const load = useCallback(async () => {
    setConfig({ state: "loading" });
    try {
      setConfig({ state: "loaded", settings: await getSettings() });
    } catch (error) {
      setConfig({ state: "error", message: errorMessage(error) });
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <main className="h-full select-none overflow-auto bg-canvas">
      <div className="mx-auto flex min-h-full max-w-2xl flex-col">
        <header className="flex items-center gap-3.5 px-7 pt-6 pb-5">
          <div className="brand-mark">
            <Feather size={27} strokeWidth={1.7} />
          </div>
          <div className="flex-1">
            <h1 className="wordmark">Pluck</h1>
            <p className="hint mt-1">选中文本后，按快捷键翻译成中文。</p>
          </div>
          <div className="flex gap-1.5">
            <kbd>
              <Option size={14} /> Option
            </kbd>
            <kbd>D</kbd>
          </div>
        </header>
        {config.state === "loaded" ? (
          <SettingsForm initial={config.settings} />
        ) : (
          <div className="m-auto grid justify-items-center gap-4">
            {config.state === "error" ? (
              <>
                <p role="alert" className="text-warning">
                  {config.message}
                </p>
                <button className="button outline-button" type="button" onClick={load}>
                  重新读取
                </button>
              </>
            ) : (
              <p role="status">正在读取设置…</p>
            )}
          </div>
        )}
      </div>
    </main>
  );
}

type SaveStatus = { state: "idle" | "saving" | "saved" } | { state: "error"; message: string };

function SettingsForm({ initial }: { initial: SavedSettings }) {
  const [saved, setSaved] = useState(initial);
  const [values, setValues] = useState<Settings>(initial);
  const [apiKey, setApiKey] = useState<string | null>(null);
  const [status, setStatus] = useState<SaveStatus>({ state: "idle" });
  const saving = status.state === "saving";

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (saving) return;
    setStatus({ state: "saving" });
    try {
      const result = await saveSettings(values, apiKey);
      setApiKey(null);
      setSaved(result);
      setValues(result);
      setStatus({ state: "saved" });
    } catch (error) {
      setStatus({ state: "error", message: errorMessage(error) });
    }
  }

  return (
    <form className="flex flex-1 flex-col" onSubmit={submit}>
      <fieldset className="grid gap-5 px-7 pb-6" disabled={saving}>
        <ProviderFields
          values={values}
          keyStatus={keyStatus(saved, values.baseUrl)}
          apiKey={apiKey}
          onKeyChange={(key) => {
            setApiKey(key);
            setStatus({ state: "idle" });
          }}
          onChange={(changes) => {
            if ("baseUrl" in changes || "provider" in changes) setApiKey(null);
            setValues({ ...values, ...changes });
            setStatus({ state: "idle" });
          }}
        />
        <AccessStatus />
      </fieldset>
      <footer className="mt-auto flex items-center justify-between gap-4 border-line border-t px-7 py-4">
        <div aria-live="polite" className="min-w-0 text-xs">
          {status.state === "error" ? (
            <p className="wrap-anywhere text-warning">{status.message}</p>
          ) : status.state === "saved" ? (
            <p className="flex items-center gap-1.5 text-accent">
              <Check size={15} /> 设置已保存
            </p>
          ) : (
            <p className="flex items-center gap-1.5 text-muted">
              <LockKeyhole size={14} />
              {saved.configured ? "仅在触发翻译时发送选区" : "首次保存前不会发送选区"}
            </p>
          )}
        </div>
        <button type="submit" disabled={saving} className="button primary-button min-w-26">
          {saving && <LoaderCircle size={15} className="animate-spin" />}
          {saving ? "保存中…" : "保存设置"}
        </button>
      </footer>
    </form>
  );
}
