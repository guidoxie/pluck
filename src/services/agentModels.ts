import { invoke } from "@tauri-apps/api/core";
import { isRecord } from "./desktop";
import { type AgentKind, type Effort, isEffort } from "./settings";

export interface AgentModel {
  id: string;
  name: string;
  // null means unspecified, while [] means the model does not support reasoning.
  efforts: Effort[] | null;
}

export async function listAgentModels(
  kind: AgentKind,
  command: string,
  requestId: string,
): Promise<AgentModel[]> {
  const result = await invoke<unknown>("list_agent_models", { kind, command, requestId });
  const invalid = "无法识别智能体返回的模型列表。";
  if (!Array.isArray(result)) throw new Error(invalid);
  const seen = new Set<string>();
  return result.map((item: unknown) => {
    if (!isRecord(item)) throw new Error(invalid);
    const { id, name, efforts } = item;
    if (
      typeof id !== "string" ||
      !id.trim() ||
      id.startsWith("-") ||
      seen.has(id) ||
      typeof name !== "string" ||
      !name.trim() ||
      !(
        efforts === null ||
        (Array.isArray(efforts) &&
          efforts.every((level: unknown): level is Effort => level !== "" && isEffort(kind, level)))
      )
    ) {
      throw new Error(invalid);
    }
    seen.add(id);
    return { id, name, efforts };
  });
}

export function cancelAgentModels(requestId: string) {
  return invoke<void>("cancel_agent_models", { requestId });
}
