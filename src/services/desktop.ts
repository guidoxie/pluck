import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

export const currentWindow = () => (isTauri() ? getCurrentWebviewWindow().label : null);
export const openSettings = () => invoke<void>("open_settings");
export const openAccessibility = () => invoke<void>("open_accessibility");

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  return typeof error === "string" && error ? error : "操作失败，请重试。";
}

export function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object";
}
