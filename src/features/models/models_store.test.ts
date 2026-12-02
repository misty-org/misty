import { beforeEach, describe, expect, it, vi } from "vitest";
import type * as UiModule from "@misty/ui";

const host = vi.hoisted(() => ({
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
  calls: [] as Array<[string, Record<string, unknown>]>,
  fail: {} as Record<string, unknown>,
  models: [] as unknown[],
  tools: [] as unknown[],
  notices: [] as string[],
}));

vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => true,
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    host.listeners.set(name, handler);
    return () => undefined;
  }),
}));
vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    host.calls.push([command, args]);
    if (command in host.fail) throw host.fail[command];
    if (command === "models_list") return host.models;
    if (command === "tools_list") return host.tools;
    return undefined;
  }),
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof UiModule>()),
  notify: ({ message }: { message: string }) => host.notices.push(message),
}));

import { useModelStore } from "./models_store";
import { useToolStore } from "@/features/tools/tools_store";

const emit = (name: string, payload: unknown) => host.listeners.get(name)!({ payload });

beforeEach(() => {
  host.calls.length = 0;
  host.fail = {};
  host.notices.length = 0;
  host.models = [
    { id: "m1", name: "Picture search", group: "picture", installed: true, inUse: false },
  ];
  host.tools = [{ id: "gh", name: "GitHub CLI", installed: true }];
  useModelStore.setState({ models: null, error: null, progress: {}, failures: {} });
  useToolStore.setState({ tools: null, error: null, progress: {}, failures: {} });
});

describe("models Misty downloads", () => {
  it("downloads a model and says when it's ready", async () => {
    await useModelStore.getState().install("m1");
    expect(host.calls.map(([command]) => command)).toEqual(["models_install", "models_list"]);
    expect(useModelStore.getState().progress).toEqual({});
    expect(host.notices).toEqual(["Picture search is ready"]);
  });

  it("follows a download's progress, then its unpacking", async () => {
    await useModelStore.getState().load();
    emit("misty://models-install", { id: "m2", received: 40, total: 100 });
    expect(useModelStore.getState().progress.m2).toEqual({
      received: 40,
      total: 100,
      phase: "downloading",
    });
    emit("misty://models-install", { id: "m2", phase: "unpacking" });
    expect(useModelStore.getState().progress.m2).toEqual({
      received: 40,
      total: 100,
      phase: "unpacking",
    });
    emit("misty://models-install", { id: "m2", phase: "done" });
    emit("misty://models-install", { id: "m2", phase: "failed", error: "Checksum didn't match" });
    expect(useModelStore.getState().failures.m2).toBe("Checksum didn't match");
  });

  it("says why a download failed and clears it when tried again", async () => {
    host.fail.models_install = "Disk full";
    await useModelStore.getState().install("m1");
    expect(useModelStore.getState().failures.m1).toBe("Disk full");
    expect(useModelStore.getState().progress.m1).toBeUndefined();
    delete host.fail.models_install;
    const retry = useModelStore.getState().install("m1");
    expect(useModelStore.getState().failures.m1).toBeUndefined();
    await retry;
  });

  it("reads the list again after a model is used, removed, or changed elsewhere", async () => {
    await useModelStore.getState().use("picture", "m1");
    await useModelStore.getState().remove("m1");
    expect(host.calls.map(([command, args]) => [command, args])).toEqual([
      ["models_use", { group: "picture", id: "m1" }],
      ["models_list", {}],
      ["models_remove", { id: "m1" }],
      ["models_list", {}],
    ]);
    host.listeners.get("misty://models-changed")!({ payload: null });
    await vi.waitFor(() => expect(host.calls.filter(([c]) => c === "models_list")).toHaveLength(3));
  });

  it("says when the models couldn't be read", async () => {
    host.fail.models_list = new Error("No registry yet");
    await useModelStore.getState().load();
    expect(useModelStore.getState().error).toBe("No registry yet");
    host.fail.models_list = {};
    await useModelStore.getState().load();
    expect(useModelStore.getState().error).toBe("Models couldn't load.");
  });
});

describe("command-line tools Misty downloads", () => {
  it("gets a tool, showing progress, and says when it's ready", async () => {
    const pending = useToolStore.getState().install("gh");
    expect(useToolStore.getState().progress.gh).toEqual({
      received: 0,
      total: 0,
      phase: "downloading",
    });
    expect(await pending).toBe(true);
    expect(host.notices).toEqual(["GitHub CLI is ready"]);
    emit("misty://tools-install", { id: "git", received: 5, total: 10 });
    emit("misty://tools-install", { id: "git", phase: "unpacking" });
    expect(useToolStore.getState().progress.git).toEqual({
      received: 5,
      total: 10,
      phase: "unpacking",
    });
  });

  it("keeps why a tool couldn't download", async () => {
    host.fail.tool_install = "Not for this system";
    expect(await useToolStore.getState().install("gh")).toBe(false);
    expect(useToolStore.getState().failures.gh).toBe("Not for this system");
    await useToolStore.getState().remove("gh");
    expect(host.calls.some(([command]) => command === "tool_remove")).toBe(true);
    host.fail.tools_list = "";
    await useToolStore.getState().load();
    expect(useToolStore.getState().error).toBe("Tools couldn't load.");
  });
});
