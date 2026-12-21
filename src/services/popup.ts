import { invoke } from "@tauri-apps/api/core";
import { LogicalPosition } from "@tauri-apps/api/dpi";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { errorMessage, isRecord } from "./desktop";

export const startStream = (requestId: string, selectionId: string) =>
  invoke<void>("start_action", { requestId, selectionId });
export const followUpStream = (requestId: string, selectionId: string, question: string) =>
  invoke<void>("follow_up", { requestId, selectionId, question });
export const retryLastStream = (requestId: string, selectionId: string) =>
  invoke<void>("retry_last", { requestId, selectionId });
export const cancelStream = (requestId: string) => invoke<void>("cancel_action", { requestId });
export const copyResult = (text: string) => invoke<void>("copy_result", { text });
export const setPinned = (pinned: boolean) => invoke<void>("set_popup_pinned", { pinned });
export const hidePopup = () => invoke<void>("hide_popup");
export const startPopupDrag = () => getCurrentWebviewWindow().startDragging();

export type ResizeEdge = "n" | "ne" | "e" | "se" | "s" | "sw" | "w" | "nw";
export function resizePopup(
  edge: ResizeEdge,
  startWidth: number,
  startHeight: number,
  dx: number,
  dy: number,
) {
  return invoke<void>("resize_popup", { request: { edge, startWidth, startHeight, dx, dy } });
}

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
  selectionId: string;
  actionId: string;
  label: string;
  kind: "ai" | "tool";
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
        typeof payload.selectionId === "string" &&
        payload.selectionId &&
        typeof payload.actionId === "string" &&
        payload.actionId &&
        typeof payload.label === "string" &&
        (payload.kind === "ai" || payload.kind === "tool") &&
        typeof payload.text === "string" &&
        typeof payload.sourceApp === "string" &&
        payload.text.trim()
      ) {
        handlers.select({
          text: payload.text,
          sourceApp: payload.sourceApp,
          actionId: payload.actionId,
          selectionId: payload.selectionId,
          label: payload.label,
          kind: payload.kind,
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
