import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  client: {
    listTools: vi.fn(),
    callTool: vi.fn(),
    receive: vi.fn(),
    dispose: vi.fn(),
  },
  clientOptions: undefined as undefined | { onToolsChanged(): void },
  sendMcp: undefined as undefined | ((message: unknown) => void),
  registered: new Map<string, Record<string, unknown>>(),
  stopServing: vi.fn(),
  noted: vi.fn(),
}));

vi.mock("@/features/agents", () => ({
  LocalToolRejected: class LocalToolRejected extends Error {
    constructor(
      readonly code: string,
      message: string,
    ) {
      super(message);
    }
  },
  watchAllRunEvents: () => () => {},
}));
vi.mock("@/native", () => ({ invoke: mocks.invoke }));
vi.mock("./app_agents", () => ({
  AGENT_META: "misty/agent",
  agentOfRun: async (runId: string) => ({ id: `agent-of-${runId}`, name: "Scout" }),
  noteAppAgent: mocks.noted,
}));
vi.mock("./app_mcp_client", async (original) => ({
  ...(await original<object>()),
  createAppMcpClient: (send: (message: unknown) => void, options: { onToolsChanged(): void }) => {
    mocks.sendMcp = send;
    mocks.clientOptions = options;
    return mocks.client;
  },
}));
vi.mock("./app_tool_server", () => ({
  registerAppTools: (session: string, handlers: Record<string, unknown>) =>
    mocks.registered.set(session, handlers),
  unregisterAppTools: (session: string) => mocks.registered.delete(session),
  serveAppTools: () => mocks.stopServing,
}));

import { LocalToolRejected, type LocalToolHandler } from "@/features/agents";
import { appToolName, offerAppTools, type ToolDefinition } from "./app_tools";
import { McpRemoteError } from "./app_mcp_client";
import { ScreenRefused, useAppControl, type ScreenChannel, type ScreenPoint } from "./app_screen";
import type { HostChannel } from "./host_channel";

const SESSION = "inst-1";

function page(tools: ToolDefinition[] = []) {
  const toolListeners = new Set<() => void>();
  const pointListeners = new Set<(spot: ScreenPoint) => void>();
  const command = vi.fn(
    async (
      name: string,
      _args?: Record<string, unknown>,
      _options?: { timeoutMs?: number },
    ): Promise<unknown> => {
      if (name === "tools.list") return { tools };
      return { done: true };
    },
  );
  const channel = {
    command,
    onTools: (listener: () => void) => {
      toolListeners.add(listener);
      return () => toolListeners.delete(listener);
    },
    onPoint: (listener: (spot: ScreenPoint) => void) => {
      pointListeners.add(listener);
      return () => pointListeners.delete(listener);
    },
    dispose: vi.fn(),
  } as unknown as ScreenChannel & { command: typeof command };
  return {
    channel,
    command,
    changed: () => toolListeners.forEach((listener) => listener()),
    point: (spot: ScreenPoint) => pointListeners.forEach((listener) => listener(spot)),
    listeners: () => toolListeners.size + pointListeners.size,
  };
}

const hostChannel = () =>
  ({ start: vi.fn(), sendMcp: vi.fn(), dispose: vi.fn() }) as unknown as HostChannel & {
    sendMcp: ReturnType<typeof vi.fn>;
  };

const handlerOf = (name: string) => mocks.registered.get(SESSION)?.[name] as LocalToolHandler;

const run = (
  handler: LocalToolHandler,
  input: Record<string, unknown> = {},
  signal?: AbortSignal,
) =>
  handler({
    runId: "run-1",
    callId: "call-1",
    name: "x",
    input,
    policyCall: "p",
    signal: signal ?? new AbortController().signal,
  });

async function attached(options: { mcp: boolean; page?: ScreenChannel }, failed = vi.fn()) {
  const offered = offerAppTools({ appId: "sketch", session: SESSION, ...options });
  const channel = hostChannel();
  offered.attach(channel, failed);
  await vi.waitFor(() =>
    expect(mocks.invoke).toHaveBeenCalledWith("space_app_mcp_register", expect.anything()),
  );
  return { offered, channel, failed };
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockResolvedValue(1);
  for (const fn of Object.values(mocks.client)) fn.mockReset();
  mocks.client.listTools.mockResolvedValue([]);
  mocks.registered.clear();
  mocks.stopServing.mockReset();
  mocks.noted.mockReset();
  useAppControl.setState({ agents: {}, crew: {}, held: {}, fast: {} });
});

describe("appToolName", () => {
  it("names an app's tool under the app, keeping only safe characters", () => {
    expect(appToolName("sketch", "draw shape!")).toBe("app.sketch.draw_shape_");
  });
});

describe("the app's MCP tools", () => {
  it("offers the tools meant for agents and registers them with Misty", async () => {
    mocks.client.listTools.mockResolvedValue([
      { name: "draw", description: "Draw", inputSchema: { type: "object" } },
      { name: "hidden", inputSchema: {}, _meta: { ui: { visibility: ["app"] } } },
      { name: "shown", inputSchema: {}, _meta: { ui: { visibility: ["model", "app"] } } },
    ]);
    await attached({ mcp: true });
    const [, args] = mocks.invoke.mock.calls.find(
      ([command]) => command === "space_app_mcp_register",
    )!;
    expect((args as { tools: { name: string }[] }).tools.map((tool) => tool.name)).toEqual([
      "draw",
      "shown",
    ]);
    expect(Object.keys(mocks.registered.get(SESSION)!)).toEqual([
      "app.sketch.draw",
      "app.sketch.shown",
    ]);
  });

  it("calls the tool as the agent and returns what it gave", async () => {
    mocks.client.listTools.mockResolvedValue([{ name: "draw", inputSchema: {} }]);
    mocks.client.callTool.mockResolvedValue({
      content: [{ type: "text", text: "drawn" }],
      structuredContent: { id: 1 },
    });
    await attached({ mcp: true });
    await expect(run(handlerOf("app.sketch.draw"), { shape: "box" })).resolves.toEqual({
      content: [{ type: "text", text: "drawn" }],
      structuredContent: { id: 1 },
    });
    expect(mocks.client.callTool).toHaveBeenCalledWith(
      "draw",
      { shape: "box" },
      expect.any(AbortSignal),
      { "misty/agent": { id: "agent-of-run-1", name: "Scout" } },
    );
    expect(mocks.noted).toHaveBeenCalledWith(SESSION, { id: "agent-of-run-1", name: "Scout" });
  });

  it("says how a tool call failed", async () => {
    mocks.client.listTools.mockResolvedValue([{ name: "draw", inputSchema: {} }]);
    await attached({ mcp: true });
    const handler = handlerOf("app.sketch.draw");
    mocks.client.callTool.mockResolvedValueOnce({
      isError: true,
      content: [{ type: "text", text: "No canvas" }, null, { text: 3 }],
    });
    await expect(run(handler)).rejects.toMatchObject({
      code: "app_tool_error",
      message: "No canvas",
    });
    mocks.client.callTool.mockResolvedValueOnce({ isError: true });
    await expect(run(handler)).rejects.toMatchObject({ message: "The app's tool failed." });
    mocks.client.callTool.mockRejectedValueOnce(new McpRemoteError("bad args"));
    await expect(run(handler)).rejects.toMatchObject({ code: "app_tool_failed" });
    mocks.client.callTool.mockRejectedValueOnce(new Error("socket dropped"));
    const error = await run(handler).catch((cause: unknown) => cause);
    expect(error).not.toBeInstanceOf(LocalToolRejected);
    expect((error as Error).message).toContain("It may or may not have run in the app");
  });

  it("passes MCP messages both ways and offers again when the tools change", async () => {
    const { offered, channel } = await attached({ mcp: true });
    offered.receive({ jsonrpc: "2.0" });
    expect(mocks.client.receive).toHaveBeenCalledWith({ jsonrpc: "2.0" });
    mocks.sendMcp!({ id: 1 });
    expect(channel.sendMcp).toHaveBeenCalledWith({ id: 1 });
    mocks.invoke.mockClear();
    mocks.clientOptions!.onToolsChanged();
    await vi.waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("space_app_mcp_register", expect.anything()),
    );
  });

  it("says when offering the tools failed", async () => {
    mocks.client.listTools.mockRejectedValue("refused");
    const offered = offerAppTools({ appId: "sketch", session: SESSION, mcp: true });
    const failed = vi.fn();
    offered.attach(hostChannel(), failed);
    await vi.waitFor(() => expect(failed).toHaveBeenCalledWith(new Error("refused")));
  });

  it("takes everything back when disposed", async () => {
    const screen = page();
    const { offered } = await attached({ mcp: false, page: screen.channel });
    offered.dispose();
    expect(mocks.registered.has(SESSION)).toBe(false);
    expect(mocks.client.dispose).toHaveBeenCalled();
    expect(mocks.stopServing).toHaveBeenCalled();
    expect(screen.listeners()).toBe(0);
    expect(mocks.invoke).toHaveBeenCalledWith("space_app_mcp_unregister", { session: SESSION });
  });
});

describe("tools the page offers", () => {
  const drawTool: ToolDefinition = {
    name: "draw",
    title: "Draw",
    description: "Draw a shape",
    inputSchema: {
      type: "object",
      properties: {
        picture: { type: "string", format: "misty-file" },
        pictures: { type: "array", items: { format: "misty-file" } },
        label: { type: "string" },
      },
    },
  };

  it("offers the page's well-formed tools that MCP doesn't already", async () => {
    mocks.client.listTools.mockResolvedValue([{ name: "dup", inputSchema: {} }]);
    const screen = page([
      drawTool,
      { name: "dup", description: "again", inputSchema: {} },
      { name: "bad name!", description: "x", inputSchema: {} },
      { name: "nodesc" } as ToolDefinition,
      { name: "plain", description: "No schema" } as ToolDefinition,
    ]);
    await attached({ mcp: true, page: screen.channel });
    const [, args] = mocks.invoke.mock.calls.find(
      ([command]) => command === "space_app_mcp_register",
    )!;
    expect((args as { tools: ToolDefinition[] }).tools).toEqual([
      { name: "dup", inputSchema: {} },
      drawTool,
      { name: "plain", description: "No schema", inputSchema: { type: "object" } },
    ]);
  });

  it("runs a page tool with the agent's files and its pointer", async () => {
    const screen = page([drawTool]);
    await attached({ mcp: false, page: screen.channel });
    mocks.invoke.mockImplementation(async (command: string, args: { paths?: string[] }) => {
      if (command !== "space_app_agent_files") return 1;
      return args.paths!.map((path) => ({ name: path, data: btoa("png") }));
    });
    let release!: () => void;
    screen.command.mockImplementation(async (name: string) => {
      if (name === "tools.list") return { tools: [drawTool] };
      await new Promise<void>((resolve) => (release = resolve));
      return { drawn: true };
    });
    useAppControl.getState().speedUp(SESSION);
    const result = run(handlerOf("app.sketch.draw"), {
      picture: "a.png",
      pictures: ["b.png", "c.png"],
      label: "hi",
    });
    await vi.waitFor(() => expect(release).toBeTypeOf("function"));
    screen.point({ call: "call-1", x: 0.2, y: 0.3, doing: "Drawing" });
    screen.point({ call: "other", x: 0, y: 0 });
    expect(useAppControl.getState().agents[SESSION]).toEqual({
      agentId: "agent-of-run-1",
      name: "Scout",
      runId: "run-1",
      x: 0.2,
      y: 0.3,
      doing: "Drawing",
    });
    release();
    await expect(result).resolves.toEqual({ drawn: true });
    const [, maybeArgs, options] = screen.command.mock.calls.find(
      ([name]) => name === "tools.call",
    )!;
    const args = maybeArgs!;
    expect(args).toMatchObject({
      name: "draw",
      call: "call-1",
      quiet: false,
      title: "Draw",
      fast: true,
      agent: { id: "agent-of-run-1", name: "Scout" },
    });
    const sent = args.args as { picture: File; pictures: File[]; label: string };
    expect(sent.picture.name).toBe("a.png");
    expect(sent.pictures.map((file) => file.name)).toEqual(["b.png", "c.png"]);
    expect(sent.label).toBe("hi");
    expect(options).toEqual({ timeoutMs: 120_000 });
    expect(mocks.invoke).toHaveBeenCalledWith("space_app_agent_files", {
      runId: "run-1",
      paths: ["a.png"],
    });
  });

  it("refuses files that aren't named as paths or can't be read", async () => {
    const screen = page([drawTool]);
    await attached({ mcp: false, page: screen.channel });
    const handler = handlerOf("app.sketch.draw");
    await expect(run(handler, { pictures: [1] })).rejects.toMatchObject({
      code: "invalid_request",
    });
    await expect(run(handler, { pictures: [] })).rejects.toMatchObject({ code: "invalid_request" });
    mocks.invoke.mockRejectedValueOnce("outside the folder");
    await expect(run(handler, { picture: "x.png" })).rejects.toMatchObject({
      code: "invalid_request",
      message: "outside the folder",
    });
  });

  it("cancels the page's call when the agent stops", async () => {
    const screen = page([{ ...drawTool, inputSchema: {}, annotations: { readOnlyHint: true } }]);
    await attached({ mcp: false, page: screen.channel });
    screen.command.mockImplementation(async (name: string) => {
      if (name === "tools.call") throw new ScreenRefused("Nothing selected");
      return {};
    });
    const controller = new AbortController();
    const result = run(handlerOf("app.sketch.draw"), {}, controller.signal);
    controller.abort();
    await expect(result).rejects.toMatchObject({
      code: "app_tool_failed",
      message: "Nothing selected",
    });
    expect(screen.command.mock.calls.find(([name]) => name === "tools.call")![1]).toMatchObject({
      quiet: true,
    });
  });

  it("warns that a page call that broke off may have run", async () => {
    const screen = page([{ ...drawTool, inputSchema: {} }]);
    await attached({ mcp: false, page: screen.channel });
    screen.command.mockImplementation(async (name: string) => {
      if (name === "tools.call") throw new Error("The app has closed.");
      return {};
    });
    await expect(run(handlerOf("app.sketch.draw"))).rejects.toThrow(
      "The app has closed. It may or may not have run in the app",
    );
  });

  it("offers again when the page's tools change", async () => {
    const screen = page([drawTool]);
    await attached({ mcp: false, page: screen.channel });
    mocks.invoke.mockClear();
    screen.changed();
    await vi.waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("space_app_mcp_register", expect.anything()),
    );
  });
});
