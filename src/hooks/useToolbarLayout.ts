import { useEffect, useLayoutEffect, useRef } from "react";
import { errorMessage } from "../services/desktop";
import { hideToolbar, sizeToolbar } from "../services/toolbar";
import { trackToolbarHover } from "./toolbarHover";

export function useToolbarLayout(
  selectionId: string,
  onError: (message: string) => void,
  setExpanded: (value: boolean) => void,
) {
  const bar = useRef<HTMLElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const pending = useRef(Promise.resolve());

  useLayoutEffect(() => {
    const strip = bar.current;
    const button = trigger.current;
    const list = menu.current;
    if (!strip || !button) return;
    let active = true;
    const rect = strip.getBoundingClientRect();
    const buttons = Array.from(strip.querySelectorAll("button"));
    const hover = trackToolbarHover(buttons, list);
    const bounds = buttons.map((element) => {
      const box = element.getBoundingClientRect();
      return {
        x: box.left - rect.left,
        y: box.top - rect.top,
        width: box.width,
        height: box.height,
      };
    });
    const dimensions = list && {
      triggerX: Math.round(button.getBoundingClientRect().left - rect.left),
      width: Math.ceil(list.getBoundingClientRect().width),
      height: list.scrollHeight + list.offsetHeight - list.clientHeight,
    };
    // A collapse may wait for the native drag to end. Never let that resize
    // overtake a subsequent menu opening on the same selection.
    pending.current = pending.current
      .then(async () => {
        if (!active) return;
        const { barX, barY, menuX, menuY, menuHeight } = await sizeToolbar(
          selectionId,
          Math.ceil(rect.width),
          Math.ceil(rect.height),
          dimensions,
          bounds,
          (interaction) => {
            if (!active) return;
            hover.update(interaction);
            if (interaction.kind === "drag") setExpanded(false);
          },
        );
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
          hover.refreshMenu();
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
      hover.dispose();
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
