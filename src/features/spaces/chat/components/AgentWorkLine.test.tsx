import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));

import { TooltipProvider } from "@misty/ui";
import { baseTurnItems, useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import type { ItemOf } from "@/features/agents/turns/turn_item_types";
import { mentionRunAsks } from "@/features/spaces/chat/chat_agent_ports";
import { useMentionRunAsks } from "@/features/spaces/chat/MentionRunAsks";
import { AgentWorkLine } from "./AgentWorkLine";

mentionRunAsks.provide(useMentionRunAsks);

const ask: ItemOf<"approval_request"> = {
  id: "item:run1:approval_request:abc",
  threadId: "run1",
  turnId: "run1",
  ordinal: 1,
  status: "waiting",
  type: "approval_request",
  requestId: "request:run1:abc",
  kind: "command",
  prompt: "Bash: ls ~/Desktop",
  options: [],
};

const entry = {
  userId: "me",
  agentId: "agent1",
  name: "Scout",
  status: { id: "agent1", name: "Scout", state: "working" as const, doing: "" },
};

function line(props: { runIds?: string[]; onlyWhenAsked?: boolean }) {
  return render(
    <TooltipProvider>
      <AgentWorkLine entry={entry} {...props} />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  invoke.mockReset();
  useTurnItemsStore.setState({ byRun: {} });
});
afterEach(cleanup);

describe("a mention run's work line", () => {
  it("shows the run's approval card to the person who ran it, who answers it here", async () => {
    invoke.mockResolvedValue(undefined);
    baseTurnItems("run1", [ask]);
    line({ runIds: ["run1"] });
    expect(screen.getByText("Bash: ls ~/Desktop")).toBeTruthy();
    expect(screen.getByText("Waiting for you")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Allow once" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("engine_answer_approval", {
        runId: "run1",
        requestId: "request:run1:abc",
        decision: { decision: "allow_once" },
      }),
    );
  });

  it("draws nothing of its own until the run asks, when presence hasn't shown the agent", () => {
    const { container } = line({ runIds: ["run1"], onlyWhenAsked: true });
    expect(container.textContent).toBe("");
  });

  it("shows no card once the ask has been answered", () => {
    baseTurnItems("run1", [{ ...ask, status: "completed" }]);
    line({ runIds: ["run1"] });
    expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
  });
});
