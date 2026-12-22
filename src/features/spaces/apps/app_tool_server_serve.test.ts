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
  registerStandbyTools,
  serveAppTools,
  unregisterStandbyTools,
} from "./app_tool_server";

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
});

describe("serving app tools", () => {
  it("does nothing outside the app", () => {
    mocks.tauri = false;
    serveAppTools()();
    expect(mocks.listeners.size).toBe(0);
  });
});
