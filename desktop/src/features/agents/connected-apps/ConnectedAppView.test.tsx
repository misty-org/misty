import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type MountOptions = {
  server: {
    callTool(request: { name: string; arguments?: Record<string, unknown> }): Promise<unknown>;
    readResource(request: { uri: string }): Promise<unknown>;
  };
  resource: { uri: string; html: string; meta: Record<string, unknown> };
  toolInput: Record<string, unknown>;
  toolResult: unknown;
  title: string;
  sandbox: { url: string };
  onOpenLink(url: string): void;
};

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  mount: vi.fn(),
  close: vi.fn(async () => undefined),
  setHostContext: vi.fn(),
  open: vi.fn(),
}));

vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@misty/runtime/mcp-apps", () => ({
  mountMcpApp: (options: MountOptions) => {
    mocks.mount(options);
    return { close: mocks.close, setHostContext: mocks.setHostContext };
  },
}));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: mocks.open }));

import { ConnectedAppView, hasConnectedAppView } from "./ConnectedAppView";

const args = {
  tool_slug: "MCP_LINEAR_LIST_ISSUES",
  arguments: { team: "web" },
  account: " work ",
};

const opened = {
  connection: "conn-1",
  uri: "ui://issues",
  html: "<p>Issues</p>",
  meta: null,
  sandbox: "https://sandbox.test/",
  tool: { name: "list_issues", title: "Issues" },
  result: null,
};

beforeEach(() => {
  mocks.invoke
    .mockReset()
    .mockImplementation(async (command: string) =>
      command === "apps_view_open" ? opened : { content: [] },
    );
  mocks.mount.mockClear();
  mocks.close.mockClear();
});
afterEach(cleanup);

describe("ConnectedAppView", () => {
  it("knows which finished steps show an app's own view", () => {
    expect(
      hasConnectedAppView({ name: "misty.integration.execute", state: "completed", args }),
    ).toBe(true);
    expect(hasConnectedAppView({ name: "integration_execute", state: "running", args })).toBe(
      false,
    );
    expect(hasConnectedAppView({ name: "files.read", state: "completed", args })).toBe(false);
    expect(
      hasConnectedAppView({
        name: "integration.execute",
        state: "completed",
        args: { tool_slug: "lower_case" },
      }),
    ).toBe(false);
  });

  it("opens the app's view with the call's input and the step's result", async () => {
    const result = { content: [{ type: "text", text: JSON.stringify({ data: { issues: 2 } }) }] };
    const { unmount } = render(<ConnectedAppView args={args} result={result} />);
    await waitFor(() => expect(mocks.mount).toHaveBeenCalled());
    expect(mocks.invoke).toHaveBeenCalledWith("apps_view_open", {
      toolSlug: "MCP_LINEAR_LIST_ISSUES",
      arguments: { team: "web" },
      account: "work",
    });
    const options = mocks.mount.mock.calls[0]![0] as MountOptions;
    expect(options.title).toBe("Issues");
    expect(options.toolInput).toEqual({ team: "web" });
    expect(options.toolResult).toEqual({
      content: [{ type: "text", text: '{"issues":2}' }],
      structuredContent: { issues: 2 },
    });
    expect(options.resource).toEqual({ uri: "ui://issues", html: "<p>Issues</p>", meta: {} });
    await options.server.callTool({ name: "refresh" });
    expect(mocks.invoke).toHaveBeenCalledWith("apps_view_call", {
      connection: "conn-1",
      name: "refresh",
      arguments: {},
    });
    await options.server.readResource({ uri: "ui://more" });
    expect(mocks.invoke).toHaveBeenCalledWith("apps_view_read", {
      connection: "conn-1",
      uri: "ui://more",
    });
    options.onOpenLink("https://linear.test/issue/1");
    expect(mocks.open).toHaveBeenCalledWith("https://linear.test/issue/1");
    unmount();
    expect(mocks.close).toHaveBeenCalledWith("The step was closed.");
  });

  it("reads a plain string result and leaves out what isn't data", async () => {
    render(<ConnectedAppView args={args} result={JSON.stringify({ data: "done" })} />);
    await waitFor(() => expect(mocks.mount).toHaveBeenCalled());
    expect((mocks.mount.mock.calls[0]![0] as MountOptions).toolResult).toEqual({
      content: [{ type: "text", text: "done" }],
    });
    cleanup();
    mocks.mount.mockClear();
    render(<ConnectedAppView args={args} result="not json" />);
    await waitFor(() => expect(mocks.mount).toHaveBeenCalled());
    expect((mocks.mount.mock.calls[0]![0] as MountOptions).toolResult).toBeUndefined();
  });

  it("shows nothing when the app has no view, or the step isn't an app call", async () => {
    mocks.invoke.mockResolvedValue(null);
    const { container } = render(<ConnectedAppView args={args} result={null} />);
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalled());
    await waitFor(() => expect(container.textContent).toBe(""));
    cleanup();
    const other = render(<ConnectedAppView args={{ tool_slug: 3 }} result={null} />);
    expect(other.container.textContent).toBe("");
  });

  it("says when the view can't be shown", async () => {
    mocks.invoke.mockRejectedValue({ message: "The app is signed out." });
    render(<ConnectedAppView args={args} result={null} />);
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByText("The app is signed out.")).toBeTruthy();
    cleanup();
    mocks.invoke.mockRejectedValue("nope");
    render(<ConnectedAppView args={args} result={null} />);
    expect(await screen.findByText("The app's view couldn't be shown.")).toBeTruthy();
  });
});
