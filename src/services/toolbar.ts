import { Channel, invoke } from "@tauri-apps/api/core";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { errorMessage, isRecord } from "./desktop";
import type { Action } from "./settings";

export type ToolbarAction = Pick<Action, "id" | "label" | "kind">;
export interface Offer {
  selectionId: string;
  sourceApp: string;
  canDisableApp: boolean;
  actions: ToolbarAction[];
}

export const chooseAction = (offer: Offer, action: ToolbarAction) =>
  invoke<void>("choose_action", {
    selectionId: offer.selectionId,
    actionId: action.id,
  });

export const hideToolbar = (selectionId: string) => invoke<void>("hide_toolbar", { selectionId });

export const disableSourceApp = (selectionId: string) =>
  invoke<void>("disable_source_app", { selectionId });

interface MenuSize {
  triggerX: number;
  width: number;
  height: number;
}

interface ButtonBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type ToolbarInteraction =
  | { kind: "hover"; index: number | null }
  | { kind: "menuHover"; x: number; y: number }
  | { kind: "drag" };

export async function sizeToolbar(
  selectionId: string,
  width: number,
  height: number,
  menu: MenuSize | null,
  buttons: ButtonBounds[],
  receive: (interaction: ToolbarInteraction) => void,
) {
  const interaction = new Channel<unknown>((message) => {
    if (!isRecord(message)) return;
    if (message.kind === "drag") receive({ kind: "drag" });
    if (message.kind === "menuHover" && menu && isOffset(message.x) && isOffset(message.y)) {
      receive({ kind: "menuHover", x: message.x, y: message.y });
    }
    const index = message.index;
    if (
      message.kind === "hover" &&
      (index === null ||
        (typeof index === "number" &&
          Number.isInteger(index) &&
          index >= 0 &&
          index < buttons.length))
    ) {
      receive({ kind: "hover", index });
    }
  });
  const payload = await invoke<unknown>("size_toolbar", {
    selectionId,
    width,
    height,
    menu,
    buttons,
    interaction,
  });
  if (isRecord(payload)) {
    const { barX, barY, menuX, menuY, menuHeight } = payload;
    if (
      isOffset(barX) &&
      isOffset(barY) &&
      isOffset(menuX) &&
      isOffset(menuY) &&
      isOffset(menuHeight)
    ) {
      return { barX, barY, menuX, menuY, menuHeight };
    }
  }
  throw new Error("无法确定浮条位置。");
}

function isOffset(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value) && value >= 0;
}

export function parseOffer(payload: unknown): Offer | null {
  if (!isRecord(payload)) return null;
  const { selectionId, sourceApp, canDisableApp, actions } = payload;
  if (
    typeof selectionId !== "string" ||
    !selectionId ||
    typeof sourceApp !== "string" ||
    typeof canDisableApp !== "boolean" ||
    !Array.isArray(actions)
  )
    return null;
  const items: ToolbarAction[] = [];
  for (const item of actions) {
    if (
      !isRecord(item) ||
      typeof item.id !== "string" ||
      typeof item.label !== "string" ||
      !(item.kind === "ai" || item.kind === "tool")
    )
      return null;
    items.push({ id: item.id, label: item.label, kind: item.kind });
  }
  return { selectionId, sourceApp, canDisableApp, actions: items };
}

const retryDelays = [250, 1000];

export function subscribeToolbar(
  receive: (offer: Offer | null) => void,
  onError: (error: string) => void,
) {
  const win = getCurrentWebviewWindow();
  let disposed = false;
  let attempt = 0;
  let timer: number | undefined;
  const releases: UnlistenFn[] = [];
  function disconnect() {
    const index = attempt;
    for (const release of releases.splice(0)) {
      // Tauri's unlisten callback returns a promise despite its void signature.
      // A broken IPC channel can reject cleanup too. Never hold up a retry.
      Promise.resolve(release()).catch((error) => {
        if (!disposed && timer !== undefined && index === attempt) onError(errorMessage(error));
      });
    }
  }
  async function connect() {
    const index = attempt;
    const active = () => !disposed && index === attempt;
    const show = await win.listen<unknown>("pluck:toolbar", ({ payload }) => {
      if (!active()) return;
      const offer = parseOffer(payload);
      receive(offer);
      if (!offer) onError("无法读取动作，请检查设置。");
    });
    if (!active()) return show();
    releases.push(show);
    const hide = await win.listen("pluck:toolbar-hidden", () => {
      if (active()) receive(null);
    });
    if (!active()) return hide();
    releases.push(hide);
    await invoke<void>("toolbar_ready", { ready: true });
  }
  async function start() {
    timer = undefined;
    if (disposed) return;
    try {
      await connect();
    } catch (error) {
      if (disposed) return;
      const delay = retryDelays[attempt++];
      disconnect();
      if (delay !== undefined) {
        timer = window.setTimeout(start, delay);
        return;
      }
      // Rust reports the failure only on a shortcut, never during startup.
      try {
        await invoke<void>("toolbar_ready", { ready: false });
      } catch (reason) {
        if (!disposed) onError(errorMessage(reason));
        return;
      }
      if (!disposed) onError(errorMessage(error));
    }
  }
  void start();
  return () => {
    disposed = true;
    if (timer !== undefined) window.clearTimeout(timer);
    disconnect();
  };
}
