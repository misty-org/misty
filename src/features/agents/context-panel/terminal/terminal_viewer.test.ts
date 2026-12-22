import { afterEach, expect, it, vi } from "vitest";
import { attachTerminalViewer } from "./terminal_viewer";
import { receiveTerminalOutput, subscribeTerminalOutput, terminalBacklog } from "./sessions";

const detach = vi.hoisted(() => vi.fn(async (_scope: string, _id: string) => {}));
vi.mock("./terminal_api", () => ({ terminalAPI: { detach } }));
afterEach(() => detach.mockClear());

it("keeps an existing viewer subscribed when a second viewer closes", async () => {
  const attach = vi.fn(async () => {});
  const first = attachTerminalViewer("s", "tui-a", attach);
  const second = attachTerminalViewer("s", "tui-a", attach);
  await Promise.all([first.ready, second.ready]);
  expect(attach).toHaveBeenCalledTimes(2);
  await second.release();
  await second.release();
  expect(detach).not.toHaveBeenCalled();
  await first.release();
  expect(detach).toHaveBeenCalledExactlyOnceWith("s", "tui-a");
});
it("serializes an in-flight detach before a new attach and isolates each scope", async () => {
  let finish!: () => void;
  let started!: () => void;
  const lock = new Promise<void>((resolve) => {
    finish = resolve;
  });
  const begun = new Promise<void>((resolve) => {
    started = resolve;
  });
  detach.mockImplementationOnce(async () => {
    started();
    await lock;
  });
  const first = attachTerminalViewer("s", "tui-b", async () => {});
  await first.ready;
  const closing = first.release();
  await begun;
  const attach = vi.fn(async () => {});
  const second = attachTerminalViewer("s", "tui-b", attach);
  const other = attachTerminalViewer("other", "tui-b", async () => {});
  await other.ready;
  expect(attach).not.toHaveBeenCalled();
  finish();
  await closing;
  await second.ready;
  expect(attach).toHaveBeenCalledTimes(1);
  await second.release();
  await other.release();
  expect(detach.mock.calls).toEqual([
    ["s", "tui-b"],
    ["s", "tui-b"],
    ["other", "tui-b"],
  ]);
});
it.each(["tui-c", "mode-terminal-a", "mode-terminal-scratch-b"])(
  "never replays %s from renderer memory",
  (id) => {
    const a = vi.fn();
    const b = vi.fn();
    const first = subscribeTerminalOutput(id, a);
    const second = subscribeTerminalOutput(id, b);
    receiveTerminalOutput([{ id, data: "first", reset: true }]);
    first();
    receiveTerminalOutput([{ id, data: "next" }]);
    second();
    receiveTerminalOutput([{ id, data: "away" }]);
    expect(a).toHaveBeenCalledExactlyOnceWith("first", true);
    expect(b.mock.calls).toEqual([
      ["first", true],
      ["next", false],
    ]);
    expect(terminalBacklog(id)).toBe("");
  },
);

it("isolates controllers by scope and ignores requests from released or refused views", async () => {
  const attach = vi.fn(async () => {});
  const active = { visible: () => true, control: vi.fn() };
  const second = { visible: () => true, control: vi.fn() };
  const other = { visible: () => true, control: vi.fn() };
  const denied = { visible: () => true, control: vi.fn() };
  const a = attachTerminalViewer("one", "tui-a", attach, active);
  const b = attachTerminalViewer("one", "tui-a", attach, second);
  const c = attachTerminalViewer("other", "tui-a", attach, other);
  const d = attachTerminalViewer(
    "one",
    "tui-a",
    async () => {
      throw new Error("Denied");
    },
    denied,
  );
  await expect(d.ready).rejects.toThrow("Denied");
  await Promise.all([a.ready, b.ready, c.ready]);
  expect(denied.control).not.toHaveBeenCalled();
  expect(second.control).toHaveBeenCalledExactlyOnceWith(expect.any(Function));
  const take = second.control.mock.calls[0]![0];
  await b.release();
  take();
  expect(active.control).toHaveBeenCalledExactlyOnceWith(null);
  expect(other.control).toHaveBeenCalledExactlyOnceWith(null);
  await Promise.all([d.release(), a.release(), c.release()]);
});
