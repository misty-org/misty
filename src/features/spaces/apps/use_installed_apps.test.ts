import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
const handlers = new Map<string, (event: { payload: unknown }) => void>();

vi.mock("@/native", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    handlers.set(name, handler);
    return () => handlers.delete(name);
  }),
}));

const app = (app_id: string, version = "1.0.0") => ({
  app_id,
  version,
  permissions: ["files"],
  installed_at: 1,
});

async function fresh() {
  vi.resetModules();
  return import("./use_installed_apps");
}

beforeEach(() => {
  invoke.mockReset();
  handlers.clear();
});

describe("useInstalledApps", () => {
  it("loads the installed apps once and shares them", async () => {
    invoke.mockResolvedValue([app("sketch")]);
    const { useInstalledApps } = await fresh();
    const { result } = renderHook(() => useInstalledApps());
    expect(result.current.apps).toBeNull();
    await waitFor(() => expect(result.current.apps).toEqual([app("sketch")]));
    expect(invoke).toHaveBeenCalledWith("apps_installed");
    const second = renderHook(() => useInstalledApps());
    expect(second.result.current.apps).toEqual([app("sketch")]);
    expect(invoke).toHaveBeenCalledTimes(1);
  });

  it("says why the apps couldn't load and keeps what it had", async () => {
    invoke.mockRejectedValueOnce(new Error("disk is gone"));
    const { useInstalledApps } = await fresh();
    const { result } = renderHook(() => useInstalledApps());
    await waitFor(() => expect(result.current.error).toBe("disk is gone"));
    expect(result.current.apps).toBeNull();
    invoke.mockRejectedValueOnce("");
    act(() => result.current.reload());
    await waitFor(() => expect(result.current.error).toBe("The apps couldn't be loaded."));
    invoke.mockResolvedValueOnce([app("a")]);
    act(() => result.current.reload());
    await waitFor(() => expect(result.current.apps).toEqual([app("a")]));
    expect(result.current.error).toBe("");
  });

  it("loads again when the installed apps change while a load runs", async () => {
    let finish: (value: unknown) => void = () => {};
    invoke.mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
    invoke.mockResolvedValueOnce([app("late")]);
    const { useInstalledApps } = await fresh();
    const { result } = renderHook(() => useInstalledApps());
    await waitFor(() => expect(handlers.has("misty://apps-changed")).toBe(true));
    handlers.get("misty://apps-changed")!({ payload: null });
    finish([app("early")]);
    await waitFor(() => expect(result.current.apps).toEqual([app("late")]));
    expect(invoke).toHaveBeenCalledTimes(2);
  });

  it("installs an app from its source and lists it in place of the old version", async () => {
    invoke.mockResolvedValueOnce([app("sketch", "1.0.0"), app("notes")]);
    const { useInstalledApps } = await fresh();
    const { result } = renderHook(() => useInstalledApps());
    await waitFor(() => expect(result.current.apps).toHaveLength(2));
    invoke.mockResolvedValueOnce(app("sketch", "2.0.0"));
    const source = { url: "https://x/y.zip", sha256: "abc" };
    await act(() => result.current.install("sketch", "2.0.0", ["files"], source));
    expect(invoke).toHaveBeenLastCalledWith("apps_install", {
      appId: "sketch",
      version: "2.0.0",
      permissions: ["files"],
      source,
    });
    expect(result.current.apps).toEqual([app("notes"), app("sketch", "2.0.0")]);
  });

  it("passes no source when none is given and lists nothing when the install fails", async () => {
    invoke.mockResolvedValueOnce([]);
    const { useInstalledApps } = await fresh();
    const { result } = renderHook(() => useInstalledApps());
    await waitFor(() => expect(result.current.apps).toEqual([]));
    invoke.mockRejectedValueOnce(new Error("checksum"));
    await expect(result.current.install("x", "1", [])).rejects.toThrow("checksum");
    expect(invoke).toHaveBeenLastCalledWith("apps_install", {
      appId: "x",
      version: "1",
      permissions: [],
      source: null,
    });
    expect(result.current.apps).toEqual([]);
  });

  it("removes an app", async () => {
    invoke.mockResolvedValueOnce([app("a"), app("b")]);
    const { useInstalledApps } = await fresh();
    const { result } = renderHook(() => useInstalledApps());
    await waitFor(() => expect(result.current.apps).toHaveLength(2));
    invoke.mockResolvedValueOnce(undefined);
    await act(() => result.current.remove("a"));
    expect(invoke).toHaveBeenLastCalledWith("apps_remove", { appId: "a" });
    expect(result.current.apps).toEqual([app("b")]);
  });
});

describe("useAppDownloads", () => {
  it("holds a waiting bar while an app installs, then clears it", async () => {
    const mod = await fresh();
    const { result } = renderHook(() => mod.useAppDownloads());
    let finish: (value: unknown) => void = () => {};
    invoke.mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
    let installing: Promise<unknown> = Promise.resolve();
    act(() => {
      installing = mod.installedApps.install("ai", "1", []);
    });
    expect(result.current).toEqual({ ai: { received: 0, total: 0 } });
    await act(async () => {
      finish(app("ai"));
      await installing;
    });
    expect(result.current).toEqual({});
  });
});
