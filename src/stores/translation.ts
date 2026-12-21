import { create } from "zustand";
import { errorMessage, newId } from "../services/desktop";
import {
  cancelStream,
  followUpStream,
  retryLastStream,
  type Selection,
  type StreamEvent,
  setPinned,
  startStream,
} from "../services/popup";

type TurnBase = {
  id: string;
  question: string | null;
  content: string;
};

export type Turn =
  | (TurnBase & { status: "streaming" | "stopping" | "stopped" | "done" })
  | (TurnBase & { status: "error"; error: string });

export type Stage =
  | { status: "idle" }
  | { status: "selection-error"; message: string }
  | {
      status: "active";
      selection: Selection;
      turns: Turn[];
      activeRequestId: string | null;
    };

export function lastTurn(turns: readonly Turn[]): Turn | undefined {
  return turns[turns.length - 1];
}

export function isWorking(stage: Stage): boolean {
  if (stage.status !== "active") return false;
  const last = lastTurn(stage.turns);
  return last?.status === "streaming" || last?.status === "stopping";
}

export function hasInitialDone(stage: Stage): boolean {
  return (
    stage.status === "active" && stage.selection.kind === "ai" && stage.turns[0]?.status === "done"
  );
}

export function canFollowUp(stage: Stage): boolean {
  return hasInitialDone(stage) && !isWorking(stage);
}

export function latestContent(stage: Stage): string {
  if (stage.status !== "active") return "";
  for (let i = stage.turns.length - 1; i >= 0; i--) {
    if (stage.turns[i].content.length > 0) return stage.turns[i].content;
  }
  return "";
}

interface Translation {
  stage: Stage;
  pinned: boolean;
  pinError: string | null;
  draft: string;
  select: (selection: Selection) => void;
  setDraft: (value: string) => void;
  followUp: (question: string) => void;
  retryLast: () => void;
  stream: (event: StreamEvent) => void;
  stop: () => void;
  error: (message: string) => void;
  reset: () => void;
}

export const useTranslation = create<Translation>((set, get) => {
  function ensurePinned() {
    if (get().pinned || get().stage.status !== "active") return;
    setPinned(true)
      .then(() => {
        if (get().stage.status === "active") set({ pinned: true, pinError: null });
      })
      .catch((error) => {
        if (get().stage.status === "active") set({ pinError: errorMessage(error) });
      });
  }

  function replaceActiveTurn(
    requestId: string,
    build: (turn: Turn) => Turn,
    activeRequestId: string | null,
  ) {
    const current = get().stage;
    if (current.status !== "active" || current.activeRequestId !== requestId) return;
    const activeTurn = lastTurn(current.turns);
    if (!activeTurn || activeTurn.id !== requestId) return;
    set({
      stage: {
        ...current,
        turns: [...current.turns.slice(0, -1), build(activeTurn)],
        activeRequestId,
      },
    });
  }

  function startInitial(selection: Selection, keepPinned: boolean) {
    const requestId = newId();
    set((state) => ({
      stage: {
        status: "active",
        selection,
        turns: [{ id: requestId, question: null, content: "", status: "streaming" }],
        activeRequestId: requestId,
      },
      pinned: keepPinned ? state.pinned : false,
      pinError: null,
      draft: "",
    }));
    startStream(requestId, selection.selectionId).catch((error) => {
      get().stream({ kind: "error", requestId, message: errorMessage(error) });
    });
  }

  return {
    stage: { status: "idle" },
    pinned: false,
    pinError: null,
    draft: "",
    select(selection) {
      startInitial(selection, false);
    },
    setDraft(value) {
      const previous = get().draft;
      set({ draft: value });
      if (!previous.trim() && value.trim()) ensurePinned();
    },
    followUp(question) {
      const { stage } = get();
      const trimmed = question.trim();
      if (stage.status !== "active" || !canFollowUp(stage) || !trimmed) return;
      ensurePinned();
      const requestId = newId();
      const nextTurn: Turn = {
        id: requestId,
        question: trimmed,
        content: "",
        status: "streaming",
      };
      set({
        stage: {
          ...stage,
          turns: [...stage.turns, nextTurn],
          activeRequestId: requestId,
        },
        draft: "",
      });
      followUpStream(requestId, stage.selection.selectionId, trimmed).catch((error) => {
        get().stream({ kind: "error", requestId, message: errorMessage(error) });
      });
    },
    retryLast() {
      const { stage } = get();
      if (stage.status !== "active" || isWorking(stage)) return;
      if (stage.turns.length <= 1) {
        startInitial(stage.selection, true);
        return;
      }
      const last = stage.turns[stage.turns.length - 1];
      const requestId = newId();
      const replaced: Turn = {
        id: requestId,
        question: last.question,
        content: "",
        status: "streaming",
      };
      set({
        stage: {
          ...stage,
          turns: [...stage.turns.slice(0, -1), replaced],
          activeRequestId: requestId,
        },
      });
      retryLastStream(requestId, stage.selection.selectionId).catch((error) => {
        get().stream({ kind: "error", requestId, message: errorMessage(error) });
      });
    },
    stream(event) {
      const { stage } = get();
      if (stage.status !== "active" || stage.activeRequestId !== event.requestId) return;
      const last = lastTurn(stage.turns);
      if (!last || last.id !== event.requestId || last.status !== "streaming") return;

      switch (event.kind) {
        case "chunk":
          replaceActiveTurn(
            event.requestId,
            (turn) => ({
              id: turn.id,
              question: turn.question,
              content: turn.content + event.delta,
              status: "streaming",
            }),
            stage.activeRequestId,
          );
          break;
        case "done":
          replaceActiveTurn(
            event.requestId,
            (turn) =>
              turn.content.trim()
                ? { id: turn.id, question: turn.question, content: turn.content, status: "done" }
                : {
                    id: turn.id,
                    question: turn.question,
                    content: turn.content,
                    status: "error",
                    error: "动作没有返回内容。",
                  },
            null,
          );
          break;
        case "error":
          replaceActiveTurn(
            event.requestId,
            (turn) => ({
              id: turn.id,
              question: turn.question,
              content: turn.content,
              status: "error",
              error: event.message,
            }),
            null,
          );
          break;
      }
    },
    async stop() {
      const { stage } = get();
      if (stage.status !== "active" || !stage.activeRequestId) return;
      const requestId = stage.activeRequestId;
      const last = lastTurn(stage.turns);
      if (!last || last.id !== requestId || last.status !== "streaming") return;

      replaceActiveTurn(
        requestId,
        (turn) => ({
          id: turn.id,
          question: turn.question,
          content: turn.content,
          status: "stopping",
        }),
        requestId,
      );
      try {
        await cancelStream(requestId);
        replaceActiveTurn(
          requestId,
          (turn) => ({
            id: turn.id,
            question: turn.question,
            content: turn.content,
            status: "stopped",
          }),
          null,
        );
      } catch (error) {
        replaceActiveTurn(
          requestId,
          (turn) => ({
            id: turn.id,
            question: turn.question,
            content: turn.content,
            status: "error",
            error: errorMessage(error),
          }),
          null,
        );
      }
    },
    error: (message) =>
      set({ stage: { status: "selection-error", message }, pinError: null, draft: "" }),
    reset: () => set({ stage: { status: "idle" }, pinned: false, pinError: null, draft: "" }),
  };
});
