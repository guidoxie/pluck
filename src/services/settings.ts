import { invoke } from "@tauri-apps/api/core";
import { isRecord } from "./desktop";

export interface Settings {
  provider: "claude" | "openai-compatible";
  command: string;
  baseUrl: string;
  model: string;
}

export interface SavedSettings extends Settings {
  configured: boolean;
  hasApiKey: boolean;
}

function parseSettings(value: unknown): SavedSettings {
  if (
    isRecord(value) &&
    (value.provider === "claude" || value.provider === "openai-compatible") &&
    typeof value.command === "string" &&
    typeof value.baseUrl === "string" &&
    typeof value.model === "string" &&
    typeof value.configured === "boolean" &&
    typeof value.hasApiKey === "boolean"
  ) {
    return {
      provider: value.provider,
      command: value.command,
      baseUrl: value.baseUrl,
      model: value.model,
      configured: value.configured,
      hasApiKey: value.hasApiKey,
    };
  }
  throw new Error("无法识别翻译服务设置。");
}

export async function getSettings() {
  return parseSettings(await invoke<unknown>("get_settings"));
}

export function keyStatus(saved: SavedSettings, baseUrl: string) {
  if (!saved.hasApiKey) return "none";
  return baseUrl.trim().replace(/\/+$/, "") === saved.baseUrl ? "saved" : "different-address";
}

export async function saveSettings(draft: Settings, inputKey: string | null) {
  const { provider, command, baseUrl, model } = draft;
  const apiKey = provider === "claude" ? null : inputKey;
  if (apiKey && !apiKey.trim()) throw new Error("密钥不能只包含空格。");
  const settings = {
    provider,
    command: command.trim(),
    baseUrl: baseUrl.trim(),
    model: model.trim(),
  };
  return parseSettings(await invoke<unknown>("save_settings", { settings, apiKey }));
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
