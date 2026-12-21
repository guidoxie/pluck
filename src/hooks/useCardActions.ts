import { useCallback, useEffect, useState } from "react";
import { errorMessage, openSettings } from "../services/desktop";
import { copyResult, hidePopup, setPinned } from "../services/popup";
import { isWorking, lastTurn, useTranslation } from "../stores/translation";
import { usePopupDrag } from "./usePopupDrag";

type Action = "pin" | "hide" | "settings";
type Feedback = { state: "idle" | "busy" } | { state: "error"; message: string };

async function togglePin() {
  const pinned = !useTranslation.getState().pinned;
  await setPinned(pinned);
  if (useTranslation.getState().stage.status !== "idle") {
    useTranslation.setState({ pinned, pinError: null });
  }
}

const actions = {
  hide: hidePopup,
  pin: togglePin,
  settings: openSettings,
};

export function useCardActions() {
  const [feedback, setFeedback] = useState<Feedback>({ state: "idle" });
  const [copiedTurnId, setCopiedTurnId] = useState<string | null>(null);
  const startDrag = usePopupDrag((error) =>
    setFeedback({ state: "error", message: errorMessage(error) }),
  );
  const perform = useCallback(async (action: Action) => {
    setFeedback({ state: "busy" });
    try {
      await actions[action]();
      setFeedback({ state: "idle" });
    } catch (error) {
      setFeedback({ state: "error", message: errorMessage(error) });
    }
  }, []);

  const copyTurn = useCallback(async (turnId: string, text: string) => {
    try {
      await copyResult(text);
      setCopiedTurnId(turnId);
    } catch (error) {
      setFeedback({ state: "error", message: errorMessage(error) });
    }
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.isComposing || event.keyCode === 229) return;
      const { stage, stop } = useTranslation.getState();
      if (isWorking(stage)) {
        event.preventDefault();
        if (stage.status === "active" && lastTurn(stage.turns)?.status === "streaming") {
          void stop();
        }
        return;
      }
      const active = document.activeElement;
      if (active instanceof HTMLTextAreaElement || active instanceof HTMLInputElement) {
        event.preventDefault();
        active.blur();
        return;
      }
      void perform("hide");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [perform]);

  useEffect(() => {
    if (!copiedTurnId) return;
    const timeout = window.setTimeout(() => setCopiedTurnId(null), 1500);
    return () => window.clearTimeout(timeout);
  }, [copiedTurnId]);

  return { feedback, copiedTurnId, perform, copyTurn, startDrag };
}
