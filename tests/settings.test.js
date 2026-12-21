import { afterEach, beforeEach, expect, test } from "bun:test";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { AppBlacklistCard } from "../src/components/AppBlacklistCard";
import {
  cancelTestAction,
  getSettings,
  keyStatus,
  onAppDisabled,
  onProviderNeeded,
  resolveBlacklistApps,
  saveSettings,
  testAction,
} from "../src/services/settings";
import { Actions } from "../src/windows/settings/Actions";
import { Blacklist } from "../src/windows/settings/Blacklist";
import {
  dedupeBlacklist,
  editProvider,
  mergeDisabledApp,
  mergeShortcut,
  moveAction,
  newAction,
  newProvider,
  prepareTrial,
  removeBlacklistApp,
} from "../src/windows/settings/draft";

const first = {
  id: "first",
  name: "工作",
  kind: "openai-compatible",
  baseUrl: "https://one.example/v1",
  command: "",
  model: "example",
  effort: "",
  hasApiKey: true,
};
const second = { ...first, id: "second", name: "阅读" };
const cli = { ...newProvider("claude", []), id: "cli" };
const ai = { ...newAction("ai"), id: "translate", label: "翻译", systemPrompt: "翻译原文" };
const tool = { ...newAction("tool"), id: "json", label: "JSON 格式化" };
const saved = {
  shortcut: "Option+D",
  shortcutActive: true,
  providers: [first, second, cli],
  actions: [ai, tool],
  presets: [ai, tool],
  blacklist: ["com.apple.Safari"],
  defaultProviderId: "first",
};
const draft = { values: saved, keys: new Map() };

beforeEach(() => {
  globalThis.window = { crypto: globalThis.crypto };
  mockWindows("settings");
});

afterEach(() => {
  clearMocks();
  delete globalThis.window;
});

test("settings reject malformed providers, actions and legacy payloads", async () => {
  for (const payload of [
    { provider: "claude", configured: true },
    { ...saved, providers: [{ ...first, hasApiKey: "yes" }] },
    { ...saved, actions: [{ ...tool, kind: "shell" }] },
    { ...saved, presets: [{ ...ai, providerId: false }] },
    { ...saved, shortcutActive: "yes" },
    { ...saved, shortcut: 123 },
    { ...saved, blacklist: [123] },
    { ...saved, defaultProviderId: undefined },
  ]) {
    mockIPC(() => payload);
    await expect(getSettings()).rejects.toThrow();
  }
  mockIPC(() => ({ ...saved, providers: [{ ...first, apiKey: "never-return-this" }] }));
  expect((await getSettings()).providers).toEqual([first]);
});

test("save sends only explicit key updates for existing API providers and strips presets", async () => {
  let submitted;
  mockIPC((command, payload) => {
    expect(command).toBe("save_settings");
    submitted = payload;
    return saved;
  });
  const keys = new Map([
    ["first", null],
    ["second", "new-secret"],
    ["deleted", "ignored"],
    ["cli", "ignored"],
  ]);
  expect(
    await saveSettings({ ...saved, blacklist: [...saved.blacklist, " "] }, keys, saved.blacklist),
  ).toEqual(saved);
  const { presets, shortcut, shortcutActive, ...settings } = saved;
  expect(submitted).toEqual({
    settings,
    knownBlacklist: saved.blacklist,
    apiKeys: { first: null, second: "new-secret" },
  });
  await saveSettings(saved, new Map(), saved.blacklist);
  expect(submitted.apiKeys).toEqual({});
  await expect(saveSettings(saved, new Map([["first", "  "]]), saved.blacklist)).rejects.toThrow();
});

test("immediate shortcuts preserve dirty edits and never become part of a bulk save", async () => {
  const value = "Control+Shift+G";
  const clean = mergeShortcut({ saved, draft }, value);
  expect(clean.draft.values).toBe(clean.saved);
  expect(clean.saved.shortcut).toBe(value);
  const pending = editProvider(draft, "first", { name: "Draft" });
  pending.keys.set("first", "pending");
  const updated = mergeShortcut({ saved, draft: pending }, value);
  expect(updated.draft).toBe(pending);
  expect(updated.saved.providers[0].name).toBe(first.name);
  expect(updated.saved.shortcut).toBe(value);
  mockIPC((name, args) => {
    expect(name).toBe("save_settings");
    expect(args.settings).not.toHaveProperty("shortcut");
    expect(args.settings).not.toHaveProperty("shortcutActive");
    expect(args.settings.providers[0].name).toBe("Draft");
    expect(args.apiKeys.first).toBe("pending");
    return { ...updated.saved, ...args.settings };
  });
  const result = await saveSettings(updated.draft.values, updated.draft.keys, saved.blacklist);
  expect(result.shortcut).toBe(value);
});

test("changing an address discards only its pending key and deletion keeps bindings invalid", () => {
  expect(keyStatus(first, `${first.baseUrl}/`)).toBe("saved");
  const url = "https://two.example/v1";
  expect(keyStatus(first, url)).toBe("different-address");
  const keys = new Map([
    ["first", "pending"],
    ["second", "other"],
  ]);
  const next = editProvider({ values: saved, keys }, "first", { baseUrl: url });
  expect([...next.keys]).toEqual([["second", "other"]]);
  expect(keys.size).toBe(2);
  const bound = { ...ai, providerId: "first" };
  const removed = editProvider({ values: { ...saved, actions: [bound] }, keys }, "first", null);
  expect(removed.values.defaultProviderId).toBeNull();
  expect(removed.values.actions[0].providerId).toBe("first");
  removed.values.defaultProviderId = second.id;
  expect(prepareTrial(bound, removed, saved).kind).toBe("blocked");
});

test("AI trials pin the displayed recipient and never silently use a modified service", () => {
  const custom = { ...ai, id: "copy", systemPrompt: "New prompt" };
  const changedDefault = { ...draft, values: { ...saved, defaultProviderId: second.id } };
  const trial = prepareTrial(custom, changedDefault, saved);
  expect(trial.button).toContain(second.name);
  expect(trial.action).toEqual({ ...custom, providerId: second.id });
  expect(prepareTrial({ ...ai, providerId: "cli" }, draft, saved).button).toContain(cli.name);
  for (const patch of [
    { baseUrl: "https://another.example" },
    { name: "renamed" },
    { model: "new" },
  ]) {
    expect(prepareTrial(ai, editProvider(draft, "first", patch), saved).kind).toBe("blocked");
  }
  for (const key of ["new", null]) {
    expect(prepareTrial(ai, { ...draft, keys: new Map([["first", key]]) }, saved).kind).toBe(
      "blocked",
    );
  }
  expect(prepareTrial(ai, draft, { ...saved, providers: [] }).kind).toBe("blocked");
});

test("local trials need no provider and cancellation uses the same request id", async () => {
  const sample = "  <sample>\n";
  const pending = {
    ...tool,
    id: "custom",
    script: "function transform(text) { return text.trim(); }",
  };
  const empty = { ...saved, defaultProviderId: null, providers: [] };
  expect(prepareTrial(pending, { ...draft, values: empty }, empty).action).toEqual(pending);
  const calls = [];
  mockIPC((name, args) => {
    calls.push([name, args]);
    return "result";
  });
  expect(await testAction("id", pending, sample)).toBe("result");
  await cancelTestAction("id");
  expect(calls).toEqual([
    ["reserve_trial", { requestId: "id" }],
    ["test_action", { requestId: "id", action: pending, text: sample }],
    ["cancel_test_action", { requestId: "id" }],
  ]);
  mockIPC(() => 42);
  await expect(testAction("id", pending, sample)).rejects.toThrow();
});

test("settings show restore only for presets, and local tools start with an editable function", () => {
  const created = newAction("tool");
  expect(created.script).toStartWith("function transform(text)");
  const actions = moveAction([...saved.actions, created], 2, -1);
  expect(actions).toEqual([ai, created, tool]);
  const render = (id) =>
    renderToStaticMarkup(
      createElement(Actions, {
        draft: { ...draft, values: { ...saved, actions } },
        saved,
        id,
      }),
    );
  const preset = render("translate");
  expect(preset).toContain("恢复预置");
  expect(preset).toContain("发送至 工作 试运行");
  expect(preset).not.toContain("删除动作");
  const custom = render(created.id);
  expect(custom).toContain("删除动作");
  expect(custom).toContain("本机试运行");
  expect(custom).not.toContain("恢复预置");
});

test("only the active settings subscriber reacts to missing services", async () => {
  mockIPC(() => {}, { shouldMockEvents: true });
  const recipients = [];
  const show = (id) => recipients.push(id);
  const fail = (message) => {
    throw new Error(message);
  };
  onProviderNeeded(show, fail)();
  const release = onProviderNeeded(show, fail);
  await emit("pluck:provider-needed", { actionId: null });
  await emit("pluck:provider-needed", { actionId: "summarize" });
  await emit("pluck:provider-needed", { actionId: 42 });
  release();
  await emit("pluck:provider-needed", { actionId: "explain" });
  expect(recipients).toEqual([null, "summarize"]);
});

test("disabling an app updates the preloaded editor without invalidating pending edits", async () => {
  const clean = mergeDisabledApp({ saved, draft }, "org.Editor");
  expect(clean.saved).toBe(clean.draft.values);
  const pending = {
    ...draft,
    keys: new Map([["first", "pending"]]),
    values: { ...saved, actions: [tool], blacklist: ["org.Other"] },
  };
  let current = { saved, draft: pending };
  mockIPC(() => {}, { shouldMockEvents: true });
  const dispose = onAppDisabled(
    (id) => {
      current = mergeDisabledApp(current, id);
    },
    (message) => {
      throw new Error(message);
    },
  );
  await emit("pluck:app-disabled", { bundleId: "org.Editor" });
  await emit("pluck:app-disabled", { bundleId: "ORG.editor" });
  await emit("pluck:app-disabled", { bundleId: null });
  dispose();
  await emit("pluck:app-disabled", { bundleId: "org.Unsubscribed" });
  expect(current.saved.blacklist).toEqual(["com.apple.Safari", "org.Editor"]);
  expect(current.draft.values.blacklist).toEqual(["org.Other", "org.Editor"]);
  expect(current.draft.values.actions).toEqual([tool]);
  expect(current.draft.keys).toBe(pending.keys);
});

test("blacklist helpers deduplicate and remove bundle ids case-insensitively", () => {
  const deduped = dedupeBlacklist([
    "com.apple.Safari",
    " com.apple.safari ",
    "com.tencent.xinWeChat",
    " ",
    "COM.TENCENT.XINWECHAT",
  ]);
  expect(deduped).toEqual(["com.apple.Safari", "com.tencent.xinWeChat"]);
  expect(removeBlacklistApp(deduped, "COM.APPLE.SAFARI")).toEqual(["com.tencent.xinWeChat"]);
});

test("blacklist app metadata IPC validates icons and skips empty queries", async () => {
  const png = "data:image/png;base64,iVBORw0KGgo=";
  let calls = 0;
  mockIPC((command, payload) => {
    calls++;
    expect(command).toBe("resolve_blacklist_apps");
    expect(payload).toEqual({ bundleIds: ["com.apple.Safari"] });
    return [{ bundleId: "com.apple.Safari", name: "Safari 浏览器", icon: png }];
  });
  expect(await resolveBlacklistApps([])).toEqual([]);
  expect(calls).toBe(0);
  expect(await resolveBlacklistApps(["com.apple.Safari"])).toEqual([
    { bundleId: "com.apple.Safari", name: "Safari 浏览器", icon: png },
  ]);

  for (const bad of [
    "not-an-array",
    [{ bundleId: 123, name: null, icon: null }],
    [{ bundleId: "com.apple.Safari", name: "Safari", icon: "https://evil.example/a.png" }],
    [{ bundleId: "com.apple.Safari", name: "Safari", icon: "javascript:alert(1)" }],
  ]) {
    mockIPC(() => bad);
    await expect(resolveBlacklistApps(["com.apple.Safari"])).rejects.toThrow();
  }
});

test("blacklist renders one card per app with icon, name, and remove button only", () => {
  const png = "data:image/png;base64,iVBORw0KGgo=";
  const card = renderToStaticMarkup(
    createElement(AppBlacklistCard, {
      bundleId: "com.apple.Safari",
      info: { bundleId: "com.apple.Safari", name: "Safari 浏览器", icon: png },
      onRemove: () => {},
    }),
  );
  expect(card).toContain(`src="${png}"`);
  expect(card).toContain("Safari 浏览器");
  expect(card).toContain("com.apple.Safari");
  expect(card).toContain('aria-label="移出 Safari 浏览器"');

  const missingCard = renderToStaticMarkup(
    createElement(AppBlacklistCard, {
      bundleId: "com.example.Uninstalled",
      info: { bundleId: "com.example.Uninstalled", name: null, icon: null },
      onRemove: () => {},
    }),
  );
  expect(missingCard).not.toContain("<img");
  expect(missingCard).toContain("com.example.Uninstalled");
  expect(missingCard).toContain("未在本机找到此应用");
  expect(missingCard).toContain('aria-label="移出 com.example.Uninstalled"');

  const populated = renderToStaticMarkup(
    createElement(Blacklist, {
      values: ["com.apple.Safari", "com.apple.Mail"],
      onChange: () => {},
    }),
  );
  expect(populated).not.toContain("<textarea");
  expect(populated).not.toContain("选择应用");
  expect(populated).not.toContain("手动输入");
  expect(populated).toContain("2 个应用");
  expect(populated).toContain("com.apple.Safari");
  expect(populated).toContain("com.apple.Mail");

  const empty = renderToStaticMarkup(createElement(Blacklist, { values: [], onChange: () => {} }));
  expect(empty).toContain("尚未添加屏蔽应用");
  expect(empty).toContain("在此应用中禁用");
  expect(empty).not.toContain("<textarea");
  expect(empty).not.toContain("选择应用");
  expect(empty).not.toContain("手动输入");
});
