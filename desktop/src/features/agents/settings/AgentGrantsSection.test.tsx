import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
const mocks = vi.hoisted(() => ({ list: vi.fn(), revoke: vi.fn(), revokeAll: vi.fn() }));
vi.mock("@/features/agents/grants/api", async (original) => ({
  ...(await original<Record<string, unknown>>()),
  grantsAPI: { list: mocks.list, revoke: mocks.revoke, revokeAll: mocks.revokeAll },
}));
vi.mock("@/shared/lib/confirmAction", () => ({ confirmAction: vi.fn(async () => true) }));
import { NoticeViewport } from "@misty-ui/desktop";
import { clearCachedResources } from "@/api/cache/cachedResource";
import { AgentGrantsSection } from "./AgentGrantsSection";

afterEach(() => {
  cleanup();
  clearCachedResources();
});

const push = {
  id: "grant_1",
  agent_id: "agent_1",
  agent_name: "Builder",
  action: "schedule.remove",
  scope_kind: "schedule",
  scope_id: "schedule_1",
  label: "Remove the weekly digest schedule",
  created_at: "2026-10-01T00:00:00Z",
  use_count: 0,
};

it("shows a spinner first, then grants by agent, and revokes one", async () => {
  let resolve!: (value: { grants: (typeof push)[] }) => void;
  mocks.list.mockReturnValueOnce(new Promise((done) => (resolve = done)));
  render(<AgentGrantsSection />);
  expect(screen.getByRole("status", { name: "Approvals" })).toBeTruthy();
  expect(screen.queryByText(/Loading/)).toBeNull();
  await act(async () => resolve({ grants: [push] }));
  expect(screen.getByText("Remove the weekly digest schedule")).toBeTruthy();
  expect(screen.getByText(/For Builder, not used yet/)).toBeTruthy();
  mocks.revoke.mockResolvedValueOnce(undefined);
  mocks.list.mockResolvedValueOnce({ grants: [] });
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Revoke" })));
  expect(mocks.revoke).toHaveBeenCalledWith("grant_1");
  expect(screen.queryByText("Remove the weekly digest schedule")).toBeNull();
});

it("revokes every grant for an agent", async () => {
  mocks.list
    .mockResolvedValueOnce({ grants: [push, { ...push, id: "grant_2", label: "Merge it" }] })
    .mockResolvedValueOnce({ grants: [] });
  mocks.revokeAll.mockResolvedValueOnce({ revoked: 1 });
  render(<AgentGrantsSection />);
  await act(async () => {});
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Revoke all" })));
  expect(mocks.revokeAll).toHaveBeenCalledWith("agent_1");
});

it("explains a failed load in plain language", async () => {
  mocks.list.mockRejectedValueOnce(new Error("500 internal"));
  render(
    <>
      <NoticeViewport />
      <AgentGrantsSection />
    </>,
  );
  await act(async () => {});
  expect((await screen.findByRole("alert")).textContent).toMatch(
    /couldn’t load your remembered approvals/,
  );
  expect(screen.queryByText(/500/)).toBeNull();
});
