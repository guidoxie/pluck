import { afterEach, beforeEach, expect, test } from "bun:test";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { ProviderFields } from "../src/components/ProviderFields";
import { detectAgents, getSettings, saveSettings } from "../src/services/settings";
import { AgentPicker } from "../src/windows/settings/AgentPicker";
import { editProvider, newAction, newProvider, prepareTrial } from "../src/windows/settings/draft";

beforeEach(() => {
  globalThis.window = { crypto: globalThis.crypto };
  mockWindows("settings");
});

afterEach(() => {
  clearMocks();
  delete globalThis.window;
});

const detected = [
  { kind: "codex", path: "/usr/local/bin/codex" },
  { kind: "claude", path: "/Applications/Personal Tools/claude" },
  { kind: "pi", path: null },
  { kind: "agy", path: "/Users/test/.local/bin/agy" },
];

test("detection only asks for supported executables and preserves missing results", async () => {
  const calls = [];
  mockIPC((command, args) => {
    calls.push([command, args]);
    return detected;
  });
  expect(await detectAgents()).toEqual(detected);
  expect(calls).toEqual([["detect_agents", {}]]);
});

test("detection rejects duplicate, incomplete or unrecognized responses", async () => {
  for (const record of [
    detected[0],
    { kind: "gemini", path: null },
    { kind: "pi", path: "pi" },
    { kind: "pi", path: 42 },
    null,
  ]) {
    mockIPC(() => [detected[0], detected[1], detected[3], record]);
    await expect(detectAgents()).rejects.toThrow();
  }
  mockIPC(() => detected.slice(1));
  await expect(detectAgents()).rejects.toThrow();
});

test("the picker keeps all four choices when detection is incomplete or fails", () => {
  const render = (scan) => renderToStaticMarkup(createElement(AgentPicker, { scan }));
  const ready = render({
    state: "ready",
    agents: [detected[2], detected[0], detected[1], detected[3]],
  });
  expect(ready).toContain("已检测到 Codex、Claude Code、Antigravity");
  expect(ready).toMatch(/已检测到.*Codex.*Claude Code.*Antigravity.*手动指定路径.*Pi/);
  const failed = render({ state: "error", message: "不可用" });
  expect(failed).toContain("重试");
  expect(failed).toMatch(/手动指定路径.*Codex.*Claude Code.*Pi.*Antigravity/);
  expect(render({ state: "loading" })).toContain("正在检测");
});

test("each service shows only the settings for its provider", () => {
  const render = (kind, detectedPath) =>
    renderToStaticMarkup(
      createElement(ProviderFields, {
        values: newProvider(kind, []),
        detectedPath,
        keyStatus: "none",
      }),
    );
  for (const { kind, path } of detected) {
    const form = render(kind, path);
    expect(form).toContain("推理强度");
    expect(form).toContain(path ?? "未检测到");
    expect(form).not.toContain("接口密钥");
  }
  expect(render("codex")).toContain("config.toml");
  expect(render("agy")).toContain("本地日志副本");
  const api = render("openai-compatible");
  expect(api).toContain("接口密钥");
  expect(api).not.toContain("推理强度");
});

test("adding an agent twice gives independent services with CLI defaults", () => {
  for (const [kind, name] of [
    ["codex", "Codex"],
    ["claude", "Claude Code"],
    ["pi", "Pi"],
    ["agy", "Antigravity"],
  ]) {
    const first = newProvider(kind, []);
    const second = newProvider(kind, [first]);
    expect(first).toMatchObject({
      name,
      command: kind,
      model: "",
      effort: "",
      baseUrl: "",
      hasApiKey: false,
    });
    expect(second.id).not.toBe(first.id);
    expect(second.name).toBe(`${name} 2`);
  }
});

test("legacy Claude bindings survive adding agents, and agent settings never send keys", async () => {
  const old = { ...newProvider("claude", []), name: "旧服务", command: "/custom/claude" };
  const action = { ...newAction("ai"), label: "总结", systemPrompt: "总结", providerId: old.id };
  const saved = {
    shortcut: "Option+D",
    shortcutActive: true,
    providers: [{ ...old, effort: undefined }],
    defaultProviderId: old.id,
    actions: [action],
    presets: [],
    blacklist: [],
  };
  mockIPC(() => saved);
  const settings = await getSettings();
  expect(settings.providers).toEqual([old]);
  const codex = { ...newProvider("codex", []), model: "example", effort: "high" };
  const pi = { ...newProvider("pi", []), command: "/opt/agent tools/pi", effort: "low" };
  const next = { ...settings, providers: [old, codex, pi] };
  mockIPC((name, args) => {
    expect(name).toBe("save_settings");
    expect(args.apiKeys).toEqual({});
    return { ...args.settings, shortcut: saved.shortcut, shortcutActive: true, presets: [] };
  });
  expect(await saveSettings(next, new Map([[pi.id, "ignored"]]), [])).toEqual(next);
  const draft = { values: next, keys: new Map() };
  const trial = { ...action, providerId: codex.id };
  const edited = editProvider(draft, codex.id, { effort: "medium" });
  expect(prepareTrial(trial, edited, next).kind).toBe("blocked");
  expect(prepareTrial(action, edited, next).button).toContain(old.name);
  for (const invalid of [{ effort: "extra" }, { kind: "gemini" }, { kind: "openai-compatible" }]) {
    mockIPC(() => ({ ...saved, providers: [{ ...codex, ...invalid }] }));
    await expect(getSettings()).rejects.toThrow();
  }
});
