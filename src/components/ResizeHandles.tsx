import type { PointerEvent } from "react";
import type { ResizeEdge } from "../services/popup";

// The visible edge is 12px inside the transparent window. Leave the content,
// scrollbars and title bar buttons outside the grab areas.
const handles = [
  ["n", "inset-x-5 top-0 h-3.5 cursor-ns-resize"],
  ["s", "right-8 bottom-0 left-5 h-3.5 cursor-ns-resize"],
  ["e", "top-5 right-0 bottom-8 w-3.5 cursor-ew-resize"],
  ["w", "inset-y-5 left-0 w-3.5 cursor-ew-resize"],
  ["nw", "top-0 left-0 size-5 cursor-nwse-resize"],
  ["ne", "top-0 right-0 size-5 cursor-nesw-resize"],
  ["sw", "bottom-0 left-0 size-5 cursor-nesw-resize"],
  ["se", "right-0 bottom-0 size-8 cursor-nwse-resize text-muted/60 hover:text-accent"],
] as const;

interface Props {
  onStart: (event: PointerEvent<HTMLElement>, edge: ResizeEdge) => void;
}

export function ResizeHandles({ onStart }: Props) {
  return handles.map(([edge, area]) => (
    <div
      key={edge}
      aria-hidden="true"
      data-edge={edge}
      title="拖动调整窗口大小"
      className={`absolute touch-none select-none ${area}`}
      onPointerDown={(event) => onStart(event, edge)}
    >
      {edge === "se" && (
        <svg
          className="pointer-events-none"
          width="16"
          height="16"
          viewBox="0 0 16 16"
          aria-hidden="true"
        >
          <path
            d="M3 12 12 3M8 12l4-4"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.4"
            strokeLinecap="round"
          />
        </svg>
      )}
    </div>
  ));
}
