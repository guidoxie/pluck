import { RefreshCw, SquareTerminal } from "lucide-react";
import { AgentNotice } from "../../components/ProviderFields";
import {
  type AgentKind,
  agentKinds,
  agentNames,
  type DetectedAgent,
} from "../../services/settings";

export type AgentScan =
  | { state: "loading" }
  | { state: "ready"; agents: DetectedAgent[] }
  | { state: "error"; message: string };

interface Props {
  scan: AgentScan;
  onSelect: (kind: AgentKind) => void;
  onRefresh: () => void;
  onCancel: () => void;
}

function agentOption(kind: AgentKind) {
  return (
    <option key={kind} value={kind}>
      {agentNames[kind]}
    </option>
  );
}

export function AgentPicker({ scan, onSelect, onRefresh, onCancel }: Props) {
  const loading = scan.state === "loading";
  const found = scan.state === "ready" ? scan.agents.filter(({ path }) => path !== null) : [];
  const manual = agentKinds.filter((kind) => !found.some((agent) => agent.kind === kind));

  return (
    <div className="mx-auto grid h-fit w-full min-w-0 max-w-3xl gap-5 px-6 pt-3 pb-5">
      <div className="flex items-center justify-between">
        <h2 className="flex items-center gap-2 font-semibold">
          <SquareTerminal size={16} className="text-accent" />
          添加智能体
        </h2>
        <button
          type="button"
          className="button text-muted text-xs hover:bg-track"
          onClick={onCancel}
        >
          取消
        </button>
      </div>
      <div className="grid min-w-0 gap-1.5">
        <div className="flex min-w-0 items-center gap-2">
          <label className="field flex-1">
            智能体
            <select
              className="h-8 min-w-0 rounded-md border border-line bg-canvas px-2 font-normal focus-visible:outline-accent"
              disabled={loading}
              value=""
              onChange={(event) => {
                const kind = agentKinds.find((key) => key === event.currentTarget.value);
                if (kind) onSelect(kind);
              }}
            >
              <option disabled value="">
                {loading ? "正在检测…" : "选择智能体"}
              </option>
              {found.length > 0 && (
                <optgroup label="已检测到">{found.map(({ kind }) => agentOption(kind))}</optgroup>
              )}
              {!loading && manual.length > 0 && (
                <optgroup label="手动指定路径">{manual.map(agentOption)}</optgroup>
              )}
            </select>
          </label>
          <button
            type="button"
            className="button outline-button text-xs"
            disabled={loading}
            onClick={onRefresh}
          >
            <RefreshCw size={14} className={loading ? "animate-spin" : ""} />
            {scan.state === "error" ? "重试" : "重新检测"}
          </button>
        </div>
        {scan.state === "error" ? (
          <p role="alert" className="pl-19 text-warning text-xs">
            检测失败，仍可手动指定路径。{scan.message}
          </p>
        ) : (
          <p role="status" className="hint pl-19">
            {loading
              ? "正在查找本机命令…"
              : !found.length
                ? "未检测到智能体。选择后可手动填写绝对路径。"
                : `已检测到 ${found.map(({ kind }) => agentNames[kind]).join("、")}。`}
          </p>
        )}
      </div>
      <AgentNotice />
    </div>
  );
}
