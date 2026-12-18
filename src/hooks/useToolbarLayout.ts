import { useEffect, useLayoutEffect, useRef } from "react";
import { errorMessage } from "../services/desktop";
import { hideToolbar, sizeToolbar } from "../services/toolbar";

export function useToolbarLayout(selectionId: string, onError: (message: string) => void) {
  const bar = useRef<HTMLElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const strip = bar.current;
    const button = trigger.current;
    const list = menu.current;
    if (!strip || !button) return;
    let active = true;
    const rect = strip.getBoundingClientRect();
    const dimensions = list && {
      triggerX: Math.round(button.getBoundingClientRect().left - rect.left),
      width: Math.ceil(list.getBoundingClientRect().width),
      height: list.scrollHeight + list.offsetHeight - list.clientHeight,
    };
    sizeToolbar(selectionId, Math.ceil(rect.width), Math.ceil(rect.height), dimensions)
      .then(({ barX, barY, menuX, menuY, menuHeight }) => {
        if (!active) return;
        // Both surfaces share a transparent native panel. These coordinates
        // preserve the strip's screen position when that panel grows up or left.
        strip.style.left = `${barX}px`;
        strip.style.top = `${barY}px`;
        if (list) {
          list.style.left = `${menuX}px`;
          list.style.top = `${menuY}px`;
          list.style.maxHeight = `${menuHeight}px`;
          list.dataset.placed = "true";
          if (button.matches(":focus-visible")) {
            list.querySelector<HTMLButtonElement>("button:enabled")?.focus({ preventScroll: true });
          }
        }
      })
      .catch((e) => {
        if (active) onError(errorMessage(e));
      });
    return () => {
      active = false;
    };
  });

  useEffect(() => {
    const close = () => void hideToolbar(selectionId).catch((e) => onError(errorMessage(e)));
    const outside = (event: PointerEvent) => {
      const target = event.target;
      if (
        target instanceof Node &&
        !bar.current?.contains(target) &&
        !menu.current?.contains(target)
      )
        close();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    window.addEventListener("pointerdown", outside);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", outside);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [selectionId, onError]);
  return { bar, trigger, menu };
}
