import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useUserStore } from "@/features/account";
import { useMemberAgents } from "@/features/spaces";
import { useCallSession } from "./call_session_store";
import { publishCallTranscriptLine, useCallTranscriptStore } from "./call_transcript_store";
import { CallTranscriptDrawer, callTranscriptKey } from "./CallTranscriptDrawer";

vi.mock("@misty/ui", async (original) => {
  const ui = await original<Record<string, unknown>>();
  return {
    ...ui,
    notify: vi.fn(),
  };
});

describe("CallTranscriptDrawer", () => {
  beforeEach(() => {
    useCallSession.getState().clear();
    useCallTranscriptStore.setState({ open: false, linesByCall: {} });
    useMemberAgents.setState({ bySpace: {} });
    useUserStore.setState({
      me: { id: "user-1", username: "maya", email: "maya@misty.test" } as never,
    });
  });

  it("stays hidden when closed and streams live captions + owned agent summons when open", () => {
    const where = {
      kind: "people" as const,
      title: "Design sync",
      live: true,
      canShow: true,
      voiceSpaceId: "space-1",
      voiceChannelId: "chan-1",
      open: vi.fn(),
      isHome: () => true,
    };
    useCallSession.setState({ where });
    useMemberAgents
      .getState()
      .receive("space-1", "user-1", [
        { id: "agent-owned", name: "Scout", state: "resting", doing: "" },
      ]);
    useMemberAgents
      .getState()
      .receive("space-1", "user-2", [
        { id: "agent-other", name: "OtherBot", state: "resting", doing: "" },
      ]);

    const { rerender } = render(<CallTranscriptDrawer />);
    expect(screen.queryByRole("complementary", { name: "Call transcript" })).toBeNull();

    act(() => {
      useCallTranscriptStore.getState().setOpen(true);
    });
    rerender(<CallTranscriptDrawer />);

    expect(screen.getByRole("complementary", { name: "Call transcript" })).toBeTruthy();

    const key = callTranscriptKey(where);
    act(() => {
      publishCallTranscriptLine(key, {
        id: "line-1",
        speakerId: "user-1",
        speakerName: "Maya",
        kind: "person",
        text: "Let us review the release notes today.",
        timestamp: 1000,
      });
    });

    expect(screen.getByText("Let us review the release notes today.")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Summon agent/i }));
    expect(screen.getByText("Joined the call transcript (text only).")).toBeTruthy();
    expect(screen.getByText("Agent")).toBeTruthy();
  });
});
