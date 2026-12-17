import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { SessionMcpStatus } from "./SessionMcpStatus";

const host = vi.hoisted(() => ({
  invoke: vi.fn(),
  account: "me",
  spaceId: "a",
  profile: "p",
  session: 4,
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/mobile", () => ({ isMobileApp: () => false }));
vi.mock("@/api/client/session", () => ({
  readAPISessionGeneration: () => host.session,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  useAgentAccountId: () => host.account,
}));
vi.mock("@/features/app-windows", () => ({
  useProfileWindowStore: (select: (state: unknown) => unknown) =>
    select({ profile: { id: host.profile }, windowId: "desk" }),
  useSpaceWindowStore: (select: (state: unknown) => unknown) =>
    select({ identity: { spaceId: host.spaceId } }),
}));
const snapshot = {
  active: true,
  collectedAt: 123,
  filtered: false,
  servers: [
    { name: "project", builtin: false, status: "needs-auth", tools: [] },
    { name: "misty", builtin: true, status: "connected", tools: ["list_tasks", "space_read"] },
    { name: "failed1", builtin: false, status: "failed", tools: [] },
  ],
};
beforeEach(() => {
  host.invoke.mockReset().mockResolvedValue(snapshot);
  Object.assign(host, { account: "me", spaceId: "a", profile: "p", session: 4 });
});
afterEach(cleanup);

const start = () => fireEvent.click(screen.getByRole("button", { name: "Session MCP servers" }));

it("opens only on request, groups Misty first and filters by tool name without a provider call", async () => {
  render(<SessionMcpStatus conversationId="c" />);
  expect(host.invoke).not.toHaveBeenCalled();
  start();
  await screen.findByText("misty");
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("agent_session_mcp_status", {
    request: { account: "me", spaceId: "a", profile: "p", windowId: "desk", conversationId: "c" },
  });
  expect(screen.getByText(/1 connected/).textContent).toContain("1 failed");
  expect(screen.getAllByRole("region").map((r) => r.getAttribute("aria-label"))).toEqual([
    "Misty",
    "Other servers",
  ]);
  const section = within(screen.getByRole("region", { name: "Misty" }));
  fireEvent.click(section.getByRole("button"));
  expect(section.getByText("list_tasks")).toBeTruthy();
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "SPACE" } });
  expect(screen.getByText("space_read")).toBeTruthy();
  expect(screen.queryByText("list_tasks")).toBeNull();
  expect(screen.queryByText("project")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("clears previous data on a failed read, handles a stopped session and never shows private host details", async () => {
  render(<SessionMcpStatus conversationId="c" />);
  start();
  await screen.findByText("misty");
  host.invoke.mockRejectedValueOnce("private session or path");
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await screen.findByRole("alert");
  expect(screen.queryByText("misty")).toBeNull();
  expect(screen.queryByText(/private session/)).toBeNull();
  host.invoke.mockResolvedValueOnce({
    active: false,
    filtered: false,
    collectedAt: null,
    servers: [],
  });
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  expect(await screen.findByText(/no local Claude Code session/)).toBeTruthy();
  expect(host.invoke.mock.calls.every(([name]) => name === "agent_session_mcp_status")).toBe(true);
});

it.each(["account", "spaceId", "profile", "conversationId", "session"])(
  "discards late results after %s changes",
  async (field) => {
    let finish!: (value: unknown) => void;
    host.invoke.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    );
    const view = render(<SessionMcpStatus conversationId="c" />);
    start();
    await waitFor(() => expect(host.invoke).toHaveBeenCalledTimes(1));
    if (field !== "conversationId")
      Object.assign(host, { [field]: field === "session" ? 5 : "changed" });
    view.rerender(
      <SessionMcpStatus conversationId={field === "conversationId" ? "changed" : "c"} />,
    );
    await act(async () => finish(snapshot));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByText("misty")).toBeNull();
  },
);

it.each(["https://private.example", "sk-thisismockonly123456"])(
  "rejects malformed host identifiers before display",
  async (name) => {
    host.invoke.mockResolvedValueOnce({ ...snapshot, servers: [{ ...snapshot.servers[0], name }] });
    render(<SessionMcpStatus conversationId="c" />);
    start();
    await screen.findByRole("alert");
    expect(screen.queryByText(name)).toBeNull();
  },
);
