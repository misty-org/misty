import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type { SpaceConversation } from "@/features/spaces";
import type { AgentThreadRow } from "@/features/agents/channel-threads/thread_types";

const api = vi.hoisted(() => ({ list: vi.fn() }));

vi.mock("@/features/agents/channel-threads/thread_api", async (original) => {
  const real = await original<{ threadAPI: object }>();
  return { ...real, threadAPI: { ...real.threadAPI, list: api.list } };
});

import { useThreadStore } from "@/features/agents";
import { SidebarAgentChannel } from "./SidebarAgentChannel";

const thread = (id: string, patch: Partial<AgentThreadRow> = {}): AgentThreadRow => ({
  id,
  space_id: "team",
  conversation_id: "scout",
  maker_user_id: "me",
  main: false,
  open: true,
  title: id,
  title_by: null,
  session_version: 0,
  last_seq: 0,
  read_seq: 0,
  lease_user_id: null,
  queued: 0,
  members: [],
  created_at: "2026-12-01",
  updated_at: "2026-12-01",
  ...patch,
});

const single = (patch: Partial<SpaceConversation>) =>
  ({
    id: "scout",
    kind: "agent",
    audience: "single",
    title: "Scout and me",
    readable: true,
    agent_id: "scout-agent",
    project_id: null,
    created_at: "2026-12-01",
    updated_at: "2026-12-01",
    participants: [],
    permissions: ["messages.read", "channels.manage"],
    ...patch,
  }) as SpaceConversation;

function show(conversation: SpaceConversation) {
  render(
    <TooltipProvider>
      <SidebarAgentChannel
        spaceId="team"
        conversation={conversation}
        here={{ conversation: null, thread: null }}
        menu={(row, threadAction) => (
          <>
            {row}
            {threadAction}
          </>
        )}
        onOpen={vi.fn()}
        onOpenClosed={vi.fn()}
      />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  useThreadStore.setState({ channels: {} });
  api.list.mockReset();
  api.list.mockResolvedValue({
    threads: [
      thread("main", { main: true }),
      thread("Pricing", { last_seq: 3, read_seq: 1, updated_at: "2026-12-02" }),
    ],
  });
});

afterEach(cleanup);

describe("SidebarAgentChannel", () => {
  it("keeps a single whose agent's Project was deleted reachable, with its threads", async () => {
    show(single({ project_id: null }));
    expect(await screen.findByText("Pricing")).toBeTruthy();
    expect(api.list).toHaveBeenCalledWith("team", "scout", expect.any(Function));
    expect(screen.getByLabelText("Only you")).toBeTruthy();
    expect(screen.getByRole("button", { name: "New thread" })).toBeTruthy();
  });

  it("keeps a single whose agent was removed reachable, with no new thread to start", async () => {
    show(single({ agent_id: null, agent_unavailable: "removed" }));
    expect(await screen.findByText("Pricing")).toBeTruthy();
    expect(screen.getByLabelText("Only you")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "New thread" })).toBeNull();
  });

  it("marks a single it can't read as its maker's own, and loads nothing", () => {
    show(single({ readable: false }));
    expect(screen.getByText("Scout and me")).toBeTruthy();
    expect(screen.getByLabelText("Only you")).toBeTruthy();
    expect(api.list).not.toHaveBeenCalled();
  });
});
