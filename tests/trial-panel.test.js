import { afterEach, beforeEach, expect, test } from "bun:test";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { newAction } from "../src/windows/settings/draft";
import { createTrialSession } from "../src/windows/settings/TrialPanel";

beforeEach(() => {
  globalThis.window = { crypto: globalThis.crypto };
  mockWindows("settings");
});

afterEach(() => {
  clearMocks();
  delete globalThis.window;
});

const trial = { kind: "ready", action: newAction("tool"), button: "本机试运行" };

function failFirstStop(attempt) {
  if (attempt === 1) throw new Error("cancel failed");
}

async function start(cancel = failFirstStop) {
  const started = Promise.withResolvers();
  const result = Promise.withResolvers();
  const next = Promise.withResolvers();
  const reservations = [];
  const cancellations = [];
  mockIPC((cmd, { requestId }) => {
    if (cmd === "reserve_trial") reservations.push(requestId);
    if (cmd === "test_action") {
      started.resolve(requestId);
      return reservations[0] === requestId ? result.promise : next.promise;
    }
    if (cmd === "cancel_test_action") {
      cancellations.push(requestId);
      return cancel(cancellations.length);
    }
  });
  const stages = [];
  const session = createTrialSession((stage) => stages.push(stage));
  const run = session.run(trial, "sample");
  const id = await started.promise;
  return { session, id, reservations, cancellations, result, next, run, stages };
}

test("a failed stop keeps the trial busy and retries cancellation with the original id", async () => {
  const { session, id, reservations, cancellations, result, next, run, stages } = await start();
  await session.stop();
  expect(stages.at(-1)).toMatchObject({ state: "running", label: trial.button });
  expect(stages.at(-1).stopError).toContain("cancel failed");
  session.run(trial, "another sample");
  expect(reservations).toEqual([id]);
  await session.stop();
  expect(cancellations).toEqual([id, id]);
  expect(stages.at(-1)).toEqual({ state: "stopped" });
  const newer = session.run(trial, "another sample");
  result.resolve("late");
  await run;
  expect(stages.at(-1).state).toBe("running");
  next.resolve("new result");
  await newer;
  expect(stages.at(-1).text).toBe("new result");
});

test("a trial can finish after cancellation fails", async () => {
  const { session, result, run, stages } = await start();
  await session.stop();
  result.resolve("finished");
  await run;
  expect(stages.at(-1)).toEqual({ state: "done", kind: "tool", text: "finished" });
});

test("late cancellation replies cannot change a newer trial", async () => {
  for (const failed of [false, true]) {
    const cancel = Promise.withResolvers();
    const { session, run, result, next, stages, cancellations } = await start(() => cancel.promise);
    const stopping = session.stop();
    await session.stop();
    expect(cancellations).toHaveLength(1);
    result.resolve("finished");
    await run;
    expect(stages.at(-1).text).toBe("finished");
    const newer = session.run(trial, "another sample");
    if (failed) cancel.reject("late error");
    else cancel.resolve();
    await stopping;
    expect(stages.at(-1)).toEqual({ state: "running", label: trial.button });
    next.resolve("new result");
    await newer;
    expect(stages.at(-1).text).toBe("new result");
  }
});

test("unmount retries cancellation and ignores a late result", async () => {
  const { session, id, cancellations, result, run, stages } = await start();
  await session.stop();
  session.dispose();
  expect(cancellations).toEqual([id, id]);
  const count = stages.length;
  result.resolve("late");
  await run;
  expect(stages).toHaveLength(count);
});
