import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { SideChatAccess } from "@/features/agents/conversations/view/side_chat_drafts";
import { TrackerThreadLinks, ThreadTrackerLinks } from "./TrackerThreadLinks";
const host = vi.hoisted(() => ({ own: true, read: vi.fn(), active: true }));
vi.mock("@/features/agents/conversations/ask/linked_trackers", () => ({
  privateTrackerLinks: host.read,
  trackerOwner: () => (host.own ? { scope: "s", current: () => host.active } : undefined),
}));
vi.mock("@/features/app-windows", () => ({ onSpaceWindowSwitch: () => () => undefined }));
vi.mock("@/api/client/session", () => ({ apiSessionInvalidEvent: "test:signout" }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/mobile", () => ({ isMobileApp: () => false }));
const proj = { spaceId: "s", projectId: "project" };
const available = [
  { id: "t1", label: "Review", detail: "Scout" },
  { id: "t2", label: "Changes", detail: "Another" },
];
const item = { number: 8, url: "https://github.com/owner/project/issues/8" };
const forward = (url = item.url) => (
  <TooltipProvider>
    <TrackerThreadLinks {...proj} kind="issue" item={{ ...item, url }} />
  </TooltipProvider>
);
const origin = { ...proj, agentId: "a", threadId: "t1", channelId: "c" };
const reverse = (single = true, channelId = "c") => (
  <TooltipProvider>
    <SideChatAccess.Provider value={{ origin, single, writable: true, account: "me" }}>
      <ThreadTrackerLinks channelId={channelId} conversationId="t1" agentId="a" />
    </SideChatAccess.Provider>
  </TooltipProvider>
);
const click = async (name: string) => fireEvent.click(await screen.findByRole("button", { name }));
beforeEach(() => {
  host.own = true;
  host.active = true;
  host.read.mockReset().mockResolvedValue({ linked: [], available });
});
afterEach(cleanup);
it("only reads after an explicit action, filters by agent and opens just the chosen link", async () => {
  render(forward());
  expect(host.read).not.toHaveBeenCalled();
  await click("Link private thread");
  const filter = await screen.findByRole("searchbox", { name: "Find a private thread" });
  fireEvent.change(filter, { target: { value: "scout" } });
  expect(screen.queryByText("Changes")).toBeNull();
  host.read.mockResolvedValue({ linked: [available[0]], available: [available[1]] });
  await click("Link Review in Scout");
  await click("Open Review in Scout");
  expect(host.read.mock.calls.map((call) => call[3])).toEqual([
    undefined,
    { kind: "link", id: "t1" },
    { kind: "open", id: "t1" },
  ]);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});
it("never renders reverse links in a shared or unrelated channel, and unlinks only the chosen reference", async () => {
  const page = render(reverse(false));
  expect(screen.queryByRole("button")).toBeNull();
  page.rerender(reverse(true, "other"));
  expect(screen.queryByRole("button")).toBeNull();
  page.rerender(reverse());
  host.read.mockResolvedValueOnce({
    linked: [{ id: "item", label: "Pull request #6", detail: "github.com/team/repo" }],
  });
  await click("Linked issues and pull requests");
  await click("Unlink Pull request #6 in github.com/team/repo");
  expect(host.read.mock.calls[1]?.[3]).toEqual({ kind: "unlink", id: "item" });
  expect(await screen.findByText(/Link this thread from an issue/)).toBeTruthy();
  expect(screen.queryByRole("searchbox")).toBeNull();
});
it("clears a failed refresh, hides private provider details and invalidates on signout", async () => {
  render(forward());
  await click("Link private thread");
  await screen.findByText("Review");
  host.read.mockRejectedValueOnce(new Error("/private/secret.txt"));
  await click("Refresh");
  expect(await screen.findByRole("alert")).toBeTruthy();
  expect(screen.queryByText("Review")).toBeNull();
  expect(document.body.textContent).not.toContain("/private");
  await click("Try again");
  await screen.findByText("Review");
  act(() => {
    window.dispatchEvent(new Event("test:signout"));
  });
  expect(screen.queryByRole("dialog")).toBeNull();
});
it("rejects invalid URLs, missing identities and stale responses", async () => {
  const page = render(forward("https://github.com/owner/project/issues/7"));
  expect(screen.queryByRole("button")).toBeNull();
  host.own = false;
  page.rerender(forward());
  expect(screen.queryByRole("button")).toBeNull();
  host.own = true;
  page.rerender(forward());
  let resolve!: (value: unknown) => void;
  host.read.mockReturnValueOnce(
    new Promise((done) => {
      resolve = done;
    }),
  );
  await click("Link private thread");
  const current = host.read.mock.calls[0]![2];
  expect(current()).toBe(true);
  page.unmount();
  expect(current()).toBe(false);
  await act(async () => resolve({ available, linked: [] }));
  expect(screen.queryByText("Review")).toBeNull();
});
