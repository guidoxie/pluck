import { create } from "zustand";
import { errorMessage, newId } from "../services/desktop";
import { cancelStream, type Selection, type StreamEvent, startStream } from "../services/popup";

type Request = { requestId: string; selection: Selection };
type Stage =
  | { status: "idle" }
  | { status: "selection-error"; message: string }
  | (Request & { status: "streaming" | "stopping" | "stopped" | "done" })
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
  function begin(selection: Selection) {
    const requestId = newId();
    set({ stage: { status: "streaming", requestId, selection }, content: "" });
    startStream(requestId, selection.selectionId).catch((error) => {
      get().stream({ kind: "error", requestId, message: errorMessage(error) });
    });
  }

  return {
    stage: { status: "idle" },
    content: "",
    pinned: false,
    select: begin,
    submit(request) {
      // Only retry the current execution, including when a newer selection has identical text.
      const { stage } = get();
      if (stage !== request || stage.status === "streaming" || stage.status === "stopping") return;
      begin(request.selection);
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
              : { ...stage, status: "error", message: "动作没有返回内容。" },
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
