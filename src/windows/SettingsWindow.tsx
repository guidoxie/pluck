import { Check, Feather, ListChecks, LoaderCircle, Network, Option, Shield } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../services/desktop";
import {
  getSettings,
  onAppDisabled,
  onProviderNeeded,
  onWindowError,
  type SavedSettings,
  saveSettings,
} from "../services/settings";
import { AccessStatus } from "./AccessStatus";
import { Actions } from "./settings/Actions";
import { Blacklist } from "./settings/Blacklist";
import { type Draft, type EditorState, mergeDisabledApp } from "./settings/draft";
import { Providers } from "./settings/Providers";

type SettingsState =
  | { state: "loading" }
  | { state: "error"; message: string }
  | { state: "loaded"; settings: SavedSettings };

const tabs = [
  { id: "actions", label: "动作", icon: ListChecks },
  { id: "providers", label: "模型服务", icon: Network },
  { id: "blacklist", label: "应用黑名单", icon: Shield },
] as const;

type Tab = (typeof tabs)[number]["id"];

export function SettingsWindow() {
  const [config, setConfig] = useState<SettingsState>({ state: "loading" });
  const [actionId, selectAction] = useState("");
  const [tab, setTab] = useState<Tab>("actions");
  const [notice, setNotice] = useState("");
  const revision = useRef(0);
  const load = useCallback(async () => {
    const id = ++revision.current;
    setConfig({ state: "loading" });
    try {
      const settings = await getSettings();
      if (id === revision.current) setConfig({ state: "loaded", settings });
    } catch (error) {
      if (id === revision.current) setConfig({ state: "error", message: errorMessage(error) });
    }
  }, []);

  useEffect(() => {
    void load();
    const releaseError = onWindowError(setNotice);
    const release = onProviderNeeded((id) => {
      if (id) {
        selectAction(id);
        setTab("actions");
        setNotice("此动作指定的模型服务已失效。请重新选择服务，保存后重新划词。");
        return;
      }
      setTab("providers");
      setNotice("请先配置模型服务，保存后重新划词。");
    }, setNotice);
    return () => {
      revision.current++;
      releaseError();
      release();
    };
  }, [load]);

  return (
    <main className="mx-auto flex h-full select-none flex-col bg-canvas">
      <header className="flex items-center justify-between gap-3 border-line border-b px-5 py-3">
        <div className="flex items-center gap-2.5">
          <div className="brand-mark size-9! rounded-[11px]!">
            <Feather size={21} strokeWidth={1.7} />
          </div>
          <h1 className="wordmark">Pluck</h1>
        </div>
        <nav className="flex rounded-[10px] bg-track p-[3px]" aria-label="设置">
          {tabs.map(({ id, label, icon: Icon }) => (
            <button
              type="button"
              key={id}
              aria-pressed={tab === id}
              className="button text-muted hover:text-ink aria-pressed:bg-paper aria-pressed:text-accent aria-pressed:shadow-sm"
              onClick={() => {
                setNotice("");
                setTab(id);
              }}
            >
              <Icon size={15} />
              {label}
            </button>
          ))}
        </nav>
        <AccessStatus />
      </header>
      {notice && (
        <p role="status" className="border-line border-b bg-accent/10 px-5 py-2 text-accent">
          {notice}
        </p>
      )}
      {config.state === "loaded" ? (
        <SettingsEditor
          initial={config.settings}
          actionId={actionId}
          selectAction={selectAction}
          tab={tab}
          onSaved={() => setNotice("")}
        />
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
    </main>
  );
}

type SaveStatus = { state: "idle" | "saving" | "saved" } | { state: "error"; message: string };
interface EditorProps {
  initial: SavedSettings;
  actionId: string;
  selectAction: (id: string) => void;
  tab: Tab;
  onSaved: () => void;
}

function SettingsEditor({ initial, actionId, selectAction, tab, onSaved }: EditorProps) {
  const [{ saved, draft }, setEditor] = useState<EditorState>({
    saved: initial,
    draft: { values: initial, keys: new Map() },
  });
  const [status, setStatus] = useState<SaveStatus>({ state: "idle" });
  const [providerId, selectProvider] = useState("");
  const saving = status.state === "saving";
  const changed = draft.values !== saved || draft.keys.size > 0;

  useEffect(
    () =>
      onAppDisabled(
        (id) => setEditor((state) => mergeDisabledApp(state, id)),
        (message) => setStatus({ state: "error", message }),
      ),
    [],
  );

  function edit(next: Draft) {
    setEditor({ saved, draft: next });
    setStatus({ state: "idle" });
  }

  async function submit() {
    if (saving || !changed) return;
    setStatus({ state: "saving" });
    try {
      const result = await saveSettings(draft.values, draft.keys, saved.blacklist);
      setEditor({ saved: result, draft: { values: result, keys: new Map() } });
      setStatus({ state: "saved" });
      onSaved();
    } catch (error) {
      setStatus({ state: "error", message: errorMessage(error) });
    }
  }

  return (
    <>
      <fieldset disabled={saving} className="flex min-h-0 min-w-0 flex-1">
        {tab === "actions" ? (
          <Actions
            draft={draft}
            saved={saved}
            id={actionId}
            select={selectAction}
            onChange={(actions) => edit({ ...draft, values: { ...draft.values, actions } })}
          />
        ) : tab === "providers" ? (
          <Providers
            draft={draft}
            saved={saved}
            id={providerId}
            select={selectProvider}
            onChange={edit}
          />
        ) : (
          <Blacklist
            values={draft.values.blacklist}
            onChange={(blacklist) => edit({ ...draft, values: { ...draft.values, blacklist } })}
          />
        )}
      </fieldset>
      <footer className="flex items-center justify-between gap-4 border-line border-t px-5 py-3">
        <div aria-live="polite" className="min-w-0 text-xs">
          {status.state === "error" ? (
            <p className="max-h-20 overflow-auto text-warning">{status.message}</p>
          ) : status.state === "saved" ? (
            <p className="flex items-center gap-1.5 text-accent">
              <Check size={15} /> 设置已保存
            </p>
          ) : (
            <p className="flex items-center gap-1.5 text-muted">
              选中文字后按{" "}
              <kbd>
                <Option size={13} /> Option
              </kbd>
              <kbd>D</kbd> 调出划词浮条
            </p>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {changed && (
            <button
              type="button"
              className="button text-muted hover:bg-track"
              disabled={saving}
              onClick={() => edit({ values: saved, keys: new Map() })}
            >
              撤销所有更改
            </button>
          )}
          <button
            type="button"
            disabled={saving || !changed}
            onClick={submit}
            className="button primary-button min-w-23"
          >
            {saving && <LoaderCircle size={15} className="animate-spin" />}
            {saving ? "保存中…" : "保存设置"}
          </button>
        </div>
      </footer>
    </>
  );
}
