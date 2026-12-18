import { type PointerEvent as ReactPointerEvent, useEffect, useRef } from "react";
import {
  movePopup,
  popupPosition,
  type ResizeEdge,
  resizePopup,
  startPopupDrag,
} from "../services/popup";

type Grab = Pick<PointerEvent, "pointerId" | "pointerType" | "buttons" | "screenX" | "screenY">;
type Failure = (error: unknown) => void;

export function trackPopupDrag(target: Window, start: Grab, onError: Failure, edge?: ResizeEdge) {
  // Hand off immediately, before any asynchronous reads or pointer capture.
  // A native window drag need not send a pointerup back to the webview.
  if (!edge && start.pointerType === "mouse" && (start.buttons & 1) !== 0) {
    void startPopupDrag().catch(onError);
    return;
  }
  return trackPointer(target, start, onError, edge);
}

// Resizing and the fallback for synthesized title-bar drags share one queue.
// Keep only the latest target while a frame or native write is pending.
function trackPointer(target: Window, start: Grab, onError: Failure, edge?: ResizeEdge) {
  const controller = new AbortController();
  const options = { signal: controller.signal };
  const { pointerId, screenX, screenY } = start;
  let x = screenX;
  let y = screenY;
  let dirty = false;
  let writing = false;
  let cancelled = false;
  let frame: number | undefined;
  let apply: ((dx: number, dy: number) => Promise<void>) | undefined;

  function detach() {
    controller.abort();
    if (frame !== undefined) target.cancelAnimationFrame(frame);
    frame = undefined;
  }

  function cancel() {
    cancelled = true;
    dirty = false;
    detach();
  }

  function fail(error: unknown) {
    if (cancelled) return;
    cancel();
    onError(error);
  }

  function schedule() {
    if (!dirty || !apply || writing || frame !== undefined) return;
    // On release, commit the last point even if there is no next frame.
    if (controller.signal.aborted) flush();
    else frame = target.requestAnimationFrame(flush);
  }

  function flush() {
    frame = undefined;
    if (!dirty || !apply) return;
    dirty = false;
    writing = true;
    // Use screen deltas because WebKit and AppKit can disagree on the origin.
    apply(x - screenX, y - screenY).then(() => {
      writing = false;
      schedule();
    }, fail);
  }

  function update(event: PointerEvent) {
    if (event.pointerId !== pointerId) return;
    if (event.type === "pointerup") detach();
    if (x !== event.screenX || y !== event.screenY) {
      x = event.screenX;
      y = event.screenY;
      dirty = true;
    }
    schedule();
  }

  target.addEventListener("pointermove", update, options);
  target.addEventListener("pointerup", update, options);
  target.addEventListener(
    "pointercancel",
    (event) => {
      if (event.pointerId === pointerId) cancel();
    },
    options,
  );
  target.addEventListener("blur", cancel, options);
  if (edge) {
    const { innerWidth, innerHeight } = target;
    apply = (dx, dy) => resizePopup(edge, innerWidth, innerHeight, dx, dy);
  } else {
    popupPosition().then((position) => {
      apply = (dx, dy) => movePopup(position.x + dx, position.y + dy);
      schedule();
    }, fail);
  }
  return cancel;
}

export function usePopupDrag(onError: Failure) {
  const stop = useRef<() => void>(undefined);
  useEffect(() => () => stop.current?.(), []);

  return (event: ReactPointerEvent<HTMLElement>, edge?: ResizeEdge) => {
    if (!event.isPrimary || event.button !== 0) return;
    if (event.target instanceof Element && event.target.closest("button")) return;
    event.preventDefault();
    stop.current?.();
    stop.current = trackPopupDrag(window, event, onError, edge);
    // Script-dispatched events have no active system pointer to capture.
    if (stop.current && event.isTrusted) event.currentTarget.setPointerCapture(event.pointerId);
  };
}
