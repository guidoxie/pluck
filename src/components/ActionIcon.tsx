import {
  BookOpen,
  Braces,
  Clock3,
  CodeXml,
  Languages,
  ListFilter,
  Sparkles,
  WandSparkles,
} from "lucide-react";
import type { Action } from "../services/settings";

const presetIcons = new Map([
  ["translate", Languages],
  ["explain", BookOpen],
  ["summarize", ListFilter],
  ["polish", WandSparkles],
  ["timestamp", Clock3],
  ["json", Braces],
]);

export function ActionIcon({
  action,
  className,
}: {
  action: Pick<Action, "id" | "kind">;
  className?: string;
}) {
  const Icon = presetIcons.get(action.id) ?? (action.kind === "ai" ? Sparkles : CodeXml);
  return <Icon size={16} aria-hidden className={className ?? "shrink-0"} />;
}
