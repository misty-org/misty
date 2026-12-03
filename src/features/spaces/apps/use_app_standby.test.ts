import { renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LocalToolHandler } from "@/features/agents";

const invoke = vi.fn(async (..._args: unknown[]) => undefined);
const installed = vi.hoisted(() => ({ apps: null as { app_id: string }[] | null }));
const openSurface = vi.fn();
const standby = new Map<string, LocalToolHandler>();
const stopServing = vi.fn();

vi.mock("@/native", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("./use_installed_apps", () => ({ useInstalledApps: () => installed }));
vi.mock("./third_party_apps", () => ({
  appEntry: (app: { app_id: string }) =>
    app.app_id === "unknown"
      ? undefined
      : {
          id: app.app_id,
          name: app.app_id === "sketch" ? "Sketch" : "Notes",
          description: app.app_id === "sketch" ? "Draw" : undefined,
          manifest:
            app.app_id === "sketch"
              ? { brief: "Pictures", category: "canvas" }
              : app.app_id === "elsewhere"
                ? { platforms: ["nowhere"] }
                : {},
        },
  runsHere: (entry: { manifest: { platforms?: string[] } }) => !entry.manifest.platforms,
}));
vi.mock("./app_tool_server", () => ({
  serveAppTools: () => stopServing,
  registerStandbyTools: (tools: Record<string, LocalToolHandler>) =>
    Object.entries(tools).forEach(([name, handler]) => standby.set(name, handler)),
  unregisterStandbyTools: (names: string[]) => names.forEach((name) => standby.delete(name)),
}));
vi.mock("./app_tools", () => ({
  appToolName: (appId: string, tool: string) => `app.${appId}.${tool}`,
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  useWorkspaceStore: { getState: () => ({ openSurface }) },
  workspaceSurfaceFromRoute: (route: string) => ({ route }),
}));

import { noteRunningApp, runningKey, takeOpenForAgent } from "./app_screen";
import { useAppStandby } from "./use_app_standby";

const handle = (appId: string) => ({
  instance: `i-${appId}`,
  spaceId: "s1",
  appId,
  appName: appId,
  screen: {} as never,
  frame: () => null,
});

beforeEach(() => {
  invoke.mockClear();
  openSurface.mockClear();
  standby.clear();
  stopServing.mockClear();
  installed.apps = [
    { app_id: "sketch" },
    { app_id: "notes" },
    { app_id: "elsewhere" },
    { app_id: "unknown" },
  ];
});

afterEach(() => {
  vi.useRealTimers();
});

describe("useAppStandby", () => {
  it("tells native what each app that runs here is for", async () => {
    renderHook(() => useAppStandby("s1"));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("space_apps_describe", expect.anything()),
    );
    expect(invoke).toHaveBeenCalledWith("space_apps_describe", {
      apps: [
        { id: "notes", name: "Notes", description: "", brief: undefined, category: undefined },
        {
          id: "sketch",
          name: "Sketch",
          description: "Draw",
          brief: "Pictures",
          category: "canvas",
        },
      ],
    });
  });

  it("offers an open tool for each app that isn't running and withdraws them after", async () => {
    const { unmount } = renderHook(() => useAppStandby("s1"));
    await waitFor(() => expect(standby.size).toBe(2));
    expect([...standby.keys()].sort()).toEqual(["app.notes.open", "app.sketch.open"]);
    expect(invoke).toHaveBeenCalledWith("space_app_tools_standby", {
      appId: "sketch",
      spaceId: "s1",
      tools: [expect.objectContaining({ name: "open" })],
    });
    unmount();
    expect(standby.size).toBe(0);
    expect(stopServing).toHaveBeenCalled();
    expect(invoke).toHaveBeenCalledWith("space_app_tools_withdraw", { appId: "sketch" });
    expect(invoke).toHaveBeenCalledWith("space_app_tools_withdraw", { appId: "notes" });
  });

  it("offers nothing without a Space", () => {
    renderHook(() => useAppStandby(undefined));
    expect(standby.size).toBe(0);
  });

  it("opens the app in a background tab for an agent and answers once it runs", async () => {
    renderHook(() => useAppStandby("s1"));
    await waitFor(() => expect(standby.size).toBe(2));
    const open = standby.get("app.sketch.open")!;
    const answer = open({} as never);
    expect(openSurface).toHaveBeenCalledWith({ route: "/spaces/s1/app/sketch", background: true });
    expect(takeOpenForAgent(runningKey("s1", "sketch"))).toBe(true);
    const stop = noteRunningApp(handle("sketch"));
    await expect(answer).resolves.toEqual({
      opened: "Sketch",
      note: "Sketch is open in a tab of its own now and its tools are ready.",
    });
    stop();
  });

  it("answers at once for an app already running", async () => {
    renderHook(() => useAppStandby("s1"));
    await waitFor(() => expect(standby.size).toBe(2));
    const open = standby.get("app.notes.open")!;
    const stop = noteRunningApp(handle("notes"));
    await expect(open({} as never)).resolves.toMatchObject({ opened: "Notes" });
    expect(openSurface).not.toHaveBeenCalled();
    stop();
  });

  it("refuses when the app never starts", async () => {
    renderHook(() => useAppStandby("s1"));
    await waitFor(() => expect(standby.size).toBe(2));
    vi.useFakeTimers();
    const answer = standby.get("app.notes.open")!({} as never);
    const refused = expect(answer).rejects.toMatchObject({
      message: "Notes didn't start. Ask the person to open it.",
    });
    await vi.advanceTimersByTimeAsync(45_000);
    await refused;
  });
});
