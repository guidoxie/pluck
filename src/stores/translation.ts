import { create } from "zustand";
import { errorMessage } from "../services/desktop";
import { cancelStream, type Selection, type StreamEvent, startStream } from "../services/popup";

type Request = { requestId: string; selection: Selection };
type Stage =
  | { status: "idle" }
  | { status: "selection-error"; message: string }
  | (Request & { status: "preview" | "streaming" | "stopping" | "stopped" | "done" })
  | (Request & { status: "error"; message: string });

interface Translation {
  stage: Stage;
  content: string;
  pinned: boolean;
  select: (selection: Selection) => void;
  submit: (request: Request) => void;
  stream: (event: StreamEvent) => void;
  stop: () => void;
  error: (message: string) => void;
  reset: () => void;
}

export const useTranslation = create<Translation>((set, get) => {
  function begin(selection: Selection, confirmed: boolean) {
    const requestId = crypto.getRandomValues(new Uint32Array(4)).join("-");
    if (selection.requiresConfirmation && !confirmed) {
      set({ stage: { status: "preview", requestId, selection }, content: "" });
      return;
    }
    set({ stage: { status: "streaming", requestId, selection }, content: "" });
    startStream(requestId, selection.text, confirmed).catch((error) => {
      get().stream({ kind: "error", requestId, message: errorMessage(error) });
    });
  }

  return {
    stage: { status: "idle" },
    content: "",
    pinned: false,
    select: (selection) => begin(selection, false),
    submit(request) {
      // A queued click must never confirm a newer selection, even with identical text.
      const { stage } = get();
      if (stage !== request || stage.status === "streaming" || stage.status === "stopping") return;
      begin(request.selection, request.selection.requiresConfirmation);
    },
    stream(event) {
      const { stage, content } = get();
      if (stage.status !== "streaming" || stage.requestId !== event.requestId) return;
      switch (event.kind) {
        case "chunk":
          set({ content: content + event.delta });
          break;
        case "done":
          set({
            stage: content.trim()
              ? { ...stage, status: "done" }
              : { ...stage, status: "error", message: "翻译服务没有返回内容。" },
          });
          break;
        case "error":
          set({ stage: { ...stage, status: "error", message: event.message } });
      }
    },
    async stop() {
      const { stage } = get();
      if (stage.status !== "streaming") return;
      const stopping = { ...stage, status: "stopping" } as const;
      set({ stage: stopping });
      try {
        await cancelStream(stage.requestId);
        if (get().stage === stopping) set({ stage: { ...stage, status: "stopped" } });
      } catch (error) {
        if (get().stage === stopping) {
          set({ stage: { ...stage, status: "error", message: errorMessage(error) } });
        }
      }
    },
    error: (message) => set({ stage: { status: "selection-error", message }, content: "" }),
    reset: () => set({ stage: { status: "idle" }, content: "", pinned: false }),
  };
});
