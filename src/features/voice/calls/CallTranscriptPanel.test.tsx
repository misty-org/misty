import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CallTranscriptPanel } from "./CallTranscriptPanel";

afterEach(() => cleanup());

describe("CallTranscriptPanel", () => {
  it("shows only owned agents for summoning and exports transcript drafts", () => {
    const onSummonAgent = vi.fn();
    const onExportDraft = vi.fn();

    render(
      <CallTranscriptPanel
        callTitle="Design Review"
        spaceId="sp-1"
        currentUserId="alice"
        agents={[
          { id: "a1", name: "Scout", enabled: true, space_id: "sp-1", owner_user_id: "alice" },
          { id: "a2", name: "BobBot", enabled: true, space_id: "sp-1", owner_user_id: "bob" },
        ]}
        lines={[
          {
            id: "l1",
            speakerId: "alice",
            speakerName: "Alice",
            kind: "person",
            text: "Create a worktree for the sidebar fix.",
            timestamp: 100,
          },
          {
            id: "l2",
            speakerId: "alice",
            speakerName: "Scout, @alice's agent",
            kind: "agent",
            agentId: "a1",
            ownerUserId: "alice",
            text: "Noted the action items.",
            timestamp: 200,
          },
        ]}
        onSummonAgent={onSummonAgent}
        onExportDraft={onExportDraft}
      />,
    );

    expect(screen.getByText(/text only/i)).toBeTruthy();
    expect(screen.getByText("Scout, @alice's agent")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Summon agent/i }));
    expect(onSummonAgent).toHaveBeenCalledWith("a1");

    fireEvent.click(screen.getByRole("button", { name: /To worktree/i }));
    expect(onExportDraft).toHaveBeenCalledWith(
      expect.objectContaining({
        kind: "worktree",
        suggestedBranch: "call/design-review",
      }),
    );
  });
});
