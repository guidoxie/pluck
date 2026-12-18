import { useCallback, useEffect, useState } from "react";
import { errorMessage, openSettings } from "../services/desktop";
import { copyResult, hidePopup, setPinned } from "../services/popup";
import { useTranslation } from "../stores/translation";
import { usePopupDrag } from "./usePopupDrag";

type Action = "pin" | "hide" | "copy" | "settings";
type Feedback = { state: "idle" | "busy" | "copied" } | { state: "error"; message: string };

async function togglePin() {
  const pinned = !useTranslation.getState().pinned;
  await setPinned(pinned);
  if (useTranslation.getState().stage.status !== "idle") {
    useTranslation.setState({ pinned });
  }
}

const actions = {
  hide: hidePopup,
  pin: togglePin,
  settings: openSettings,
  copy: () => copyResult(useTranslation.getState().content),
};

export function useCardActions() {
  const [feedback, setFeedback] = useState<Feedback>({ state: "idle" });
  const startDrag = usePopupDrag((error) =>
    setFeedback({ state: "error", message: errorMessage(error) }),
  );
  const perform = useCallback(async (action: Action) => {
    setFeedback({ state: "busy" });
    try {
      await actions[action]();
      setFeedback({ state: action === "copy" ? "copied" : "idle" });
    } catch (error) {
      setFeedback({ state: "error", message: errorMessage(error) });
    }
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") void perform("hide");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [perform]);

  useEffect(() => {
    if (feedback.state !== "copied") return;
    const timeout = window.setTimeout(() => setFeedback({ state: "idle" }), 1500);
    return () => window.clearTimeout(timeout);
  }, [feedback.state]);

  return { feedback, perform, startDrag };
}
