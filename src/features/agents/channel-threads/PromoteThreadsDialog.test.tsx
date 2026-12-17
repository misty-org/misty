import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { AgentThreadRow } from "./thread_types";
import { PromoteThreadsDialog, eligibleThreadsForPromotion } from "./PromoteThreadsDialog";

const promoteMock = vi.hoisted(() => vi.fn());

vi.mock("./thread_api", () => ({
  threadAPI: {
    promoteThreads: promoteMock,
  },
}));

function makeThread(id: string, overrides: Partial<AgentThreadRow> = {}): AgentThreadRow {
  return {
    id,
    space_id: "sp-1",
    conversation_id: "ch-1",
    maker_user_id: "alice",
    main: false,
    open: true,
    title: `Thread ${id}`,
    title_by: "alice",
    session_version: 2,
    last_seq: 5,
    read_seq: 5,
    lease_user_id: null,
    queued: 0,
    members: ["alice"],
    created_at: "2026-12-17T00:00:00Z",
    updated_at: "2026-12-17T00:00:00Z",
    ...overrides,
  };
}

describe("PromoteThreadsDialog", () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("filters ineligible threads and submits selected threads to promoteThreads", async () => {
    promoteMock.mockResolvedValue({
      project_id: "proj-9",
      space_id: "sp-1",
      thread_ids: ["t-1", "t-2"],
    });
    const threads = [
      makeThread("t-1", { title: "Alpha" }),
      makeThread("t-2", { title: "Beta", last_seq: 9, session_version: 3 }),
      makeThread("t-busy", { title: "Running", lease_user_id: "alice" }),
      makeThread("t-imported", { title: "Imported", imported: true }),
      makeThread("t-promoted", { title: "Already promoted", promoted_project_id: "proj-1" }),
    ];

    expect(eligibleThreadsForPromotion(threads).map((t) => t.id)).toEqual(["t-1", "t-2"]);

    const onPromoted = vi.fn();
    const onClose = vi.fn();
    render(
      <PromoteThreadsDialog
        open
        spaceId="sp-1"
        channelId="ch-1"
        agentId="agent-1"
        threads={threads}
        titles={{ "t-1": "Alpha", "t-2": "Beta" }}
        onClose={onClose}
        onPromoted={onPromoted}
      />,
    );

    expect(screen.queryByText("Running")).toBeNull();
    expect(screen.queryByText("Imported")).toBeNull();

    fireEvent.change(screen.getByLabelText("Project name"), { target: { value: "Release 2" } });
    fireEvent.click(screen.getByRole("checkbox", { name: "Alpha" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Beta" }));
    fireEvent.click(screen.getByRole("button", { name: "Promote selected" }));

    await waitFor(() =>
      expect(promoteMock).toHaveBeenCalledWith("sp-1", {
        name: "Release 2",
        threads: [
          {
            conversation_id: "ch-1",
            thread_id: "t-1",
            agent_id: "agent-1",
            last_seq: 5,
            session_version: 2,
          },
          {
            conversation_id: "ch-1",
            thread_id: "t-2",
            agent_id: "agent-1",
            last_seq: 9,
            session_version: 3,
          },
        ],
      }),
    );
    expect(onPromoted).toHaveBeenCalledWith("proj-9");
    expect(onClose).toHaveBeenCalled();
  });
});
