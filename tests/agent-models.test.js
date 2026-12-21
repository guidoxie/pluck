import { afterEach, beforeEach, expect, test } from "bun:test";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { AgentModelFields, modelChanges } from "../src/components/AgentModelFields";
import { cancelAgentModels, listAgentModels } from "../src/services/agentModels";
import { getSettings, saveSettings } from "../src/services/settings";
import { newProvider } from "../src/windows/settings/draft";

beforeEach(() => {
  globalThis.window = { crypto: globalThis.crypto };
  mockWindows("settings");
});

afterEach(() => {
  clearMocks();
  delete globalThis.window;
});

const models = [
  { id: "basic", name: "Basic", efforts: [] },
  { id: "advanced", name: "Advanced", efforts: ["low", "xhigh", "max"] },
  { id: "unknown", name: "Unknown", efforts: null },
];

test("model queries only send the agent, command and cancellable request identifier", async () => {
  const calls = [];
  mockIPC((command, value) => {
    calls.push([command, value]);
    return models.map((model) => ({ ...model, headers: "private" }));
  });
  expect(await listAgentModels("codex", "codex", "x")).toEqual(models);
  await cancelAgentModels("x");
  expect(calls).toEqual([
    ["list_agent_models", { kind: "codex", command: "codex", requestId: "x" }],
    ["cancel_agent_models", { requestId: "x" }],
  ]);
});

test("a malformed catalog cannot add a model or unsupported launch arguments", async () => {
  for (const response of [
    null,
    [models[0], models[0]],
    [null],
    ...[
      { id: "--help" },
      { name: 42 },
      { efforts: "high" },
      { efforts: ["ultra"] },
      { efforts: [""] },
    ].map((part) => [{ ...models[0], ...part }]),
  ]) {
    mockIPC(() => response);
    await expect(listAgentModels("claude", "claude", "x")).rejects.toThrow();
  }
});

test("changing model resets only incompatible known effort levels", () => {
  expect(modelChanges(models, "basic", "high").effort).toBe("");
  expect(modelChanges(models, "advanced", "medium").effort).toBe("");
  expect(modelChanges(models, "advanced", "xhigh").effort).toBe("xhigh");
  for (const model of ["unknown", "custom", ""]) {
    expect(modelChanges(models, model, "high")).toEqual({ model, effort: "high" });
  }
});

test("a selected model controls the effort list and a failed refresh preserves manual input", () => {
  const render = (model, effort, catalog = { status: "ready", models }) =>
    renderToStaticMarkup(
      createElement(AgentModelFields, {
        values: { ...newProvider("codex", []), model, effort },
        catalog,
      }),
    );
  const html = render("advanced", "xhigh");
  expect(html).toContain('role="combobox"');
  expect(html).toContain("跟随智能体");
  expect(html).toContain('value="xhigh"');
  expect(html).not.toContain('value="medium"');
  expect(render("basic", "")).toMatch(/<select[^>]*disabled/);
  expect(render("basic", "high")).toContain("请重选");
  const retained = render("basic", "", { status: "error", message: "读取失败。", models });
  expect(retained).toContain("保留上次读取");
  expect(retained).toMatch(/<select[^>]*disabled/);
  const failed = render("custom", "max", { status: "error", message: "读取失败。", models: [] });
  expect(failed).toContain("手动填写");
  expect(failed).toContain('value="custom"');
  expect(failed).toContain('value="max"');
});

test("provider-specific effort values survive saving without persisting model catalogs", async () => {
  const providers = [
    ["pi", "off"],
    ["claude", "max"],
    ["codex", "ultra"],
  ].map(([kind, effort]) => ({ ...newProvider(kind, []), effort }));
  const saved = {
    shortcut: "Option+D",
    shortcutActive: true,
    providers,
    presets: [],
    actions: [],
    blacklist: [],
    defaultProviderId: null,
  };
  mockIPC((name, args) =>
    name === "get_settings"
      ? saved
      : { ...args.settings, shortcut: saved.shortcut, shortcutActive: true, presets: [] },
  );
  const current = await getSettings();
  expect(await saveSettings(current, new Map(), [])).toEqual(saved);
});
