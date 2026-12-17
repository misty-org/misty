import { describe, expect, it } from "vitest";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { agentOwnerBadgeText } from "./ChatMessageRow";

function makeAgentMessage(runByName?: string): SpaceMessage {
  return {
    seq: 1,
    id: "m1",
    space_id: "sp-1",
    sender_user_id: "u-alice",
    sender_name: "Scout",
    sender_kind: "agent",
    sender_agent_id: "ag-1",
    sender: {
      kind: "agent",
      agent_id: "ag-1",
      run_by_user_id: "u-alice",
      ...(runByName ? { run_by_name: runByName } : {}),
      display_name: "Scout",
    },
    content: [{ type: "text", text: "Done" }],
    created_at: "2026-12-17T00:00:00Z",
  };
}

describe("agentOwnerBadgeText", () => {
  it("shows owning human attribution when run_by_name is present and falls back to Agent", () => {
    expect(agentOwnerBadgeText(makeAgentMessage("alice"))).toBe("@alice's agent");
    expect(agentOwnerBadgeText(makeAgentMessage())).toBe("Agent");
  });
});
