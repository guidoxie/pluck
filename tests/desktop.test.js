import { afterEach, beforeEach, expect, test } from "bun:test";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { TranslationText } from "../src/components/Markdown";
import { subscribePopup } from "../src/services/popup";
import { keyStatus, saveSettings } from "../src/services/settings";
import { useTranslation } from "../src/stores/translation";

const state = useTranslation.getState;
const selection = {
  text: "Hello",
  sourceApp: "Example",
  actionId: "translate",
  requiresConfirmation: false,
};

beforeEach(() => {
  globalThis.window = { crypto: globalThis.crypto };
  mockWindows("popup");
});

afterEach(() => {
  state().reset();
  clearMocks();
  delete globalThis.window;
});

test("only the active subscription announces readiness and receives selections", async () => {
  const ready = Promise.withResolvers();
  const calls = [];
  mockIPC(
    (cmd) => {
      calls.push(cmd);
      if (cmd === "popup_ready") ready.resolve();
    },
    { shouldMockEvents: true },
  );

  const disposeFirst = subscribePopup(state());
  disposeFirst();
  const dispose = subscribePopup(state());
  await ready.promise;
  await emit("pluck:selection", selection);
  const requestId = state().stage.requestId;
  await emit("pluck:stream-chunk", { requestId, delta: 42 });
  await emit("pluck:stream-chunk", { requestId, delta: "你好" });
  expect(state().content).toBe("你好");
  await emit("pluck:popup-hidden");
  expect(state().content).toBe("");
  expect(state().stage.status).toBe("idle");
  dispose();
  await emit("pluck:selection", selection);
  expect(calls).toEqual(["popup_ready", "start_ai_stream"]);
});

test("only the current preview can be confirmed and retries keep that confirmation", async () => {
  const ready = Promise.withResolvers();
  const starts = [];
  mockIPC(
    (cmd, args) => {
      if (cmd === "popup_ready") ready.resolve();
      if (cmd === "start_ai_stream") starts.push(args);
    },
    { shouldMockEvents: true },
  );
  const dispose = subscribePopup(state());
  await ready.promise;
  const preview = { ...selection, text: "  <b>line</b>\n**text**\n", requiresConfirmation: true };
  await emit("pluck:selection", preview);
  const stale = state().stage;
  expect(stale.status).toBe("preview");
  expect(stale.selection.text).toBe(preview.text);
  await emit("pluck:selection", preview);
  state().submit(stale);
  expect(starts).toHaveLength(0);

  const current = state().stage;
  state().submit(current);
  state().submit(current);
  const requestId = state().stage.requestId;
  expect(starts).toEqual([{ requestId, text: preview.text, confirmed: true }]);
  await emit("pluck:stream-error", { requestId, message: "offline" });
  state().submit(state().stage);
  const retry = state().stage.requestId;
  expect(starts[1]).toEqual({ requestId: retry, text: preview.text, confirmed: true });

  await emit("pluck:selection", preview);
  const hidden = state().stage;
  await emit("pluck:stream-chunk", { requestId: retry, delta: "late" });
  await emit("pluck:stream-done", { requestId: retry });
  expect(state().stage).toBe(hidden);
  expect(state().content).toBe("");
  await emit("pluck:popup-hidden");
  state().submit(hidden);
  expect(state().stage).toEqual({ status: "idle" });
  expect(starts).toHaveLength(2);

  for (const payload of [
    { text: "Hello", sourceApp: "Example", actionId: "translate" },
    { ...selection, requiresConfirmation: "false" },
    { ...selection, requiresConfirmation: null },
  ]) {
    await emit("pluck:selection", payload);
    expect(state().stage.status).toBe("selection-error");
    expect(starts).toHaveLength(2);
  }
  await emit("pluck:selection", selection);
  expect(starts[2].confirmed).toBe(false);
  dispose();
});

test("late chunks and cancellation cannot overwrite a retry", async () => {
  const cancel = Promise.withResolvers();
  mockIPC((cmd) => (cmd === "cancel_ai_stream" ? cancel.promise : undefined));
  state().select(selection);
  const first = state().stage.requestId;
  state().stream({ kind: "chunk", requestId: first, delta: "A" });
  const stopping = state().stop();
  state().stream({ kind: "chunk", requestId: first, delta: "late" });
  expect(state().content).toBe("A");

  state().select(selection);
  const second = state().stage.requestId;
  state().stream({ kind: "chunk", requestId: second, delta: "B" });
  state().stream({ kind: "chunk", requestId: first, delta: "late" });
  state().stream({ kind: "done", requestId: first });
  cancel.resolve();
  await stopping;
  expect(state().stage.status).toBe("streaming");
  state().stream({ kind: "done", requestId: second });
  expect(state().stage.status).toBe("done");
  expect(state().content).toBe("B");
});

test("a saved key only applies to its endpoint and never goes to Claude", async () => {
  const saved = {
    provider: "openai-compatible",
    command: "claude",
    model: "test",
    baseUrl: "https://one.example/v1",
    configured: true,
    hasApiKey: true,
  };
  expect(keyStatus(saved, "https://one.example/v1/")).toBe("saved");
  expect(keyStatus(saved, "https://two.example/v1")).toBe("different-address");
  let submitted;
  mockIPC((_, args) => {
    submitted = args;
    return saved;
  });
  await saveSettings({ ...saved, provider: "claude" }, "secret");
  expect(submitted.apiKey).toBeNull();
  expect(submitted.settings).not.toHaveProperty("hasApiKey");
  await expect(saveSettings(saved, "  ")).rejects.toThrow();
});

test("translations render Markdown without active links, images or raw HTML", () => {
  const text =
    "**加粗** [文本](https://example.com) ![图](https://example.com/a.png) <script>alert(1)</script>";
  const html = renderToStaticMarkup(createElement(TranslationText, { text }));
  expect(html).toContain("<strong>加粗</strong>");
  expect(html).toContain("文本");
  expect(html).not.toMatch(/<img|<a |<script|example\.com/);
});
