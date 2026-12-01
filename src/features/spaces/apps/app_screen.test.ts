import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const runs = vi.hoisted(() => ({
  listeners: new Set<(runId: string, event: { type: string }) => void>(),
}));

vi.mock("@/features/agents", () => ({
  watchAllRunEvents: (listener: (runId: string, event: { type: string }) => void) => {
    runs.listeners.add(listener);
    return () => runs.listeners.delete(listener);
  },
}));

import {
  appCrew,
  appOpenForAgentEvent,
  createScreenChannel,
  noteRunningApp,
  openForAgent,
  runningApp,
  runningKey,
  ScreenRefused,
  takeOpenForAgent,
  useAppControl,
  useRunningAppIds,
  watchAgentControl,
  type RunningAppHandle,
  type ScreenChannel,
} from "./app_screen";

const tick = () => new Promise((resolve) => setImmediate(resolve));

function screen() {
  const onInput = vi.fn();
  let page!: MessagePort;
  const commands: { id: number; name: string; args: unknown }[] = [];
  const frame = {
    postMessage: vi.fn((_message: unknown, _origin: string, transfer: Transferable[]) => {
      page = transfer[0] as MessagePort;
      page.onmessage = (event) => commands.push(event.data);
    }),
  };
  const channel = createScreenChannel(frame, onInput);
  return { channel, frame, onInput, page: () => page, commands };
}

const runEnds = (runId: string, type = "invocation.completed") => {
  for (const listener of [...runs.listeners]) listener(runId, { type });
};

let channels: ScreenChannel[] = [];

beforeEach(() => {
  useAppControl.setState({ agents: {}, crew: {}, held: {}, fast: {} });
});

afterEach(() => {
  for (const channel of channels) channel.dispose();
  channels = [];
  vi.useRealTimers();
});

describe("the screen channel", () => {
  it("hands the page its port under the screen message", () => {
    const { frame, channel } = screen();
    channels.push(channel);
    expect(frame.postMessage.mock.calls[0]!.slice(0, 2)).toEqual([{ type: "misty:screen" }, "*"]);
  });

  it("sends commands and settles them with the page's answers", async () => {
    const { channel, page, commands } = screen();
    channels.push(channel);
    const read = channel.command("read", { at: 1 });
    const click = channel.command("click");
    await vi.waitFor(() => expect(commands).toHaveLength(2));
    expect(commands[0]).toEqual({ t: "cmd", id: 1, name: "read", args: { at: 1 } });
    page().postMessage({ t: "cmd-res", id: 1, ok: true, result: { text: "hi" } });
    page().postMessage({ t: "cmd-res", id: 2, ok: false });
    page().postMessage({ t: "cmd-res", id: 99, ok: true });
    await expect(read).resolves.toEqual({ text: "hi" });
    await expect(click).rejects.toEqual(new ScreenRefused("The app didn't do that."));
  });

  it("gives up on a command the page never answers", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { channel } = screen();
    channels.push(channel);
    const waiting = channel.command("read", {}, { timeoutMs: 50 });
    const caught = waiting.catch((error: Error) => error.message);
    await vi.advanceTimersByTimeAsync(60);
    await expect(caught).resolves.toBe("The app didn't answer. It may not have finished loading.");
  });

  it("passes on input, tool changes and where an agent points", async () => {
    const { channel, page, onInput } = screen();
    channels.push(channel);
    const tools = vi.fn();
    const points = vi.fn();
    const stopTools = channel.onTools(tools);
    channel.onPoint(points);
    page().postMessage({ t: "input" });
    page().postMessage({ t: "tools" });
    page().postMessage({ t: "point", call: "c1", x: 2, y: -1, doing: "Drawing" });
    page().postMessage({ t: "point", call: "c2", x: "far", y: 0.25, doing: "" });
    page().postMessage({ t: "point", x: 0.5 });
    await vi.waitFor(() => expect(points).toHaveBeenCalledTimes(2));
    expect(onInput).toHaveBeenCalledOnce();
    expect(tools).toHaveBeenCalledOnce();
    expect(points.mock.calls).toEqual([
      [{ call: "c1", x: 1, y: 0, doing: "Drawing" }],
      [{ call: "c2", x: 0.5, y: 0.25, doing: undefined }],
    ]);
    stopTools();
    page().postMessage({ t: "tools" });
    await tick();
    expect(tools).toHaveBeenCalledOnce();
  });

  it("fails what is waiting when the app closes, and anything asked after", async () => {
    const { channel } = screen();
    const waiting = channel.command("read");
    channel.dispose();
    channel.dispose();
    await expect(waiting).rejects.toThrow("The app has closed.");
    await expect(channel.command("read")).rejects.toThrow("The app has closed.");
  });
});

describe("agents in an app", () => {
  it("follows the agents pointing in an app until their runs end", () => {
    const control = useAppControl.getState();
    control.point("inst", { agentId: "a", name: "Ada", runId: "run-a", x: 0.1, y: 0.2 });
    control.point("inst", { agentId: "b", name: "Bo", runId: "run-b", x: 0.3, y: 0.4 });
    control.point("inst", { agentId: "a", name: "Ada", runId: "run-a", x: 0.5, y: 0.5 });
    expect(useAppControl.getState().crew.inst!.map((agent) => agent.agentId)).toEqual(["b", "a"]);
    expect(useAppControl.getState().agents.inst!.agentId).toBe("a");
    runEnds("run-a", "invocation.progress");
    runEnds("run-a");
    expect(useAppControl.getState().agents.inst!.agentId).toBe("b");
    runEnds("run-b", "invocation.failed");
    expect(useAppControl.getState().agents.inst).toBeUndefined();
    expect(runs.listeners.size).toBe(0);
  });

  it("lets the person take over, hand back and speed an agent up", () => {
    const control = useAppControl.getState();
    control.takeBack("inst");
    expect(useAppControl.getState().held.inst).toBeUndefined();
    control.point("inst", { agentId: "a", name: "Ada", x: 0, y: 0 });
    control.takeBack("inst");
    expect(useAppControl.getState().held.inst).toBe(true);
    control.handBack("inst");
    expect(useAppControl.getState().held.inst).toBeUndefined();
    control.speedUp("inst");
    expect(useAppControl.getState().fast.inst).toBe(true);
    control.speedUp("inst");
    expect(useAppControl.getState().fast.inst).toBe(false);
    control.leave("inst");
    expect(useAppControl.getState().crew.inst).toBeUndefined();
  });

  it("tells the app who drives it now", () => {
    const seen: unknown[] = [];
    const stop = watchAgentControl("inst", "me", (data) => seen.push(data));
    useAppControl.getState().point("inst", { agentId: "a", name: "Ada", x: 0, y: 0 });
    useAppControl.getState().point("inst", { agentId: "a", name: "Ada", x: 1, y: 1 });
    useAppControl.getState().takeBack("inst");
    stop();
    useAppControl.getState().leave("inst");
    expect(seen).toEqual([
      { agent: null, driver: "person" },
      { agent: { id: "a", name: "Ada", user_id: "me" }, driver: "agent" },
      { agent: { id: "a", name: "Ada", user_id: "me" }, driver: "person" },
    ]);
  });
});

describe("running apps", () => {
  const handle = (instance: string, appId = "sketch"): RunningAppHandle => ({
    instance,
    spaceId: "space-1",
    appId,
    appName: "Sketch",
    screen: {} as ScreenChannel,
    frame: () => null,
  });

  it("knows which apps run and the latest instance of each", () => {
    const first = handle("i1");
    const second = handle("i2");
    const stopFirst = noteRunningApp(first);
    const stopSecond = noteRunningApp(second);
    const stopOther = noteRunningApp(handle("i3", "notes"));
    expect(useRunningAppIds.getState().ids).toEqual([
      runningKey("space-1", "notes"),
      runningKey("space-1", "sketch"),
    ]);
    expect(runningApp("space-1", "sketch")).toBe(second);
    useAppControl.getState().point("i2", { agentId: "a", name: "Ada", x: 0, y: 0 });
    expect(appCrew("space-1", "sketch").map((agent) => agent.agentId)).toEqual(["a"]);
    expect(appCrew("space-1", "missing")).toEqual([]);
    stopSecond();
    stopSecond();
    expect(runningApp("space-1", "sketch")).toBe(first);
    stopFirst();
    stopOther();
    expect(useRunningAppIds.getState().ids).toEqual([]);
  });

  it("remembers an app opened for an agent once", () => {
    const heard = vi.fn();
    window.addEventListener(appOpenForAgentEvent, heard);
    openForAgent("space-1/sketch");
    window.removeEventListener(appOpenForAgentEvent, heard);
    expect((heard.mock.calls[0]![0] as CustomEvent).detail).toBe("space-1/sketch");
    expect(takeOpenForAgent("space-1/sketch")).toBe(true);
    expect(takeOpenForAgent("space-1/sketch")).toBe(false);
  });
});
