import { LoaderCircle } from "lucide-react";
import { useEffect, useState } from "react";
import { ActionIcon, ControlIcon } from "../components/ActionIcon";
import { ToolbarMenu } from "../components/ToolbarMenu";
import { useToolbarLayout } from "../hooks/useToolbarLayout";
import { errorMessage, openSettings } from "../services/desktop";
import {
  chooseAction,
  disableSourceApp,
  type Offer,
  subscribeToolbar,
  type ToolbarAction,
} from "../services/toolbar";

export function ToolbarWindow() {
  const [offer, setOffer] = useState<Offer | null>(null);
  const [error, setError] = useState("");
  useEffect(
    () =>
      subscribeToolbar((value) => {
        setError("");
        setOffer(value);
      }, setError),
    [],
  );
  if (!offer) return error ? <p role="alert">{error}</p> : null;
  return <ActionBar key={offer.selectionId} offer={offer} />;
}

const primaryCount = 4;

export function ActionBar({ offer }: { offer: Offer }) {
  const [expanded, setExpanded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const { selectionId, actions } = offer;
  const { bar, trigger, menu } = useToolbarLayout(selectionId, setError, setExpanded);

  async function perform(operation: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      await operation();
    } catch (e) {
      setError(errorMessage(e));
      setExpanded(false);
      setBusy(false);
    }
  }

  function run(action: ToolbarAction) {
    return perform(() => chooseAction(offer, action));
  }

  return (
    <main className="relative h-full select-none text-sm">
      <article ref={bar} className="toolbar-surface absolute top-3 left-3 w-max max-w-[640px]">
        <div className="flex items-center">
          <div className="grid min-w-0 auto-cols-[minmax(0,auto)] grid-flow-col gap-1">
            {actions.slice(0, primaryCount).map((action) => (
              <button
                type="button"
                key={action.id}
                title={action.label}
                disabled={busy}
                className="h-7 min-w-0 px-2"
                onClick={() => run(action)}
              >
                <ActionIcon action={action} />
                <span className="min-w-0 truncate">{action.label}</span>
              </button>
            ))}
          </div>
          {actions.length > 0 && (
            <div className="mr-1.5 ml-auto h-4 shrink-0 border-line border-r pl-1.5" />
          )}
          <button
            ref={trigger}
            type="button"
            aria-label="更多动作"
            title="更多动作"
            aria-expanded={expanded}
            aria-haspopup="menu"
            aria-controls={expanded ? "toolbar-menu" : undefined}
            disabled={busy}
            className="size-7 shrink-0 justify-center"
            onClick={() => setExpanded(!expanded)}
          >
            {busy ? (
              <LoaderCircle size={18} aria-hidden className="animate-spin" />
            ) : (
              <ControlIcon name="more" />
            )}
          </button>
        </div>
        {error && (
          <p role="alert" className="max-w-88 px-2 py-1 text-warning text-xs">
            {error}
          </p>
        )}
      </article>
      {expanded && (
        <ToolbarMenu
          ref={menu}
          actions={actions.slice(primaryCount)}
          sourceApp={offer.sourceApp}
          canDisableApp={offer.canDisableApp}
          busy={busy}
          onAction={run}
          onDisable={() => perform(() => disableSourceApp(selectionId))}
          onSettings={() => perform(openSettings)}
        />
      )}
    </main>
  );
}
