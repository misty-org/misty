import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Authorize, HostHandlers } from "./host_channel";
import { HostError } from "./protocol";
import type { AppManifest } from "./use_running_app";

const invoke = vi.fn();
const channels: {
  authorize: Authorize;
  handlers: HostHandlers;
  onActivity?: () => void;
  start: ReturnType<typeof vi.fn>;
  dispose: ReturnType<typeof vi.fn>;
}[] = [];
const offered: {
  options: { appId: string; session: string; mcp: boolean };
  attach: ReturnType<typeof vi.fn>;
  receive: ReturnType<typeof vi.fn>;
  dispose: ReturnType<typeof vi.fn>;
}[] = [];
const screen = { dispose: vi.fn() };
const unnote = vi.fn();
const unpage = vi.fn();
const watchAgentControl = vi.fn(() => () => {});

vi.mock("@/native", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("./host_channel", () => ({
  createHostChannel: (options: (typeof channels)[number]) => {
    const channel = { ...options, start: vi.fn(), dispose: vi.fn(), sendMcp: vi.fn() };
    channels.push(channel);
    return channel;
  },
}));
vi.mock("./app_tools", () => ({
  offerAppTools: (options: (typeof offered)[number]["options"]) => {
    const tools = { options, attach: vi.fn(), receive: vi.fn(), dispose: vi.fn() };
    offered.push(tools);
    return tools;
  },
}));
vi.mock("./app_page_view", () => ({ watchAppPage: vi.fn(() => unpage) }));
vi.mock("./app_agents", () => ({ forgetAppAgents: vi.fn() }));
vi.mock("./app_screen", async (original) => ({
  ...(await original<object>()),
  createScreenChannel: vi.fn(() => screen),
  noteRunningApp: vi.fn(() => unnote),
  watchAgentControl: (...args: unknown[]) => watchAgentControl(...(args as [])),
}));

import { useUserStore } from "@/features/account/core";
import { forgetAppAgents } from "./app_agents";
import { watchAppPage } from "./app_page_view";
import { noteRunningApp, useAppControl } from "./app_screen";
import { useRunningApp } from "./use_running_app";

const manifest = (more: Partial<AppManifest> = {}): AppManifest => ({
  id: "sketch",
  name: "Sketch",
  version: "1.0.0",
  logo: "",
  entry: "index.html",
  opens: [],
  permissions: ["files", "rooms"],
  webview: false,
  ...more,
});

function route(responses: Record<string, unknown>) {
  invoke.mockImplementation(async (command: string, args: unknown) => {
    const answer = responses[command];
    if (typeof answer === "function") return (answer as (args: unknown) => unknown)(args);
    if (answer instanceof Error) throw answer;
    return answer;
  });
}

const base = () => ({
  call: vi.fn(async () => "ok"),
  subscribe: vi.fn(() => () => {}),
});

function run(more: Partial<Parameters<typeof useRunningApp>[0]> = {}) {
  const makeHandlers = vi.fn(() => base());
  const hook = renderHook((props: Parameters<typeof useRunningApp>[0]) => useRunningApp(props), {
    initialProps: {
      spaceId: "s1",
      appId: "sketch",
      version: "1.0.0",
      approved: ["files", "camera"],
      makeHandlers,
      ...more,
    },
  });
  return { ...hook, makeHandlers };
}

beforeEach(() => {
  useUserStore.setState({ me: { id: "me" } } as never);
  invoke.mockReset();
  channels.length = 0;
  offered.length = 0;
  vi.mocked(forgetAppAgents).mockClear();
  vi.mocked(watchAppPage).mockClear();
  vi.mocked(noteRunningApp).mockClear();
  unnote.mockClear();
  unpage.mockClear();
  screen.dispose.mockClear();
});

describe("useRunningApp", () => {
  it("opens a session for an app already on this computer", async () => {
    route({ space_app_bundle_manifest: manifest(), space_app_session_open: "sess-1" });
    const { result } = run();
    expect(result.current.app.status).toBe("setup");
    await waitFor(() => expect(result.current.app.status).toBe("ready"));
    expect(invoke).toHaveBeenCalledWith("space_app_session_open", {
      spaceId: "s1",
      appId: "sketch",
      version: "1.0.0",
    });
    expect(result.current.app).toMatchObject({ instance: "sess-1", manifest: manifest() });
  });

  it("installs the bundle from its source when it isn't here yet", async () => {
    const wrap = { manifest: {}, add_copies: [], strip_top: true };
    route({
      space_app_bundle_manifest: null,
      space_app_bundle_install: manifest(),
      space_app_session_open: "sess-1",
    });
    const { result } = run({ source: { url: "https://x/a.zip", sha256: "abc", wrap } });
    await waitFor(() => expect(result.current.app.status).toBe("ready"));
    expect(invoke).toHaveBeenCalledWith("space_app_bundle_install", {
      appId: "sketch",
      version: "1.0.0",
      url: "https://x/a.zip",
      sha256: "abc",
      wrap,
    });
  });

  it("fails when the app isn't here and has no source", async () => {
    route({ space_app_bundle_manifest: null });
    const { result } = run();
    await waitFor(() =>
      expect(result.current.app).toEqual({
        status: "failed",
        error: "This app isn't on this computer yet.",
      }),
    );
  });

  it("fails for an app that needs a window of its own", async () => {
    route({ space_app_bundle_manifest: manifest({ webview: true }) });
    const { result } = run();
    await waitFor(() => expect(result.current.app.status).toBe("failed"));
    expect(result.current.app).toMatchObject({
      error: "Sketch needs a window of its own, which isn't ready yet.",
    });
  });

  it("tries again when asked", async () => {
    route({ space_app_bundle_manifest: new Error("offline") });
    const { result } = run();
    await waitFor(() => expect(result.current.app).toMatchObject({ error: "offline" }));
    route({ space_app_bundle_manifest: manifest(), space_app_session_open: "sess-2" });
    act(() => result.current.retry());
    await waitFor(() => expect(result.current.app.status).toBe("ready"));
  });

  it("connects the app's frame with only the permissions it asked for and was granted", async () => {
    route({
      space_app_bundle_manifest: manifest({ mcp: "frame" }),
      space_app_session_open: "sess-1",
      space_app_session_check: undefined,
    });
    const { result, makeHandlers } = run();
    await waitFor(() => expect(result.current.app.status).toBe("ready"));
    const app = result.current.app as Extract<typeof result.current.app, { status: "ready" }>;
    const frame = { postMessage: vi.fn() };
    const element = document.createElement("div");
    const page = { mount: "m", onPoint: vi.fn() };
    act(() => app.start(frame, element, page));
    expect(makeHandlers).toHaveBeenCalledWith(expect.objectContaining({ permissions: ["files"] }));
    expect(channels).toHaveLength(1);
    expect(channels[0]!.start).toHaveBeenCalled();
    expect(offered[0]!.options).toEqual({
      appId: "sketch",
      session: "sess-1",
      mcp: true,
      page: screen,
    });
    expect(offered[0]!.attach).toHaveBeenCalledWith(channels[0], expect.any(Function));
    expect(watchAppPage).toHaveBeenCalledWith({
      page,
      instance: "sess-1",
      appId: "sketch",
      appName: "Sketch",
    });
    const handle = vi.mocked(noteRunningApp).mock.calls[0]![0];
    expect(handle.frame()).toBeNull();
    document.body.append(element);
    expect(handle.frame()).toBe(element);
    element.remove();

    expect(result.current.connected).toBe(false);
    act(() => channels[0]!.onActivity?.());
    expect(result.current.connected).toBe(true);

    channels[0]!.handlers.mcp?.({ jsonrpc: "2.0" });
    expect(offered[0]!.receive).toHaveBeenCalledWith({ jsonrpc: "2.0" });
    const emit = vi.fn();
    channels[0]!.handlers.subscribe("agents.control", undefined, emit, vi.fn());
    expect(watchAgentControl).toHaveBeenCalledWith("sess-1", "me", emit);
  });

  it("passes other subscriptions to the app's own handlers and offers no MCP for plain apps", async () => {
    route({ space_app_bundle_manifest: manifest(), space_app_session_open: "sess-1" });
    const { result, makeHandlers } = run();
    await waitFor(() => expect(result.current.app.status).toBe("ready"));
    const app = result.current.app as Extract<typeof result.current.app, { status: "ready" }>;
    act(() => app.start({ postMessage: vi.fn() }, document.createElement("div")));
    expect(offered[0]!.options.mcp).toBe(false);
    expect(channels[0]!.handlers.mcp).toBeUndefined();
    expect(watchAppPage).not.toHaveBeenCalled();
    const handlers = makeHandlers.mock.results[0]!.value as ReturnType<typeof base>;
    channels[0]!.handlers.subscribe("theme", undefined, vi.fn(), vi.fn());
    expect(handlers.subscribe).toHaveBeenCalledWith(
      "theme",
      undefined,
      expect.any(Function),
      expect.any(Function),
    );
  });

  it("checks each permission once with native code and remembers a refusal", async () => {
    let checks = 0;
    route({
      space_app_bundle_manifest: manifest(),
      space_app_session_open: "sess-1",
      space_app_session_check: (args: { name: string }) => {
        checks += 1;
        if (args.name === "files.save") throw { denied: true, message: "Not approved." };
        if (args.name === "boom") throw "native broke";
        return undefined;
      },
    });
    const { result } = run();
    await waitFor(() => expect(result.current.app.status).toBe("ready"));
    const app = result.current.app as Extract<typeof result.current.app, { status: "ready" }>;
    act(() => app.start({ postMessage: vi.fn() }, document.createElement("div")));
    const { authorize } = channels[0]!;
    await authorize("call", "files.list", undefined);
    await authorize("call", "files.list", undefined);
    expect(checks).toBe(1);
    await authorize("subscribe", "room", { file: "f1" });
    expect(invoke).toHaveBeenCalledWith("space_app_session_check", {
      session: "sess-1",
      kind: "subscribe",
      name: "room.file",
    });
    const denied = authorize("call", "files.save", undefined);
    await expect(denied).rejects.toMatchObject({
      code: "permission_denied",
      message: "Not approved.",
    });
    await expect(authorize("call", "files.save", undefined)).rejects.toBeInstanceOf(HostError);
    expect(checks).toBe(3);
    await expect(authorize("call", "boom", undefined)).rejects.toMatchObject({
      code: "internal",
      message: "native broke",
    });
    await new Promise((resolve) => setTimeout(resolve, 0));
    await expect(authorize("call", "boom", undefined)).rejects.toMatchObject({ code: "internal" });
    expect(checks).toBe(5);
  });

  it("saves a download into Files through the app's own handlers once connected", async () => {
    route({
      space_app_bundle_manifest: manifest(),
      space_app_session_open: "sess-1",
      space_app_session_check: undefined,
    });
    const { result, makeHandlers } = run();
    await waitFor(() => expect(result.current.app.status).toBe("ready"));
    const app = result.current.app as Extract<typeof result.current.app, { status: "ready" }>;
    const file = { name: "a.png", mime: "image/png", data: new Uint8Array([1, 2]) };
    await expect(app.save(file)).rejects.toThrow("Sketch isn't connected to Misty yet.");
    act(() => app.start({ postMessage: vi.fn() }, document.createElement("div")));
    await app.save(file);
    const handlers = makeHandlers.mock.results[0]!.value as ReturnType<typeof base>;
    expect(handlers.call).toHaveBeenCalledWith("files.save", {
      name: "a.png",
      mime: "image/png",
      data: expect.any(ArrayBuffer),
    });
  });

  it("tears down the running app and closes the session when it goes away", async () => {
    route({
      space_app_bundle_manifest: manifest(),
      space_app_session_open: "sess-1",
      space_app_session_close: undefined,
    });
    const leave = vi.spyOn(useAppControl.getState(), "leave");
    const { result, unmount } = run();
    await waitFor(() => expect(result.current.app.status).toBe("ready"));
    const app = result.current.app as Extract<typeof result.current.app, { status: "ready" }>;
    act(() =>
      app.start({ postMessage: vi.fn() }, document.createElement("div"), {
        mount: "m",
        onPoint: vi.fn(),
      }),
    );
    unmount();
    expect(channels[0]!.dispose).toHaveBeenCalled();
    expect(offered[0]!.dispose).toHaveBeenCalled();
    expect(screen.dispose).toHaveBeenCalled();
    expect(unnote).toHaveBeenCalled();
    expect(unpage).toHaveBeenCalled();
    expect(leave).toHaveBeenCalledWith("sess-1");
    expect(forgetAppAgents).toHaveBeenCalledWith("sess-1");
    expect(invoke).toHaveBeenCalledWith("space_app_session_close", { session: "sess-1" });
  });

  it("closes a session that opens after the page has gone", async () => {
    let open: (value: string) => void = () => {};
    route({
      space_app_bundle_manifest: manifest(),
      space_app_session_open: () => new Promise((resolve) => (open = resolve)),
      space_app_session_close: undefined,
    });
    const { unmount } = run();
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("space_app_session_open", expect.anything()),
    );
    unmount();
    open("late");
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("space_app_session_close", { session: "late" }),
    );
  });
});
