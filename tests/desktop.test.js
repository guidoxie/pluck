import { afterEach, beforeEach, expect, test } from "bun:test";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { TranslationText } from "../src/components/Markdown";
import { subscribePopup } from "../src/services/popup";
import { chooseAction, parseOffer, subscribeToolbar } from "../src/services/toolbar";
import { useTranslation } from "../src/stores/translation";
import { ActionBar } from "../src/windows/ToolbarWindow";

const state = useTranslation.getState;
const selection = {
  text: "Hello",
  sourceApp: "Example",
  actionId: "translate",
  selectionId: "7",
  label: "翻译",
  kind: "ai",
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
  expect(calls).toEqual(["popup_ready", "start_action"]);
});

test("the toolbar never displays selection text and waits for a single action click", async () => {
  mockWindows("toolbar");
  const calls = [];
  const ready = Promise.withResolvers();
  mockIPC(
    (cmd, args) => {
      calls.push([cmd, args]);
      if (cmd === "toolbar_ready") ready.resolve();
    },
    { shouldMockEvents: true },
  );
  let current;
  const dispose = subscribeToolbar(
    (value) => {
      current = value;
    },
    (message) => {
      throw new Error(message);
    },
  );
  await ready.promise;
  const actions = [{ id: "json", label: "格式化 JSON", kind: "tool" }];
  const data = {
    selectionId: "5",
    sourceApp: "微信",
    canDisableApp: true,
    actions,
  };
  await emit("pluck:toolbar", { ...data, preview: "示例词" });
  expect(current).toEqual(data);
  const html = renderToStaticMarkup(createElement(ActionBar, { offer: current }));
  expect(html).not.toContain("示例词");
  expect(html).not.toContain("选区不确定");
  expect(html).not.toContain("<pre");
  expect(html).toContain("格式化 JSON");
  expect(calls.map(([cmd]) => cmd)).toEqual(["toolbar_ready"]);
  await chooseAction(current, actions[0]);
  expect(calls[1]).toEqual(["choose_action", { selectionId: "5", actionId: "json" }]);
  await emit("pluck:toolbar-hidden");
  expect(current).toBeNull();
  await emit("pluck:toolbar", { ...data, sourceApp: "Example", selectionId: "6" });
  await chooseAction(current, actions[0]);
  expect(calls[2]).toEqual(["choose_action", { selectionId: "6", actionId: "json" }]);
  expect(parseOffer({ ...data, actions: [{ ...actions[0], kind: "unknown" }] })).toBeNull();
  dispose();
});

test("the card can only retry the chosen action, never sending text or code back to Rust", async () => {
  const ready = Promise.withResolvers();
  const starts = [];
  mockIPC(
    (cmd, args) => {
      if (cmd === "popup_ready") ready.resolve();
      if (cmd === "start_action") starts.push(args);
    },
    { shouldMockEvents: true },
  );
  const dispose = subscribePopup(state());
  await ready.promise;
  const formatted = { ...selection, actionId: "json", label: "格式化 JSON", kind: "tool" };
  await emit("pluck:selection", formatted);
  const stale = state().stage;
  expect(starts).toEqual([{ requestId: stale.requestId, selectionId: "7" }]);
  await emit("pluck:stream-error", { requestId: stale.requestId, message: "error" });
  const failed = state().stage;
  state().submit(failed);
  state().submit(failed);
  const retry = state().stage.requestId;
  expect(starts).toHaveLength(2);
  expect(starts[1]).toEqual({ requestId: retry, selectionId: "7" });
  await emit("pluck:stream-chunk", { requestId: stale.requestId, delta: "late" });
  await emit("pluck:stream-chunk", { requestId: retry, delta: "  **bold** <b>Text</b>" });
  await emit("pluck:stream-done", { requestId: retry });
  expect(state().content).toBe("  **bold** <b>Text</b>");
  await emit("pluck:popup-hidden");
  state().submit(failed);
  expect(state().stage).toEqual({ status: "idle" });
  for (const payload of [
    { ...selection, kind: "other" },
    { ...selection, selectionId: null },
    { ...selection, text: " " },
    { ...selection, actionId: 0 },
  ]) {
    await emit("pluck:selection", payload);
    expect(state().stage.status).toBe("selection-error");
  }
  expect(starts).toHaveLength(2);
  dispose();
});

test("late chunks and cancellation cannot overwrite a retry", async () => {
  const cancel = Promise.withResolvers();
  mockIPC((cmd) => (cmd === "cancel_action" ? cancel.promise : undefined));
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

test("translations render Markdown without active links, images or raw HTML", () => {
  const text =
    "**加粗** [文本](https://example.com) ![图](https://example.com/a.png) <script>alert(1)</script>";
  const html = renderToStaticMarkup(createElement(TranslationText, { text }));
  expect(html).toContain("<strong>加粗</strong>");
  expect(html).toContain("文本");
  expect(html).not.toMatch(/<img|<a |<script|example\.com/);
});
