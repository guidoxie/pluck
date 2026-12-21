import type { ReactNode } from "react";
import type { Action } from "../services/settings";

function Glyph({ children }: { children: ReactNode }) {
  return (
    <svg
      aria-hidden="true"
      className="shrink-0"
      width="18"
      height="18"
      viewBox="0 0 18 18"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {children}
    </svg>
  );
}

const presetIcons = new Map([
  [
    "translate",
    <>
      <path d="M6 2v2M1.5 4h9M9 4c-.6 4-3.1 7-7 8.5M3.5 7c.8 1.8 2.3 3.4 4 4.3" />
      <path className="text-accent" d="m9 16 3.7-9 3.8 9M10.3 13h4.9" />
    </>,
  ],
  [
    "explain",
    <>
      <path d="M9 5c-2-1.5-4.5-2-7-1.5V14c2.5-.5 5 0 7 1.5 2-1.5 4.5-2 7-1.5V3.5c-2.5-.5-5 0-7 1.5ZM9 5v10.5" />
      <path className="fill-accent" stroke="none" d="M4 2.6v7l1.5-1.2L7 9.6V3.2Z" />
    </>,
  ],
  [
    "summarize",
    <>
      <path d="M2 4h14M2 9h9M2 14h6" />
      <path className="text-accent" d="m11 13 1.8 1.8L16 11" />
    </>,
  ],
  [
    "polish",
    <>
      <path d="m2 16 4-1 9.3-9.3a2.12 2.12 0 0 0-3-3L3 12ZM10.5 4.5l3 3" />
      <path className="text-accent" d="M4.5 1.5q.4 2.6 3 3-2.6.4-3 3-.4-2.6-3-3 2.6-.4 3-3Z" />
    </>,
  ],
  [
    "timestamp",
    <>
      <circle cx="9" cy="9" r="7" />
      <path className="text-accent" d="M9 5v4l3 2" />
    </>,
  ],
  [
    "json",
    <>
      <path d="M6 2c-2 0-2 1.5-2 3.5S4 9 1.5 9C4 9 4 10.5 4 12.5S4 16 6 16M12 2c2 0 2 1.5 2 3.5s0 3.5 2.5 3.5C14 9 14 10.5 14 12.5S14 16 12 16" />
      <g className="fill-accent" stroke="none">
        <circle cx="9" cy="6.5" r="1.1" />
        <circle cx="9" cy="11.5" r="1.1" />
      </g>
    </>,
  ],
]);

const customIcons = {
  ai: (
    <>
      <path d="M7.5 4q.8 5.2 6 6-5.2.8-6 6-.8-5.2-6-6 5.2-.8 6-6Z" />
      <path className="text-accent" d="M14 1.5v5M11.5 4h5" />
    </>
  ),
  tool: (
    <>
      <path d="m5 5-3.5 4L5 13m8-8 3.5 4-3.5 4" />
      <path className="text-accent" d="m10.5 3-3 12" />
    </>
  ),
};

export function ActionIcon({ action }: { action: Pick<Action, "id" | "kind"> }) {
  return <Glyph>{presetIcons.get(action.id) ?? customIcons[action.kind]}</Glyph>;
}

const controls = {
  actions: (
    <>
      <rect x="2" y="2" width="5.5" height="5.5" rx="1.5" />
      <rect x="2" y="10.5" width="5.5" height="5.5" rx="1.5" />
      <rect x="10.5" y="10.5" width="5.5" height="5.5" rx="1.5" />
      <path
        className="text-accent"
        d="M13.3 1.5q.4 2.8 3.2 3.2-2.8.4-3.2 3.2-.4-2.8-3.2-3.2 2.8-.4 3.2-3.2Z"
      />
    </>
  ),
  providers: (
    <>
      <rect x="2" y="2" width="14" height="5.5" rx="2" />
      <rect x="2" y="10.5" width="14" height="5.5" rx="2" />
      <path className="text-accent" d="M5 4.75h1.5M5 13.25h1.5" />
    </>
  ),
  more: (
    <g fill="currentColor" stroke="none">
      <circle cx="3" cy="9" r="1.5" />
      <circle cx="9" cy="9" r="1.5" />
      <circle cx="15" cy="9" r="1.5" />
    </g>
  ),
  disable: (
    <>
      <circle cx="9" cy="9" r="7" />
      <path className="text-accent" d="m4 4 10 10" />
    </>
  ),
  settings: (
    <>
      <path d="M2 5.5h2.5m4 0H16M2 12.5h7.5m4 0H16" />
      <g className="text-accent">
        <circle cx="6.5" cy="5.5" r="2" />
        <circle cx="11.5" cy="12.5" r="2" />
      </g>
    </>
  ),
};

export function ControlIcon({ name }: { name: keyof typeof controls }) {
  return <Glyph>{controls[name]}</Glyph>;
}
