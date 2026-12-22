import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import fixture from "../../../../../tests/fixtures/architecture_contract.json";
import { useUserStore } from "@/features/account/core";
import { seedTurnItems, useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import { AgentConversationTranscript } from "./AgentConversationTranscript";
import {
  buildStructuredTranscript,
  hasAnsiNoise,
  type StructuredRunEvent,
} from "./structured_transcript_adapter";

beforeEach(() => {
  useUserStore.setState({
    accountId: fixture.owners[0].id,
    me: {
      id: fixture.owners[0].id,
      username: fixture.owners[0].name,
      email: "alex@misty.test",
    } as never,
  });
});

afterEach(() => {
  cleanup();
  useTurnItemsStore.setState({ byRun: {} });
  useUserStore.setState({ accountId: "", me: null });
});

describe("structured_transcript_adapter (D00 contract fixture)", () => {
  it("deduplicates seq 5, preserves tool call + approval + ORBIT-A answer, strips ANSI noise, and aligns both senders on the left", async () => {
    const noisyEvents: StructuredRunEvent[] = [
      ...(fixture.events as StructuredRunEvent[]),
      // Inject raw terminal/ANSI noise event that must be rejected
      {
        run_id: fixture.run.id,
        seq: 99,
        kind: "pty_output",
        timestamp: "2026-12-20T12:00:05Z",
        payload: { chunk: "\x1b[32malex@macbook ~ %\x1b[0m ls -la\r\n" },
      },
    ];

    const adapted = buildStructuredTranscript({
      sessionId: fixture.session.id,
      title: fixture.session.title,
      viewerUserId: fixture.owners[0].id,
      promptAuthor: {
        id: fixture.owners[0].id,
        name: fixture.owners[0].name,
        role: "human",
      },
      run: {
        ...fixture.run,
        actor_kind: fixture.run.actor_kind as "human" | "agent" | "bot",
      },
      events: noisyEvents,
    });

    // Duplicate seq: 5 was dropped and raw PTY noise event was rejected
    expect(adapted.dedupedCount).toBe(1);
    expect(adapted.events.map((e) => e.seq)).toEqual([1, 2, 3, 4, 5, 6]);
    expect(adapted.deliveryState).toBe("sent");

    // Approval request + decision preserved cleanly
    expect(adapted.approvals).toHaveLength(1);
    expect(adapted.approvals[0]).toMatchObject({
      approvalId: "apr_fixture_1",
      tool: "read_file",
      summary: "Read README.md in Orbit",
      status: "decided",
      decision: "allow_once",
      actorUserId: "usr_alex",
    });

    // Tool call preserved in turnItems and message progress
    const toolItem = adapted.turnItems.find((item) => item.type === "tool");
    expect(toolItem).toBeTruthy();
    if (toolItem?.type === "tool") {
      expect(toolItem.name).toBe("read_file");
      expect(toolItem.output).toBe("ORBIT-A\n");
    }

    // Seed turn items store and render through shared AgentConversationTranscript
    seedTurnItems(fixture.run.id, adapted.turnItems);

    const { container } = render(
      <AgentConversationTranscript
        showCreate={false}
        onCreate={() => {}}
        onRunPlan={() => {}}
        onKeepPlanning={() => {}}
        view={{
          conversation: adapted.conversation,
          agent: adapted.agentProfile,
          working: false,
          onRetry: () => {},
        }}
      />,
    );

    // Final structured answer "ORBIT-A" is rendered
    expect(await screen.findByText("ORBIT-A")).toBeTruthy();
    // Zero ANSI / CLI prompt noise in the rendered transcript
    expect(hasAnsiNoise(container.textContent ?? "")).toBe(false);
    expect(container.textContent).not.toContain("alex@macbook");

    // Viewer prompt is left-aligned (outgoing=true)
    const promptArticle = screen.getByRole("article", { name: "Message from Alex" });
    expect(promptArticle.querySelector(".justify-self-end")).toBeNull();

    // Agent reply is left-aligned (outgoing=false), even though owned by viewer Alex
    const agentArticle = screen.getByRole("article", { name: "Message from Claude" });
    expect(agentArticle.querySelector(".justify-self-end")).toBeNull();
  });
});
