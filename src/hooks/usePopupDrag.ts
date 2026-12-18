import { type PointerEvent as ReactPointerEvent, useEffect, useRef } from "react";
import { movePopup, popupPosition, startPopupDrag } from "../services/popup";

type Grab = Pick<PointerEvent, "pointerId" | "pointerType" | "buttons" | "screenX" | "screenY">;
type Failure = (error: unknown) => void;

export function trackPopupDrag(target: Window, start: Grab, onError: Failure) {
  // Hand off immediately, before any asynchronous reads or pointer capture.
  // A native window drag need not send a pointerup back to the webview.
  if (start.pointerType === "mouse" && (start.buttons & 1) !== 0) {
    void startPopupDrag().catch(onError);
    return;
  }
  return trackPointer(target, start, onError);
}

// A synthesized pointerdown can arrive without a held mouse button.
// Keep only the latest target while a frame or a native write is pending.
function trackPointer(target: Window, start: Grab, onError: Failure) {
  const controller = new AbortController();
  const options = { signal: controller.signal };
  const { pointerId, screenX, screenY } = start;
  let x = screenX;
  let y = screenY;
  let dirty = false;
  let writing = false;
  let cancelled = false;
  let frame: number | undefined;
  let origin: { x: number; y: number } | undefined;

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
    if (!dirty || !origin || writing || frame !== undefined) return;
    // On release, commit the last point even if there is no next frame.
    if (controller.signal.aborted) flush();
    else frame = target.requestAnimationFrame(flush);
  }

  function flush() {
    frame = undefined;
    if (!dirty || !origin) return;
    dirty = false;
    writing = true;
    // Use screen deltas because WebKit and AppKit can disagree on the origin.
    movePopup(origin.x + x - screenX, origin.y + y - screenY).then(() => {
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
  popupPosition().then((position) => {
    origin = position;
    schedule();
  }, fail);
  return cancel;
}

export function usePopupDrag(onError: Failure) {
  const stop = useRef<() => void>(undefined);
  useEffect(() => () => stop.current?.(), []);

  return (event: ReactPointerEvent<HTMLElement>) => {
    if (!event.isPrimary || event.button !== 0) return;
    if (event.target instanceof Element && event.target.closest("button")) return;
    event.preventDefault();
    stop.current?.();
    stop.current = trackPopupDrag(window, event, onError);
    if (stop.current) event.currentTarget.setPointerCapture(event.pointerId);
  };
}
