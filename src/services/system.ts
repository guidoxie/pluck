import { invoke } from "@tauri-apps/api/core";

export const setShortcut = (shortcut: string) => invoke<void>("set_shortcut", { shortcut });

export async function checkAccessibility() {
  const value = await invoke<unknown>("get_status");
  if (typeof value === "boolean") return value;
  throw new Error("无法读取辅助功能权限状态。");
}

export type LoginItem =
  "enabled" | "disabled" | "requiresApproval" | "notFound" | "unsupported" | "unbundled";

export async function loginItem(enabled: boolean | null = null): Promise<LoginItem> {
  const value = await invoke<unknown>("login_item", { enabled });
  switch (value) {
    case "enabled":
    case "disabled":
    case "requiresApproval":
    case "notFound":
    case "unsupported":
    case "unbundled":
      return value;
    default:
      throw new Error("无法识别系统登录项状态。");
  }
}
