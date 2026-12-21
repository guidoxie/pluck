import { Shield } from "lucide-react";
import { AppBlacklistCard } from "../../components/AppBlacklistCard";
import { useBlacklistApps } from "../../hooks/useBlacklistApps";
import { bundleIdKey, dedupeBlacklist, removeBlacklistApp } from "./draft";

interface Props {
  values: string[];
  onChange: (values: string[]) => void;
}

export function Blacklist({ values, onChange }: Props) {
  const entries = dedupeBlacklist(values);
  const { metadata, resolving, error, setError } = useBlacklistApps(entries);

  function handleRemove(bundleId: string) {
    setError("");
    onChange(removeBlacklistApp(entries, bundleId));
  }

  return (
    <section className="flex-1 overflow-y-auto bg-paper">
      <div className="mx-auto grid max-w-2xl gap-4 px-6 py-5">
        <div className="grid gap-1">
          <h2 className="flex items-center gap-2 font-semibold">
            <Shield size={16} className="text-accent" /> 应用黑名单
            {entries.length > 0 && (
              <span className="font-normal text-muted text-xs">{entries.length} 个应用</span>
            )}
          </h2>
          <p className="hint">
            在这些应用中按 Option+D 时，Pluck
            不会读取选区、模拟复制或显示浮条。可在划词浮条的「…」菜单中选择「在此应用中禁用」。
          </p>
        </div>

        {error && (
          <p role="alert" className="text-warning text-xs">
            {error}
          </p>
        )}

        {entries.length > 0 ? (
          <div className="grid gap-2.5 sm:grid-cols-2">
            {entries.map((bundleId) => {
              const key = bundleIdKey(bundleId);
              return (
                <AppBlacklistCard
                  key={key}
                  bundleId={bundleId}
                  info={metadata.get(key)}
                  loading={resolving.has(key)}
                  onRemove={() => handleRemove(bundleId)}
                />
              );
            })}
          </div>
        ) : (
          <div className="grid justify-items-center gap-2 rounded-xl border border-line border-dashed bg-canvas/50 px-6 py-10 text-center">
            <Shield size={26} strokeWidth={1.5} className="text-accent" />
            <p className="font-medium">尚未添加屏蔽应用</p>
            <p className="hint max-w-sm">
              在其他应用中划词调出浮条后，点击「…」菜单中的「在此应用中禁用」即可添加到这里。
            </p>
          </div>
        )}
      </div>
    </section>
  );
}
