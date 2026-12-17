import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SidebarAgentThreads } from "./SidebarAgentThreads";
import type { AgentThreadRow } from "./thread_types";

const mocks = vi.hoisted(() => ({
  forkThread: vi.fn(),
  forceStopThread: vi.fn(),
  loadChannel: vi.fn(),
}));

vi.mock("@/features/account/core", () => ({
  useUserStore: (selector?: (state: { user: { id: string } }) => unknown) =>
    selector ? selector({ user: { id: "user-1" } }) : { user: { id: "user-1" } },
}));

vi.mock("./thread_orchestration", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./thread_orchestration")>();
  return {
    ...actual,
    forkThread: (...args: unknown[]) => mocks.forkThread(...args),
    forceStopThread: (...args: unknown[]) => mocks.forceStopThread(...args),
  };
});

vi.mock("./thread_store", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./thread_store")>();
  return {
    ...actual,
    loadChannel: (...args: unknown[]) => mocks.loadChannel(...args),
  };
});

vi.mock("./thread_read", () => ({
  useThreadUnread: () => () => false,
}));

describe("SidebarAgentThreads orchestration actions", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.loadChannel.mockResolvedValue(undefined);
    mocks.forkThread.mockResolvedValue({ id: "thread-fork-1" });
    mocks.forceStopThread.mockResolvedValue("stopped");
  });

  afterEach(() => cleanup());

  it("renders Fork thread and Force stop menu actions for leased threads", async () => {
    const thread = {
      id: "thread-1",
      title: "Auth refactor",
      open: true,
      main: false,
      updated_at: "2026-12-17T00:00:00Z",
      maker_user_id: "user-1",
      members: ["user-1"],
      lease_user_id: "user-1",
      run_sender_user_id: "user-1",
      last_seq: 1,
      session_version: 1,
    } as unknown as AgentThreadRow;

    const onOpenThread = vi.fn();
    render(
      <SidebarAgentThreads
        state={{
          place: {
            spaceId: "space-1",
            channelId: "chan-1",
            projectId: "proj-1",
            agentId: "agent-1",
          },
          threads: [thread],
          titles: {},
          working: false,
          unread: false,
        }}
        openThread={null}
        canManage={true}
        onOpenThread={onOpenThread}
      />,
    );

    fireEvent.pointerDown(screen.getByRole("button", { name: "Thread actions" }));

    const forkItem = await screen.findByText("Fork thread");
    expect(screen.getByText("Force stop")).toBeTruthy();

    fireEvent.click(forkItem);
    await waitFor(() => expect(mocks.forkThread).toHaveBeenCalledOnce());
    await waitFor(() => expect(mocks.loadChannel).toHaveBeenCalledOnce());
  });
});
