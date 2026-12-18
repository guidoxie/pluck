import { afterEach, beforeEach, expect, test } from "bun:test";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { ToolbarMenu } from "../src/components/ToolbarMenu";
import { onWindowError } from "../src/services/settings";
import {
  disableSourceApp,
  parseOffer,
  sizeToolbar,
  subscribeToolbar,
} from "../src/services/toolbar";
import { ActionBar } from "../src/windows/ToolbarWindow";

const actions = ["译文", "摘要", "解释", "润色", "格式化 JSON", "时间戳转日期"].map((label, i) => ({
  id: String(i),
  label,
  kind: i < 4 ? "ai" : "tool",
}));
const offer = {
  actions,
  selectionId: "55",
  sourceApp: "Sample",
  canDisableApp: true,
};

beforeEach(() => {
  globalThis.window = { crypto: globalThis.crypto };
  mockWindows("toolbar");
});
afterEach(() => {
  clearMocks();
  delete globalThis.window;
});

function mockRetries() {
  const timers = new Map();
  window.setTimeout = (fn, delay) => {
    const id = timers.size + 1;
    timers.set(id, { fn, delay });
    return id;
  };
  window.clearTimeout = (id) => timers.delete(id);
  return async () => {
    await Bun.sleep(0);
    const pending = [...timers.values()];
    timers.clear();
    for (const { fn } of pending) fn();
    return pending.map(({ delay }) => delay);
  };
}

test("a failed readiness notification reconnects once without retaining previous listeners", async () => {
  const tick = mockRetries();
  const commands = [];
  mockIPC(
    (name) => {
      commands.push(name);
      if (commands.length === 1) throw new Error("temporarily unavailable");
    },
    { shouldMockEvents: true },
  );
  const events = [];
  const dispose = subscribeToolbar(
    (offer) => events.push(offer),
    (error) => events.push(error),
  );
  expect(await tick()).toEqual([250]);
  expect(await tick()).toEqual([]);
  await emit("pluck:toolbar", { ...offer, text: "private" });
  await emit("pluck:toolbar-hidden");
  dispose();
  await emit("pluck:toolbar", offer);
  expect(events).toEqual([offer, null]);
  expect(commands).toEqual(["toolbar_ready", "toolbar_ready"]);
});

test("partial registrations are released before each retry and persistent failure is reported once", async () => {
  const tick = mockRetries();
  const calls = [];
  mockIPC((cmd, args) => {
    if (cmd === "plugin:event|listen") {
      if (args.event === "pluck:toolbar-hidden") throw new Error("not available");
      calls.push("show");
      return args.handler;
    }
    if (cmd === "plugin:event|unlisten") calls.push("release");
    else calls.push([cmd, args]);
  });
  const errors = [];
  const dispose = subscribeToolbar(
    () => {},
    (error) => errors.push(error),
  );
  expect(await tick()).toEqual([250]);
  expect(await tick()).toEqual([1000]);
  expect(await tick()).toEqual([]);
  dispose();
  expect(calls).toEqual([
    "show",
    "release",
    "show",
    "release",
    "show",
    "release",
    ["toolbar_ready", { ready: false }],
  ]);
  expect(errors).toHaveLength(1);
});

test("disposing a toolbar subscription cancels retries and releases late listeners", async () => {
  const tick = mockRetries();
  const pending = Promise.withResolvers();
  const events = [];
  mockIPC((cmd, args) => {
    events.push(cmd);
    if (cmd === "plugin:event|listen") {
      if (events.length === 1) throw new Error("not available");
      return pending.promise.then(() => args.handler);
    }
  });
  const subscribe = () =>
    subscribeToolbar(
      () => {},
      (error) => events.push(error),
    );
  const dispose = subscribe();
  await Bun.sleep(0);
  dispose();
  expect(await tick()).toEqual([]);
  subscribe()();
  pending.resolve();
  expect(await tick()).toEqual([]);
  expect(events).toEqual(["plugin:event|listen", "plugin:event|listen", "plugin:event|unlisten"]);
});

test("a failed cleanup during a connection outage still permits a fresh subscription", async () => {
  const tick = mockRetries();
  const errors = [];
  let attempts = 0;
  mockIPC((cmd, args) => {
    if (cmd === "plugin:event|listen") return args.handler;
    if (cmd === "toolbar_ready" && ++attempts === 1) throw new Error("offline");
    if (cmd === "plugin:event|unlisten" && attempts === 1) throw new Error("cleanup failed");
  });
  const dispose = subscribeToolbar(
    () => {},
    (error) => errors.push(error),
  );
  expect(await tick()).toEqual([250]);
  expect(await tick()).toEqual([]);
  expect(attempts).toBe(2);
  expect(errors).toContain("cleanup failed");
  dispose();
});

test("settings receive a retry notice when the result card is unavailable", async () => {
  mockWindows("settings");
  mockIPC(() => {}, { shouldMockEvents: true });
  const messages = [];
  const dispose = onWindowError((message) => messages.push(message));
  const message = "结果卡片初始化超时。请回到原应用重新选中文字，按 Option+D 重试。";
  await emit("pluck:window-error", { message });
  await emit("pluck:window-error", { message: 5 });
  dispose();
  await emit("pluck:window-error", { message });
  expect(messages).toEqual([message]);
});

test("the strip shows four configured actions and the menu without a copy button", () => {
  const render = (list) =>
    renderToStaticMarkup(createElement(ActionBar, { offer: { ...offer, actions: list } }));
  const html = render(actions);
  expect(html).toContain("润色");
  expect(html).not.toContain("格式化 JSON");
  expect(html).not.toContain("复制");
  expect(html.match(/<button /g)).toHaveLength(5);
  expect(html).toContain('aria-expanded="false"');
  expect(html).toContain('aria-haspopup="menu"');
  expect(render([])).toContain('aria-label="更多动作"');
});

test("overflow follows configured order, with separate app and settings controls", () => {
  const render = (list, canDisableApp) =>
    renderToStaticMarkup(
      createElement(ToolbarMenu, {
        actions: list,
        sourceApp: offer.sourceApp,
        canDisableApp,
        busy: false,
      }),
    );
  const html = render(actions.slice(4), true);
  expect(html).toMatch(/格式化 JSON.*时间戳转日期.*<hr.*在此应用中禁用.*更多设置…/);
  expect(html).toContain("Sample");
  const empty = render([], false);
  expect(empty).not.toContain("<hr");
  expect(empty).toContain("disabled");
  expect(empty).toContain("更多设置…");
});

test("disabling an app only references the captured selection", async () => {
  const calls = [];
  mockIPC((cmd, args) => calls.push([cmd, args]));
  await disableSourceApp(offer.selectionId);
  expect(calls).toEqual([["disable_source_app", { selectionId: "55" }]]);
  expect(parseOffer({ ...offer, canDisableApp: "true" })).toBeNull();
  expect(parseOffer({ ...offer, sourceApp: null })).toBeNull();
});

test("panel sizing sends both surfaces and validates offsets", async () => {
  const menu = { triggerX: 334, width: 138, height: 171 };
  const layout = { barX: 12, barY: 12, menuX: 346, menuY: 47, menuHeight: 171 };
  mockIPC((cmd, args) => {
    expect(cmd).toBe("size_toolbar");
    expect(args).toEqual({ selectionId: "55", width: 370, height: 42, menu });
    return layout;
  });
  expect(await sizeToolbar("55", 370, 42, menu)).toEqual(layout);
  for (const value of [null, { ...layout, barX: -1 }, { ...layout, menuHeight: Number.NaN }]) {
    mockIPC(() => value);
    await expect(sizeToolbar("55", 370, 42, null)).rejects.toThrow();
  }
});
