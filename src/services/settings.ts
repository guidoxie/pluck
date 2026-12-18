import { invoke } from "@tauri-apps/api/core";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { errorMessage, isRecord } from "./desktop";

export interface ProviderConfig {
  id: string;
  name: string;
  kind: "claude" | "openai-compatible";
  command: string;
  baseUrl: string;
  model: string;
  hasApiKey: boolean;
}

export interface Action {
  id: string;
  label: string;
  kind: "ai" | "tool";
  enabled: boolean;
  systemPrompt: string;
  providerId: string | null;
  script: string;
}

export interface Settings {
  providers: ProviderConfig[];
  defaultProviderId: string | null;
  actions: Action[];
  blacklist: string[];
}

export interface SavedSettings extends Settings {
  presets: Action[];
}

// Unchanged keys never leave Keychain. Only explicit replacements and removals travel over IPC.
export type KeyChanges = ReadonlyMap<string, string | null>;

function parseProvider(value: unknown): ProviderConfig {
  if (isRecord(value)) {
    const { id, name, kind, command, baseUrl, model, hasApiKey } = value;
    if (
      typeof id === "string" &&
      typeof name === "string" &&
      (kind === "claude" || kind === "openai-compatible") &&
      typeof command === "string" &&
      typeof baseUrl === "string" &&
      typeof model === "string" &&
      typeof hasApiKey === "boolean"
    ) {
      return { id, name, kind, command, baseUrl, model, hasApiKey };
    }
  }
  throw new Error("无法识别模型服务设置。");
}

function parseAction(value: unknown): Action {
  if (isRecord(value)) {
    const { id, label, kind, enabled, systemPrompt, providerId, script } = value;
    if (
      typeof id === "string" &&
      typeof label === "string" &&
      (kind === "ai" || kind === "tool") &&
      typeof enabled === "boolean" &&
      typeof systemPrompt === "string" &&
      (providerId === null || typeof providerId === "string") &&
      typeof script === "string"
    ) {
      return { id, label, kind, enabled, systemPrompt, providerId, script };
    }
  }
  throw new Error("无法识别动作设置。");
}

function parseSettings(value: unknown): SavedSettings {
  if (
    isRecord(value) &&
    Array.isArray(value.providers) &&
    (value.defaultProviderId === null || typeof value.defaultProviderId === "string") &&
    Array.isArray(value.actions) &&
    Array.isArray(value.presets) &&
    Array.isArray(value.blacklist) &&
    value.blacklist.every((item: unknown) => typeof item === "string")
  ) {
    return {
      providers: value.providers.map(parseProvider),
      defaultProviderId: value.defaultProviderId,
      actions: value.actions.map(parseAction),
      presets: value.presets.map(parseAction),
      blacklist: value.blacklist,
    };
  }
  throw new Error("无法识别 Pluck 设置。");
}

export async function getSettings() {
  return parseSettings(await invoke<unknown>("get_settings"));
}

export function keyStatus(saved: ProviderConfig | undefined, baseUrl: string) {
  if (!saved?.hasApiKey) return "none";
  return baseUrl.trim().replace(/\/+$/, "") === saved.baseUrl ? "saved" : "different-address";
}

export async function saveSettings(draft: Settings, changes: KeyChanges, knownBlacklist: string[]) {
  const { providers, defaultProviderId, actions, blacklist } = draft;
  const settings = {
    providers: providers.map(parseProvider),
    defaultProviderId,
    actions: actions.map(parseAction),
    blacklist: blacklist.filter((item) => item.trim()),
  };
  const keys = new Map<string, string | null>();
  for (const { id, name, kind } of providers) {
    const key = changes.get(id);
    if (kind !== "openai-compatible" || key === undefined) continue;
    if (key !== null && !key.trim()) throw new Error(`「${name}」的密钥不能为空。`);
    keys.set(id, key?.trim() ?? null);
  }
  const apiKeys = Object.fromEntries(keys);
  return parseSettings(
    await invoke<unknown>("save_settings", { settings, apiKeys, knownBlacklist }),
  );
}

export async function testAction(requestId: string, action: Action, text: string) {
  const parsed = parseAction(action);
  await invoke<void>("reserve_trial", { requestId });
  const value = await invoke<unknown>("test_action", {
    requestId,
    action: parsed,
    text,
  });
  if (typeof value !== "string") throw new Error("无法识别试运行结果。");
  return value;
}

export const cancelTestAction = (requestId: string) =>
  invoke<void>("cancel_test_action", { requestId });

export function onWindowError(show: (message: string) => void) {
  return listenSettings(
    "pluck:window-error",
    (payload) => {
      if (isRecord(payload) && typeof payload.message === "string") show(payload.message);
    },
    show,
  );
}

export function onProviderNeeded(
  show: (actionId: string | null) => void,
  onError: (message: string) => void,
) {
  return listenSettings(
    "pluck:provider-needed",
    (payload) => {
      if (
        isRecord(payload) &&
        (typeof payload.actionId === "string" || payload.actionId === null)
      ) {
        show(payload.actionId);
      }
    },
    onError,
  );
}

export function onAppDisabled(
  merge: (bundleId: string) => void,
  onError: (message: string) => void,
) {
  return listenSettings(
    "pluck:app-disabled",
    (payload) => {
      if (isRecord(payload) && typeof payload.bundleId === "string" && payload.bundleId.trim()) {
        merge(payload.bundleId);
      }
    },
    onError,
  );
}

function listenSettings(
  name: string,
  receive: (payload: unknown) => void,
  onError: (message: string) => void,
) {
  let active = true;
  let unsubscribe: UnlistenFn | undefined;
  getCurrentWebviewWindow()
    .listen<unknown>(name, ({ payload }) => {
      if (active) receive(payload);
    })
    .then((release) => {
      if (active) unsubscribe = release;
      else release();
    })
    .catch((error) => {
      if (active) onError(errorMessage(error));
    });
  return () => {
    active = false;
    unsubscribe?.();
  };
}

export async function getStatus() {
  const value = await invoke<unknown>("get_status");
  if (
    isRecord(value) &&
    typeof value.trusted === "boolean" &&
    (typeof value.shortcutError === "string" || value.shortcutError === null)
  ) {
    return { trusted: value.trusted, shortcutError: value.shortcutError };
  }
  throw new Error("无法读取快捷键与辅助功能权限状态。");
}
