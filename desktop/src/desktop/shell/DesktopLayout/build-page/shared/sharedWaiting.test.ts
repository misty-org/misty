import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useSharedStore } from "./sharedStore";
import { recordOfTurn, testTurn, testWorkspace } from "./shared.testFixtures";

const mocks = vi.hoisted(() => ({ notify: vi.fn(), queue: vi.fn(), open: vi.fn() }));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));
vi.mock("@/shared/lib/openRoute", () => ({ requestOpenRoute: mocks.open }));
vi.mock("./sharedApi", () => ({ sharedWorkspacesAPI: { queue: mocks.queue } }));
vi.mock("./sharedTranscript", async (original) => ({
  ...(await original<object>()),
  turnWaits: (turn: { reason: string }) => turn.reason === "asks",
}));
const { useSharedWaiting } = await import("./sharedWaiting");

const asking = testTurn("t1", { state: "running", reason: "asks", turn: recordOfTurn("t1", []) });
const watch = (shown?: string, workspaces = [testWorkspace()]) =>
  renderHook(() => useSharedWaiting("s", workspaces, "ana", shown));

beforeEach(() => {
  vi.clearAllMocks();
  useSharedStore.setState({ queue: {} });
});
afterEach(cleanup);

it("tells the person once that their agent waits, and takes them there", async () => {
  mocks.queue.mockResolvedValue([asking]);
  const { result, rerender } = watch();
  await waitFor(() => expect([...result.current]).toEqual(["w"]));
  rerender();
  expect(mocks.notify).toHaveBeenCalledTimes(1);
  expect(mocks.notify.mock.calls[0]![0].message).toContain("is waiting for you in Shop");
  mocks.notify.mock.calls[0]![0].action.onSelect();
  expect(mocks.open).toHaveBeenCalledWith(expect.stringContaining("shared=w&chat=chat"));
});

it("stays quiet about a workspace on screen and about someone else's agent", async () => {
  mocks.queue.mockResolvedValue([asking]);
  const { result } = watch("w");
  await waitFor(() => expect(result.current.size).toBe(1));
  expect(mocks.notify).not.toHaveBeenCalled();
  cleanup();
  useSharedStore.setState({ queue: { w: [{ ...asking, user_id: "bo" }] } });
  mocks.queue.mockResolvedValue([{ ...asking, user_id: "bo" }]);
  expect(watch().result.current.size).toBe(0);
  expect(mocks.notify).not.toHaveBeenCalled();
});

it("asks nothing about workspaces this person hasn't joined", () => {
  watch(undefined, [testWorkspace({ members: [] })]);
  expect(mocks.queue).not.toHaveBeenCalled();
});
