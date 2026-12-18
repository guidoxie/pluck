import { invoke } from "@tauri-apps/api/core";
import { LogicalPosition } from "@tauri-apps/api/dpi";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { errorMessage, isRecord } from "./desktop";

export const startStream = (requestId: string, text: string, confirmed: boolean) =>
  invoke<void>("start_ai_stream", { requestId, text, confirmed });
export const cancelStream = (requestId: string) => invoke<void>("cancel_ai_stream", { requestId });
export const copyResult = (text: string) => invoke<void>("copy_result", { text });
export const setPinned = (pinned: boolean) => invoke<void>("set_popup_pinned", { pinned });
export const hidePopup = () => invoke<void>("hide_popup");
export const startPopupDrag = () => getCurrentWebviewWindow().startDragging();

export async function popupPosition() {
  const popup = getCurrentWebviewWindow();
  const [position, scale] = await Promise.all([popup.outerPosition(), popup.scaleFactor()]);
  return position.toLogical(scale);
}

export const movePopup = (x: number, y: number) =>
  getCurrentWebviewWindow().setPosition(new LogicalPosition(x, y));

export interface Selection {
  text: string;
  sourceApp: string;
  actionId: "translate";
  requiresConfirmation: boolean;
}

export type StreamEvent =
  | { kind: "chunk"; requestId: string; delta: string }
  | { kind: "done"; requestId: string }
  | { kind: "error"; requestId: string; message: string };

interface PopupHandlers {
  select: (selection: Selection) => void;
  stream: (event: StreamEvent) => void;
  error: (message: string) => void;
  reset: () => void;
}

export function subscribePopup(handlers: PopupHandlers): UnlistenFn {
  const popup = getCurrentWebviewWindow();
  const releases: UnlistenFn[] = [];
  let active = true;

  function dispose() {
    active = false;
    for (const release of releases.splice(0)) release();
  }

  const listeners: Record<string, (payload: unknown) => void> = {
    "pluck:selection": (payload) => {
      if (
        isRecord(payload) &&
        payload.actionId === "translate" &&
        typeof payload.text === "string" &&
        typeof payload.sourceApp === "string" &&
        typeof payload.requiresConfirmation === "boolean" &&
        payload.text.trim()
      ) {
        handlers.select({
          text: payload.text,
          sourceApp: payload.sourceApp,
          actionId: payload.actionId,
          requiresConfirmation: payload.requiresConfirmation,
        });
      } else {
        handlers.error("未能读取选中的文本。");
      }
    },
    "pluck:selection-error": (payload) => {
      if (isRecord(payload) && typeof payload.message === "string") handlers.error(payload.message);
    },
    "pluck:stream-chunk": (payload) => {
      if (
        isRecord(payload) &&
        typeof payload.requestId === "string" &&
        typeof payload.delta === "string"
      ) {
        handlers.stream({ kind: "chunk", requestId: payload.requestId, delta: payload.delta });
      }
    },
    "pluck:stream-done": (payload) => {
      if (isRecord(payload) && typeof payload.requestId === "string") {
        handlers.stream({ kind: "done", requestId: payload.requestId });
      }
    },
    "pluck:stream-error": (payload) => {
      if (
        isRecord(payload) &&
        typeof payload.requestId === "string" &&
        typeof payload.message === "string"
      ) {
        handlers.stream({ kind: "error", requestId: payload.requestId, message: payload.message });
      }
    },
    "pluck:popup-hidden": handlers.reset,
  };

  async function connect() {
    // React strict mode can dispose a subscription while listen() is still pending.
    for (const [event, handle] of Object.entries(listeners)) {
      const release = await popup.listen<unknown>(event, ({ payload }) => {
        if (active) handle(payload);
      });
      if (!active) return release();
      releases.push(release);
    }
    await invoke<void>("popup_ready");
  }

  connect().catch((error) => {
    if (!active) return;
    dispose();
    handlers.error(errorMessage(error));
  });
  return dispose;
}
