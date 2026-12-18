import { afterEach, beforeEach, expect, test } from "bun:test";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { trackPopupDrag } from "../src/hooks/usePopupDrag";

beforeEach(() => {
  globalThis.window = { crypto: globalThis.crypto };
  mockWindows("popup");
});

afterEach(() => {
  clearMocks();
  delete globalThis.window;
});

const tick = () => new Promise(setImmediate);

function drag({ buttons, origin = { x: 1240, y: 400 }, write, edge }) {
  const calls = [];
  const frames = new Set();
  const target = new EventTarget();
  target.innerWidth = 440;
  target.innerHeight = 340;
  target.requestAnimationFrame = (callback) => {
    frames.add(callback);
    return callback;
  };
  target.cancelAnimationFrame = (callback) => frames.delete(callback);
  mockIPC((cmd, args) => {
    calls.push(cmd);
    if (cmd === "plugin:window|outer_position") return origin;
    if (cmd === "plugin:window|scale_factor") return 2;
    if (cmd === "plugin:window|set_position") return write(args.value.toJSON().Logical);
    if (cmd === "resize_popup") return write(args.request);
  });
  const start = { pointerType: "mouse", buttons, pointerId: 1, screenX: 727, screenY: 247.5 };
  const errors = [];
  const stop = trackPopupDrag(target, start, (error) => errors.push(error), edge);
  return {
    calls,
    target,
    errors,
    stop,
    send(type, y, x = 727, pointerId = 1) {
      target.dispatchEvent(Object.assign(new Event(type), { pointerId, screenX: x, screenY: y }));
    },
    async frame() {
      await tick();
      for (const callback of [...frames]) {
        frames.delete(callback);
        callback();
      }
      await tick();
    },
  };
}

test("a primary mouse drag is handed off once without any manual position writes", async () => {
  const session = drag({ buttons: 1 });
  for (let y = 247; y > 100; y--) session.send("pointermove", y);
  await session.frame();
  session.send("pointerup", 100);
  await session.frame();
  expect(session.calls).toEqual(["plugin:window|start_dragging"]);
  expect(session.errors).toEqual([]);
});

test("corner drags resize from the original viewport, even while a write is pending", async () => {
  const writes = [];
  const first = Promise.withResolvers();
  const session = drag({
    buttons: 1,
    edge: "se",
    write(request) {
      writes.push(request);
      if (writes.length === 1) return first.promise;
    },
  });
  session.send("pointermove", 260, 738);
  session.send("pointermove", 287.5, 827);
  session.send("pointermove", 120, 110, 2);
  await session.frame();
  expect(writes).toEqual([{ edge: "se", startWidth: 440, startHeight: 340, dx: 100, dy: 40 }]);
  session.target.innerWidth = 540;
  session.target.innerHeight = 380;
  session.send("pointerup", 347.5, 1027);
  session.send("pointermove", 400, 1400);
  first.resolve();
  await tick();
  expect(session.calls).toEqual(["resize_popup", "resize_popup"]);
  expect(writes[1]).toEqual({ edge: "se", startWidth: 440, startHeight: 340, dx: 300, dy: 100 });
  expect(session.errors).toEqual([]);
});

test("window resize drops queued changes on blur, cancellation and unmount", async () => {
  for (const end of ["blur", "pointercancel", "unmount"]) {
    const session = drag({ buttons: 1, edge: "w", write: () => {} });
    session.send("pointermove", 247.5, 627);
    if (end === "unmount") session.stop();
    else session.send(end, 247.5, 627);
    await session.frame();
    expect(session.calls).toEqual([]);
  }
});

test("fallback coalesces points and never lets an older write overtake release", async () => {
  const positions = [];
  const first = Promise.withResolvers();
  const session = drag({
    buttons: 0,
    write(position) {
      positions.push(position);
      if (positions.length === 1) return first.promise;
    },
  });
  session.send("pointermove", 244);
  session.send("pointermove", 237, 680);
  session.send("pointermove", 5, 4, 2);
  await session.frame();
  session.send("pointermove", 222);
  await session.frame();
  session.send("pointerup", 50, -120);
  session.send("pointermove", 30);
  await session.frame();
  expect(positions).toEqual([{ x: 573, y: 189.5 }]);
  first.resolve();
  await session.frame();
  expect(positions).toEqual([
    { x: 573, y: 189.5 },
    { x: -227, y: 2.5 },
  ]);
  expect(session.errors).toEqual([]);
});

test("cancelling during a delayed origin read discards pending moves", async () => {
  for (const end of ["pointercancel", "blur", "unmount"]) {
    const origin = Promise.withResolvers();
    const positions = [];
    const session = drag({ buttons: 0, origin: origin.promise, write: (p) => positions.push(p) });
    session.send("pointermove", 198);
    if (end === "unmount") session.stop();
    else session.send(end, 198);
    origin.resolve({ x: 1240, y: 400 });
    await session.frame();
    expect(positions).toEqual([]);
  }
});

test("release commits the last point once before the next frame", async () => {
  const positions = [];
  const session = drag({ buttons: 0, write: (p) => positions.push(p) });
  await session.frame();
  session.send("pointermove", 240);
  session.send("pointercancel", 240, 727, 2);
  session.send("pointermove", 220);
  session.send("pointerup", 220);
  await tick();
  expect(positions).toEqual([{ x: 620, y: 172.5 }]);
  await session.frame();
  expect(positions).toHaveLength(1);
});
