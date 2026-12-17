import type * as UI from "@misty/ui";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useServerChoice } from "@/api/deployment/server_choice";
import { useUserStore } from "@/features/account/sessions/use_user_store";
import { ConnectedAgentsSection } from "./ConnectedAgentsSection";

const mocks = vi.hoisted(() => ({ request: vi.fn(), notify: vi.fn() }));
vi.mock("@/api/client/request", () => ({ apiRequest: mocks.request }));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof UI>()),
  notify: mocks.notify,
}));
const spaces = [
  { id: "space-a", name: "Misty" },
  { id: "space-b", name: "Studio" },
];
const item = {
  id: "request-1",
  client_name: "Local CLI",
  origin: "http://127.0.0.1:5132",
  scope: "mcp:read mcp:write",
  space_id: "space-a",
  expires_at: new Date(Date.now() + 600000).toISOString(),
};
const enterCode = () => {
  fireEvent.click(screen.getByRole("button", { name: "Connect agent" }));
  const field = screen.getByLabelText("Connection code");
  fireEvent.change(field, { target: { value: "abcd-efgh-2345" } });
  fireEvent.click(screen.getByRole("button", { name: "Review access" }));
};
const reviewRequests = () =>
  mocks.request.mock.calls
    .filter(([path]) => path === "/me/mcp/review")
    .map(([, init]) => JSON.parse(init.body));
describe("MCP agent access", () => {
  beforeEach(() => {
    useUserStore.setState({
      me: {
        id: "ana",
        email: "ana@misty.test",
        username: "ana",
        created_at: "2026-01-01T00:00:00Z",
      },
      accountId: "ana",
    });
    useServerChoice.setState({
      choice: { mode: "server", url: "https://api.misty.test/v1" },
      loaded: true,
    });
    mocks.request
      .mockReset()
      .mockImplementation(async (path) => (path === "/me/mcp/connections" ? [] : item));
  });
  afterEach(() => {
    cleanup();
    useUserStore.getState().clear();
    useServerChoice.setState({ choice: null, loaded: false });
    vi.clearAllMocks();
  });
  it("reviews before granting, binds the exact code, and defaults to read only", async () => {
    render(<ConnectedAgentsSection spaces={spaces} />);
    enterCode();
    expect(await screen.findByText(item.origin)).toBeTruthy();
    expect(screen.getByText("ana@misty.test")).toBeTruthy();
    expect(reviewRequests()).toEqual([{ decision: "lookup", code: "ABCDEFGH2345" }]);
    const approve = screen.getByRole("button", { name: "Approve read only" });
    fireEvent.click(approve);
    await waitFor(() => expect(screen.queryByText("Review agent access")).toBeNull());
    expect(reviewRequests()[1]).toEqual({
      decision: "approve",
      id: item.id,
      code: "ABCDEFGH2345",
      space_id: "space-a",
      scope: "mcp:read",
    });
  });
  it("cannot approve a different Space and can deny without a grant", async () => {
    render(<ConnectedAgentsSection spaces={spaces.slice(1)} />);
    enterCode();
    expect(await screen.findByText(/requested Space is unavailable/)).toBeTruthy();
    expect(
      (screen.getByRole("button", { name: "Approve read only" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Deny" }));
    await waitFor(() =>
      expect(reviewRequests()[1]).toEqual({ decision: "deny", id: item.id, code: "ABCDEFGH2345" }),
    );
  });
  it("discards an outstanding request when the account changes", async () => {
    let resolve!: (value: typeof item) => void;
    mocks.request.mockImplementation(async (path) =>
      path === "/me/mcp/connections"
        ? []
        : new Promise((done) => {
            resolve = done;
          }),
    );
    render(<ConnectedAgentsSection spaces={spaces} />);
    enterCode();
    act(() => useUserStore.setState({ accountId: "else" }));
    await act(async () => resolve(item));
    expect(screen.queryByText(item.origin)).toBeNull();
    expect(reviewRequests()).toHaveLength(1);
  });
  it("allows revoking only a listed connection by id", async () => {
    mocks.request.mockResolvedValueOnce([item]).mockResolvedValue([]);
    render(<ConnectedAgentsSection spaces={spaces} />);
    fireEvent.click(await screen.findByRole("button", { name: "Disconnect" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Disconnect" })).toBeNull());
    expect(mocks.request).toHaveBeenCalledWith("/me/mcp/revoke", {
      method: "POST",
      body: JSON.stringify({ id: item.id }),
    });
  });
});
