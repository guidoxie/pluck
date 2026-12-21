import { ControlIcon } from "../../components/ActionIcon";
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
    <section className="sheet min-w-0 flex-1 overflow-y-auto">
      <div className="mx-auto grid max-w-3xl gap-4 px-5 pt-3 pb-5">
        <div className="grid gap-3">
          <h2 className="editor-heading justify-start! font-semibold text-sm">
            <ControlIcon name="disable" /> 应用黑名单
            {entries.length > 0 && (
              <span className="font-normal text-muted text-xs">{entries.length} 个应用</span>
            )}
          </h2>
          <p className="hint">
            在这些应用中按 Option+D 时，Pluck 不会读取选区、模拟复制或显示浮条。
            {entries.length > 0 && "可在划词浮条的「…」菜单中选择「在此应用中禁用」。"}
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
          <div className="grid justify-items-center gap-2 px-6 py-16 text-center">
            <span className="text-accent">
              <ControlIcon name="disable" />
            </span>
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
