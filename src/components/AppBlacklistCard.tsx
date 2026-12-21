import { AppWindow, Trash2 } from "lucide-react";
import type { AppInfo } from "../services/settings";

interface Props {
  bundleId: string;
  info?: AppInfo;
  loading?: boolean;
  onRemove: () => void;
}

export function AppBlacklistCard({ bundleId, info, loading = false, onRemove }: Props) {
  const displayName = info?.name?.trim() || bundleId;
  const hasDisplayName = Boolean(info?.name?.trim());

  return (
    <article className="flex min-w-0 items-center gap-3 rounded-xl border border-line bg-canvas px-3 py-2.5">
      {info?.icon ? (
        <img
          src={info.icon}
          alt=""
          draggable={false}
          className="size-9 shrink-0 rounded-lg object-contain"
        />
      ) : (
        <div
          aria-hidden="true"
          className="grid size-9 shrink-0 place-items-center rounded-lg bg-track text-muted"
        >
          <AppWindow size={18} strokeWidth={1.7} />
        </div>
      )}
      <div className="min-w-0 flex-1">
        <p className="truncate font-medium text-ink" title={displayName}>
          {displayName}
        </p>
        {hasDisplayName ? (
          <p className="truncate font-mono text-[11px] text-muted" title={bundleId}>
            {bundleId}
          </p>
        ) : (
          <p className="truncate text-[11px] text-muted">
            {loading ? "正在读取应用信息…" : "未在本机找到此应用"}
          </p>
        )}
      </div>
      <button
        type="button"
        className="inline-flex size-8 shrink-0 items-center justify-center rounded-lg text-muted enabled:hover:bg-warning/10 enabled:hover:text-warning"
        title={`将「${displayName}」移出黑名单`}
        aria-label={`移出 ${displayName}`}
        onClick={onRemove}
      >
        <Trash2 size={15} />
      </button>
    </article>
  );
}
