import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { openRouteEvent } from "@/shared/lib/open_route";
import { WorkbenchThreadsPage } from "./WorkbenchThreadsPage";
import { setThreadLifecycle } from "./hub_live";

const host = vi.hoisted(() => ({
  request: vi.fn(),
  account: "alice",
  profiles: "alice",
}));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: host.request }));
vi.mock("@/features/agents", async () => {
  const { spaceChatPath } = await import("@/features/spaces/chat/chat_route");
  return {
    AgentAvatar: () => null,
    agentThreadEvent: "test:agent-threads",
    useAgentAccountId: () => host.account,
    useSpaceAgents: (space: string) => [{ id: "bot", name: "Agent for " + space }],
    usePersonalAgentsStore: (pick: (s: { accountId: string }) => unknown) =>
      pick({ accountId: host.profiles }),
    agentThreadPath: (space: string, channel: string, thread: string) =>
      spaceChatPath(space, new URLSearchParams({ conversation: channel, thread })),
  };
});

const row = (id: string, extra: object = {}) => ({
  id,
  title: "Review " + id,
  conversation_id: "agent:channel",
  agent_id: "bot",
  last_activity_at: "2026-12-15T10:43:00Z",
  ...extra,
});
const target = "Team one";
const path = "/spaces/Team%20one/agent-threads";
const lifecycle = "/spaces/Team%20one/conversations/agent%3Achannel/agent-threads/id%2F1";
const action = async (name: string) => {
  fireEvent.keyDown(screen.getByRole("button", { name: "Actions for Review id/1" }), {
    key: "Enter",
  });
  fireEvent.click(await screen.findByRole("menuitem", { name }));
};

beforeEach(() => {
  host.request.mockReset();
  host.account = "alice";
  host.profiles = "alice";
});
afterEach(cleanup);

it("opens the exact thread in its original space without a run, message or action in another space", async () => {
  const opened = vi.fn();
  window.addEventListener(openRouteEvent, opened);
  try {
    host.request.mockResolvedValue({
      threads: [row("id/1"), row("foreign", { space_id: "elsewhere" })],
    });
    render(<WorkbenchThreadsPage spaceId={target} />);
    fireEvent.click(await screen.findByText("Review id/1"));
    expect(screen.getByText("Agent for Team one")).toBeTruthy();
    expect(screen.queryByText("Review foreign")).toBeNull();
    expect(opened.mock.calls[0][0].detail).toEqual({
      route: "/spaces/Team%20one/social/misty?conversation=agent%3Achannel&thread=id%2F1",
      newTab: true,
    });
    expect(host.request).toHaveBeenCalledExactlyOnceWith(
      path,
      expect.objectContaining({ signal: expect.any(AbortSignal) }),
    );
  } finally {
    window.removeEventListener(openRouteEvent, opened);
  }
});

it("aborts stale requests and drops previous lists, filters and avatars across accounts and spaces", async () => {
  let resolve!: (result: unknown) => void;
  host.request
    .mockImplementationOnce(
      () =>
        new Promise((accept) => {
          resolve = accept;
        }),
    )
    .mockResolvedValueOnce({ threads: [row("second")] })
    .mockResolvedValueOnce({ threads: [row("fresh")] });
  const page = render(<WorkbenchThreadsPage spaceId="first" />);
  const signal = host.request.mock.calls[0][1].signal;
  page.rerender(<WorkbenchThreadsPage spaceId="second" />);
  expect(signal.aborted).toBe(true);
  await screen.findByText("Review second");
  await act(async () => resolve({ threads: [row("stale")] }));
  expect(screen.queryByText("Review stale")).toBeNull();
  fireEvent.change(screen.getByLabelText("Search threads"), { target: { value: "second" } });
  host.account = "bob";
  page.rerender(<WorkbenchThreadsPage spaceId="second" />);
  expect(screen.queryByText("Review second")).toBeNull();
  await screen.findByText("Review fresh");
  expect(screen.queryByText("Agent for second")).toBeNull();
  expect((screen.getByLabelText("Search threads") as HTMLInputElement).value).toBe("");
});

it("merges older results without duplicating pinned extras, preserves page depth across refresh and limits realtime reloads to this Space", async () => {
  host.request.mockImplementation(async (url: string) =>
    url === path
      ? { threads: [row("first"), row("older", { pinned_at: "2026-12-15" })], next: "next+cursor" }
      : { threads: [row("older", { pinned_at: "2026-12-15" }), row("last")] },
  );
  render(<WorkbenchThreadsPage spaceId={target} />);
  fireEvent.click(await screen.findByRole("button", { name: "Load older threads" }));
  await screen.findByText("Review last");
  expect(screen.getAllByText("Review older")).toHaveLength(1);
  expect(host.request.mock.calls[1][0]).toBe(path + "?before=next%2Bcursor");
  expect(screen.queryByRole("button", { name: "Load older threads" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Refresh agent threads" }));
  await waitFor(() => expect(host.request).toHaveBeenCalledTimes(4));
  expect(screen.getByText("Review last")).toBeTruthy();
  vi.useFakeTimers();
  try {
    const update = (space_id: string) =>
      window.dispatchEvent(new CustomEvent("test:agent-threads", { detail: { space_id } }));
    update("different");
    await act(async () => vi.advanceTimersByTimeAsync(350));
    expect(host.request).toHaveBeenCalledTimes(4);
    update(target);
    update(target);
    await act(async () => vi.advanceTimersByTimeAsync(350));
    expect(host.request).toHaveBeenCalledTimes(6);
  } finally {
    vi.useRealTimers();
  }
});

it("uses the server pin endpoint and accepts the next authoritative value after a refresh", async () => {
  let pinned: string | null = null;
  host.request.mockImplementation(async (url: string, init: RequestInit) => {
    if (url === path) return { threads: [row("id/1", { pinned_at: pinned })] };
    pinned = init.method === "PUT" ? "2026-12-15T10:30:00Z" : null;
    return { pinned_at: pinned };
  });
  render(<WorkbenchThreadsPage spaceId={target} />);
  await screen.findByText("Review id/1");
  await action("Pin");
  await waitFor(() => expect(host.request).toHaveBeenCalledTimes(3));
  expect(host.request).toHaveBeenCalledWith(lifecycle + "/pinned", { method: "PUT", body: "{}" });
  await screen.findByRole("region", { name: "Pinned" });
  await action("Unpin");
  await waitFor(() => expect(host.request).toHaveBeenCalledTimes(5));
  expect(host.request).toHaveBeenCalledWith(lifecycle + "/pinned", { method: "DELETE" });
  await screen.findByRole("region", { name: "Active" });
  pinned = "2026-12-15T10:33:00Z";
  fireEvent.click(screen.getByRole("button", { name: "Refresh agent threads" }));
  await screen.findByRole("region", { name: "Pinned" });
});

it("sends lifecycle clear flags and leaves the rename dialog open on a failed group change", async () => {
  host.request.mockResolvedValue({ threads: [row("id/1", { group_name: "Original" })] });
  await setThreadLifecycle(target, "agent:channel", "id/1", {
    snoozed_until: null,
    group_name: null,
  });
  expect(host.request).toHaveBeenCalledWith(lifecycle + "/lifecycle", {
    method: "PATCH",
    body: JSON.stringify({ clear_snooze: true, clear_group: true }),
  });
  render(<WorkbenchThreadsPage spaceId={target} />);
  await screen.findByText("Review id/1");
  await action("Rename group");
  host.request.mockRejectedValueOnce(new Error("Could not save this group."));
  fireEvent.change(await screen.findByLabelText("Group name"), { target: { value: "New group" } });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(await screen.findByText("Could not save this group.")).toBeTruthy();
  expect((screen.getByLabelText("Group name") as HTMLInputElement).value).toBe("New group");
  expect(screen.getByText("Original")).toBeTruthy();
});

it("shows retry on failure and clears rows immediately when access is revoked", async () => {
  host.request
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce({ threads: [row("now")] })
    .mockRejectedValueOnce({ status: 403 });
  render(<WorkbenchThreadsPage spaceId={target} />);
  fireEvent.click(await screen.findByRole("button", { name: "Retry" }));
  await screen.findByText("Review now");
  fireEvent.click(screen.getByRole("button", { name: "Refresh agent threads" }));
  await screen.findByRole("button", { name: "Retry" });
  expect(screen.queryByText("Review now")).toBeNull();
});

it("copies a Misty deep link for the selected agent thread and includes a prompt only on explicit request", async () => {
  const writeText = vi.fn(async (_text: string) => undefined);
  const holder = Object.getOwnPropertyDescriptor(navigator, "clipboard");
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  try {
    host.request.mockResolvedValue({ threads: [row("id/1")] });
    render(<WorkbenchThreadsPage spaceId={target} />);
    await screen.findByText("Review id/1");
    await action("Copy thread link");
    await action("Copy prompt link");
    const links = writeText.mock.calls.map(([value]) => new URL(value));
    expect(links).toHaveLength(2);
    for (const link of links) {
      expect(link.protocol).toBe("misty:");
      expect(link.host).toBe("open");
      expect(link.pathname).toBe("/spaces/Team%20one/social/misty");
      expect(link.searchParams.get("thread")).toBe("id/1");
      expect(link.searchParams.get("conversation")).toBe("agent:channel");
    }
    expect(links[0].searchParams.has("prompt")).toBe(false);
    expect(links[1].searchParams.get("prompt")).toBe("Review id/1");
    expect(host.request).toHaveBeenCalledOnce();
  } finally {
    if (holder) Object.defineProperty(navigator, "clipboard", holder);
    else Reflect.deleteProperty(navigator, "clipboard");
  }
});

it("keeps the final row and its actions accessible in a narrow pane", async () => {
  const threads = Array.from({ length: 8 }, (_, i) => row(String(i)));
  host.request.mockResolvedValue({ threads });
  render(
    <div style={{ width: 260 }}>
      <WorkbenchThreadsPage spaceId={target} />
    </div>,
  );
  await screen.findByText("Review 7");
  expect(screen.getAllByRole("button", { name: /Actions for Review/ })).toHaveLength(8);
  const actionButton = screen.getByRole("button", { name: "Actions for Review 7" });
  expect(actionButton.closest(".opacity-0")).toBeNull();
  fireEvent.keyDown(actionButton, { key: "Enter" });
  expect(await screen.findByRole("menuitem", { name: "Snooze until tomorrow" })).toBeTruthy();
});
