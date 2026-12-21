import { useEffect, useState } from "react";
import { errorMessage } from "../services/desktop";
import { type AppInfo, resolveBlacklistApps } from "../services/settings";
import { bundleIdKey } from "../windows/settings/draft";

export function useBlacklistApps(entries: string[]) {
  const [metadata, setMetadata] = useState<ReadonlyMap<string, AppInfo>>(() => new Map());
  const [resolving, setResolving] = useState<ReadonlySet<string>>(() => new Set());
  const [error, setError] = useState("");

  const missingKey = entries.filter((item) => !metadata.has(bundleIdKey(item))).join("\n");

  useEffect(() => {
    if (!missingKey) return;
    const missing = missingKey.split("\n");
    const keys = missing.map(bundleIdKey);
    let active = true;
    setResolving((prev) => {
      const next = new Set(prev);
      for (const key of keys) next.add(key);
      return next;
    });
    resolveBlacklistApps(missing)
      .then((resolved) => {
        if (!active) return;
        setMetadata((prev) => {
          const next = new Map(prev);
          for (const item of resolved) {
            next.set(bundleIdKey(item.bundleId), item);
          }
          for (const id of missing) {
            const key = bundleIdKey(id);
            if (!next.has(key)) next.set(key, { bundleId: id, name: null, icon: null });
          }
          return next;
        });
      })
      .catch((err) => {
        if (active) setError(errorMessage(err));
      })
      .finally(() => {
        if (!active) return;
        setResolving((prev) => {
          const next = new Set(prev);
          for (const key of keys) next.delete(key);
          return next;
        });
      });
    return () => {
      active = false;
    };
  }, [missingKey]);

  return { metadata, resolving, error, setError };
}
