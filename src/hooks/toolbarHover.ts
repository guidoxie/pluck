import type { ToolbarInteraction } from "../services/toolbar";

export function trackToolbarHover(buttons: HTMLButtonElement[], menu: HTMLDivElement | null) {
  let current: HTMLButtonElement | null = null;
  let pointer: Extract<ToolbarInteraction, { kind: "menuHover" }> | null = null;

  function highlight(next: HTMLButtonElement | null) {
    if (current === next) return;
    current?.removeAttribute("data-hovered");
    next?.setAttribute("data-hovered", "");
    current = next;
  }

  // Both the menu and its actions list can scroll beneath a stationary pointer.
  // Hit-test the visible row after placement and on either scroll.
  function refreshMenu() {
    if (!menu || !pointer) return;
    const { left, top } = menu.getBoundingClientRect();
    const target = menu.ownerDocument.elementFromPoint(left + pointer.x, top + pointer.y);
    const item = target?.closest<HTMLButtonElement>("button:enabled");
    highlight(item && menu.contains(item) ? item : null);
  }

  menu?.addEventListener("scroll", refreshMenu, true);
  return {
    refreshMenu,
    update(event: ToolbarInteraction) {
      pointer = event.kind === "menuHover" ? event : null;
      if (pointer) refreshMenu();
      else highlight(event.kind === "hover" && event.index !== null ? buttons[event.index] : null);
    },
    dispose() {
      menu?.removeEventListener("scroll", refreshMenu, true);
      highlight(null);
    },
  };
}
