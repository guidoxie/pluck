import { afterEach, beforeEach, expect, test } from "bun:test";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { onShowGeneral } from "../src/services/settings";
import { checkAccessibility, loginItem, setShortcut } from "../src/services/system";
import { General } from "../src/windows/settings/General";
import { recordShortcut } from "../src/windows/settings/ShortcutRecorder";

beforeEach(() => {
  globalThis.window = { crypto: globalThis.crypto };
  mockWindows("settings");
});

afterEach(() => {
  clearMocks();
  delete globalThis.window;
});

test("recording uses physical keys with macOS modifiers in a stable order", () => {
  expect(recordShortcut({ code: "AltRight", altKey: true })).toBeNull();
  expect(recordShortcut({ code: "KeyD", key: "∂", altKey: true })).toEqual({ value: "Option+D" });
  expect(recordShortcut({ code: "Digit7", ctrlKey: true, shiftKey: true })).toEqual({
    value: "Control+Shift+7",
  });
  expect(recordShortcut({ code: "Space", altKey: true, metaKey: true })).toEqual({
    value: "Option+Command+Space",
  });
  expect(recordShortcut({ code: "F12", metaKey: true })).toEqual({ value: "Command+F12" });
  for (const event of [
    { code: "KeyD" },
    { code: "Digit2", shiftKey: true },
    { code: "KeyC", metaKey: true },
    { code: "F13", altKey: true },
    { code: "Enter", ctrlKey: true },
  ]) {
    expect(recordShortcut(event).error).toBeTruthy();
  }
});

test("general settings show the configured shortcut, recovery controls and system options", () => {
  const html = renderToStaticMarkup(
    createElement(General, { shortcut: "Control+G", active: false, binding: { state: "idle" } }),
  );
  for (const label of [
    "Control+G",
    "未注册",
    "重试",
    "恢复默认",
    "立即生效",
    "辅助功能",
    "开机自启",
  ]) {
    expect(html).toContain(label);
  }
  expect(html).toContain('role="switch"');
});

test("recording and resetting send only the new shortcut and propagate conflicts", async () => {
  const calls = [];
  mockIPC((name, args) => {
    calls.push([name, args]);
    if (args.shortcut === "Control+J") throw new Error("conflict");
  });
  await setShortcut("Control+Shift+G");
  await setShortcut("Option+D");
  await expect(setShortcut("Control+J")).rejects.toThrow("conflict");
  expect(calls).toEqual([
    ["set_shortcut", { shortcut: "Control+Shift+G" }],
    ["set_shortcut", { shortcut: "Option+D" }],
    ["set_shortcut", { shortcut: "Control+J" }],
  ]);
});

test("a rejected shortcut leaves the current key visible with an explanation", () => {
  const html = renderToStaticMarkup(
    createElement(General, {
      shortcut: "Option+D",
      active: true,
      binding: { state: "error", message: "快捷键冲突" },
    }),
  );
  expect(html).toContain("快捷键冲突");
  expect(html).toContain("Option+D");
  expect(html).toContain("原快捷键仍然有效");
});

test("login item reads never enable autostart and approval remains distinct", async () => {
  const calls = [];
  mockIPC((name, args) => {
    calls.push([name, args]);
    return args.enabled ? "requiresApproval" : "disabled";
  });
  expect(await loginItem()).toBe("disabled");
  expect(await loginItem(true)).toBe("requiresApproval");
  expect(await loginItem(false)).toBe("disabled");
  expect(calls).toEqual([
    ["login_item", { enabled: null }],
    ["login_item", { enabled: true }],
    ["login_item", { enabled: false }],
  ]);
  for (const item of ["unbundled", "unsupported", "enabled", "notFound"]) {
    mockIPC(() => item);
    expect(await loginItem()).toBe(item);
  }
  mockIPC(() => "unknown");
  await expect(loginItem()).rejects.toThrow();
  await expect(checkAccessibility()).rejects.toThrow();
  mockIPC(() => true);
  expect(await checkAccessibility()).toBe(true);
});

test("tray permission check opens general settings only while subscribed", async () => {
  mockIPC(() => {}, { shouldMockEvents: true });
  let count = 0;
  const release = onShowGeneral(
    () => count++,
    (message) => {
      throw new Error(message);
    },
  );
  await Promise.resolve();
  await emit("pluck:show-general", null);
  expect(count).toBe(1);
  release();
  await emit("pluck:show-general", null);
  expect(count).toBe(1);
});
