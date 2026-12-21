import { newId } from "../../services/desktop";
import {
  type Action,
  agentNames,
  type KeyChanges,
  type ProviderConfig,
  type SavedSettings,
  type Settings,
} from "../../services/settings";

export interface Draft {
  values: Settings;
  keys: KeyChanges;
}

export function newAction(kind: Action["kind"]): Action {
  return {
    id: newId(),
    kind,
    label: "",
    enabled: true,
    providerId: null,
    systemPrompt: "",
    script: kind === "tool" ? "function transform(text) {\n  return text;\n}" : "",
  };
}

export function moveAction(actions: Action[], index: number, offset: -1 | 1) {
  const next = [...actions];
  const [action] = next.splice(index, 1);
  next.splice(index + offset, 0, action);
  return next;
}

export function newProvider(
  kind: ProviderConfig["kind"],
  providers: ProviderConfig[],
): ProviderConfig {
  const names = new Set(providers.map((provider) => provider.name.trim()));
  const api = kind === "openai-compatible";
  const base = api ? "OpenAI" : agentNames[kind];
  let name = base;
  for (let count = 2; names.has(name); count++) name = `${base} ${count}`;
  return {
    id: newId(),
    name,
    kind,
    command: api ? "" : kind,
    baseUrl: api ? "https://api.openai.com/v1" : "",
    model: "",
    effort: "",
    hasApiKey: false,
  };
}

export function editProvider(
  draft: Draft,
  id: string,
  patch: Partial<ProviderConfig> | null,
): Draft {
  const { values } = draft;
  const keys = new Map(draft.keys);
  if (!patch || "baseUrl" in patch) keys.delete(id);
  const providers = patch
    ? values.providers.map((item) => (item.id === id ? { ...item, ...patch } : item))
    : values.providers.filter((item) => item.id !== id);

  // Keep explicit bindings invalid. Silently falling back would send the text elsewhere.
  const defaultProviderId =
    !patch && values.defaultProviderId === id ? null : values.defaultProviderId;
  return { values: { ...values, providers, defaultProviderId }, keys };
}

export type Trial =
  { kind: "blocked"; message: string } | { kind: "ready"; action: Action; button: string };

export function prepareTrial(action: Action, draft: Draft, saved: Settings): Trial {
  if (action.kind === "tool") return { kind: "ready", action, button: "本机试运行" };
  const id = action.providerId ?? draft.values.defaultProviderId;
  const provider = draft.values.providers.find((item) => item.id === id);
  if (!provider) {
    return {
      kind: "blocked",
      message: action.providerId
        ? "指定的服务已失效，请重新选择。"
        : "请先选择模型服务或设置默认服务。",
    };
  }
  const current = saved.providers.find((item) => item.id === provider.id);
  if (
    !current ||
    current.name !== provider.name ||
    current.command !== provider.command ||
    current.baseUrl !== provider.baseUrl ||
    current.kind !== provider.kind ||
    current.model !== provider.model ||
    current.effort !== provider.effort ||
    draft.keys.has(provider.id)
  ) {
    return { kind: "blocked", message: "请先保存模型服务的更改。" };
  }
  // Pin the displayed recipient even when the user is previewing an unsaved default.
  return {
    kind: "ready",
    action: { ...action, providerId: current.id },
    button: `发送至 ${current.name} 试运行`,
  };
}

export interface EditorState {
  saved: SavedSettings;
  draft: Draft;
}

// Keep a clean draft referentially equal to saved. Pending edits and API keys
// belong to the other tabs and must survive an immediate shortcut change.
export function mergeShortcut({ saved, draft }: EditorState, shortcut: string): EditorState {
  const next = { ...saved, shortcut, shortcutActive: true };
  return { saved: next, draft: draft.values === saved ? { ...draft, values: next } : draft };
}

export function bundleIdKey(id: string): string {
  return id.trim().toLowerCase();
}

export function dedupeBlacklist(list: string[]): string[] {
  const seen = new Set<string>();
  const next: string[] = [];
  for (const raw of list) {
    const id = raw.trim();
    if (!id) continue;
    const key = bundleIdKey(id);
    if (seen.has(key)) continue;
    seen.add(key);
    next.push(id);
  }
  return next;
}

export function removeBlacklistApp(current: string[], target: string): string[] {
  const key = bundleIdKey(target);
  return current.filter((item) => bundleIdKey(item) !== key);
}

// The toolbar writes just one new app. Never reload over an unsaved prompt,
// provider credential or an intentional removal from the draft blacklist.
export function mergeDisabledApp({ saved, draft }: EditorState, id: string): EditorState {
  const key = bundleIdKey(id);
  const contains = (list: string[]) => list.some((item) => bundleIdKey(item) === key);
  if (contains(saved.blacklist)) return { saved, draft };
  const next = { ...saved, blacklist: [...saved.blacklist, id] };
  const values =
    draft.values === saved
      ? next
      : contains(draft.values.blacklist)
        ? draft.values
        : { ...draft.values, blacklist: [...draft.values.blacklist, id] };
  return { saved: next, draft: { ...draft, values } };
}
