import { describe, expect, it } from "vitest";
import {
  buildTranscriptArtifactDraft,
  filterSummonableCallAgents,
  formatAgentTranscriptLine,
} from "./call_transcript_actions";

describe("call_transcript_actions", () => {
  it("restricts call agent summoning strictly to the caller's own enabled agents in this Space", () => {
    const roster = [
      { id: "a1", name: "Scout", enabled: true, space_id: "sp-1", owner_user_id: "alice" },
      { id: "a2", name: "BobBot", enabled: true, space_id: "sp-1", owner_user_id: "bob" },
      { id: "a3", name: "Off", enabled: false, space_id: "sp-1", owner_user_id: "alice" },
      { id: "a4", name: "OtherSpace", enabled: true, space_id: "sp-2", owner_user_id: "alice" },
      {
        id: "a5",
        name: "System",
        enabled: true,
        system_managed: true,
        space_id: "sp-1",
        owner_user_id: "alice",
      },
    ];
    expect(filterSummonableCallAgents(roster, "alice", "sp-1").map((a) => a.id)).toEqual(["a1"]);
    expect(filterSummonableCallAgents(roster, undefined, "sp-1")).toEqual([]);
  });

  it("formats badged agent transcript lines without voice audio and builds task/doc/PR/worktree drafts", () => {
    const agentLine = formatAgentTranscriptLine({
      agentId: "a1",
      agentName: "Scout",
      ownerUserId: "alice",
      ownerName: "alice",
      text: "Drafted migration checklist.",
      timestamp: 1000,
    });
    expect(agentLine.kind).toBe("agent");
    expect(agentLine.speakerName).toBe("Scout, @alice's agent");

    const lines = [
      {
        id: "l1",
        speakerId: "alice",
        speakerName: "Alice",
        kind: "person" as const,
        text: "Let's ship the beta gate today.",
        timestamp: 900,
      },
      agentLine,
    ];

    expect(
      buildTranscriptArtifactDraft("task", { callTitle: "Release Sync", lines }),
    ).toMatchObject({
      kind: "task",
      title: "Follow-up from Release Sync",
    });
    expect(
      buildTranscriptArtifactDraft("doc", { callTitle: "Release Sync", lines }).body,
    ).toContain("# Release Sync Notes");
    expect(buildTranscriptArtifactDraft("pr", { callTitle: "Release Sync", lines })).toMatchObject({
      kind: "pr",
      suggestedBranch: "call/release-sync",
    });
    expect(
      buildTranscriptArtifactDraft("worktree", { callTitle: "Release Sync", lines })
        .suggestedBranch,
    ).toBe("call/release-sync");

    expect(() => buildTranscriptArtifactDraft("task", { callTitle: "Empty", lines: [] })).toThrow(
      /at least one transcript line/i,
    );
  });
});
