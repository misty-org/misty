import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
  unlisten: vi.fn(),
  tauri: true,
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    listen: async (name: string, listener: (event: { payload: unknown }) => void) => {
      mocks.listeners.set(name, listener);
      return mocks.unlisten;
    },
  }),
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => mocks.tauri }));

import {
  answerAppCall,
  registerAppTools,
  registerStandbyTools,
  serveAppTools,
  unregisterAppTools,
  unregisterStandbyTools,
} from "./app_tool_server";

const ask = (id: string, name: string, instance?: string, input: unknown = { a: 1 }) =>
  mocks.listeners.get("misty://agent-app-tool-call")!({
    payload: { id, run_id: "run", call_id: "call", name, input, instance },
  });

const finished = (id: string) =>
  mocks.invoke.mock.calls.find(
    ([command, args]) =>
      command === "agent_tool_finish" &&
      (args as { id: string; answer: { state: string } }).id === id &&
      (args as { answer: { state: string } }).answer.state !== "received",
  )?.[1] as { answer: unknown } | undefined;

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockResolvedValue(undefined);
  mocks.listeners.clear();
  mocks.unlisten.mockReset();
  mocks.tauri = true;
});

describe("standby tools", () => {
  it("answers a call with no instance from the standby tools", async () => {
    registerStandbyTools({ "app.notes.open": async ({ input }) => ({ got: input }) });
    const signal = new AbortController().signal;
    await expect(
      answerAppCall(
        { id: "1", run_id: "r", call_id: "c", name: "app.notes.open", input: [1] },
        signal,
      ),
    ).resolves.toEqual({ state: "done", result: { got: {} } });
    unregisterStandbyTools(["app.notes.open"]);
    await expect(
      answerAppCall(
        { id: "1", run_id: "r", call_id: "c", name: "app.notes.open", input: {} },
        signal,
      ),
    ).resolves.toMatchObject({ state: "failed" });
  });

  it("answers an empty result as an empty object and a thrown string as uncertain", async () => {
    registerAppTools("inst", {
      "app.x.none": async () => undefined,
      "app.x.throws": async () => {
        throw "plain";
      },
    });
    const signal = new AbortController().signal;
    const base = { id: "1", run_id: "r", call_id: "c", input: null, instance: "inst" };
    await expect(answerAppCall({ ...base, name: "app.x.none" }, signal)).resolves.toEqual({
      state: "done",
      result: {},
    });
    await expect(answerAppCall({ ...base, name: "app.x.throws" }, signal)).resolves.toEqual({
      state: "uncertain",
      message: "plain",
    });
    unregisterAppTools("inst");
  });
});

describe("serving app tools", () => {
  it("does nothing outside the app", () => {
    mocks.tauri = false;
    serveAppTools()();
    expect(mocks.listeners.size).toBe(0);
  });

  it("answers the calls Misty routes to this window", async () => {
    registerAppTools("inst", { "app.x.draw": async ({ input }) => ({ drew: input }) });
    const stop = serveAppTools();
    await vi.waitFor(() => expect(mocks.listeners.size).toBe(2));
    ask("call-1", "app.x.draw", "inst");
    await vi.waitFor(() => expect(finished("call-1")).toBeDefined());
    expect(mocks.invoke).toHaveBeenCalledWith("agent_tool_finish", {
      id: "call-1",
      answer: { state: "received" },
    });
    expect(finished("call-1")!.answer).toEqual({ state: "done", result: { drew: { a: 1 } } });
    stop();
    unregisterAppTools("inst");
  });

  it("runs nothing when Misty no longer waits for the call", async () => {
    const tool = vi.fn(async () => ({}));
    registerAppTools("inst", { "app.x.draw": tool });
    mocks.invoke.mockRejectedValueOnce(new Error("gone"));
    const stop = serveAppTools();
    await vi.waitFor(() => expect(mocks.listeners.size).toBe(2));
    ask("call-2", "app.x.draw", "inst");
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(tool).not.toHaveBeenCalled();
    stop();
    unregisterAppTools("inst");
  });

  it("cancels a running call when asked, and every call when the server stops", async () => {
    const signals: AbortSignal[] = [];
    registerAppTools("inst", {
      "app.x.wait": ({ signal }) => {
        signals.push(signal);
        return new Promise((_resolve, reject) =>
          signal.addEventListener("abort", () => reject(signal.reason)),
        );
      },
    });
    const first = serveAppTools();
    const second = serveAppTools();
    await vi.waitFor(() => expect(mocks.listeners.size).toBe(2));
    ask("call-3", "app.x.wait", "inst");
    ask("call-4", "app.x.wait", "inst");
    await vi.waitFor(() => expect(signals).toHaveLength(2));
    mocks.listeners.get("misty://agent-tool-cancel")!({ payload: { id: "call-3" } });
    await vi.waitFor(() => expect(finished("call-3")).toBeDefined());
    expect(finished("call-3")!.answer).toEqual({
      state: "uncertain",
      message: "agent_tool_cancelled",
    });
    first();
    first();
    expect(signals[1]!.aborted).toBe(false);
    second();
    expect(signals[1]!.aborted).toBe(true);
    await vi.waitFor(() => expect(mocks.unlisten).toHaveBeenCalledTimes(2));
    unregisterAppTools("inst");
  });
});
