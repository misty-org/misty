import { beforeEach, describe, expect, it } from "vitest";
import { endMentionRun, startMentionRun, useMentionRuns, workLines } from "./mention_run_store";

const run = (runId: string, agentId: string) => ({
  runId,
  spaceId: "space",
  agentId,
  agentName: agentId === "a1" ? "Scout" : "Quill",
  messageId: "m1",
});

const working = (userId: string, agentId: string) => ({
  userId,
  agentId,
  name: agentId,
  status: { id: agentId, name: agentId, state: "working" as const, doing: "shell" },
});

beforeEach(() => useMentionRuns.setState({ runs: {} }));

describe("the mention runs this computer is running", () => {
  it("are kept while they run and dropped when they end", () => {
    startMentionRun(run("run1", "a1"));
    expect(Object.keys(useMentionRuns.getState().runs)).toEqual(["run1"]);
    endMentionRun("run1");
    expect(useMentionRuns.getState().runs).toEqual({});
  });

  it("join the person's own work line for their agent, never someone else's", () => {
    const lines = workLines([working("me", "a1"), working("ana", "a1")], [run("run1", "a1")], "me");
    expect(lines.map((line) => [line.entry.userId, line.runIds, line.onlyWhenAsked])).toEqual([
      ["me", ["run1"], false],
      ["ana", [], false],
    ]);
  });

  it("get a line of their own, shown only while they ask, when presence hasn't shown the agent", () => {
    const lines = workLines([], [run("run1", "a2"), run("run2", "a2")], "me");
    expect(lines).toHaveLength(1);
    expect(lines[0]).toMatchObject({
      entry: { userId: "me", agentId: "a2", name: "Quill" },
      runIds: ["run1", "run2"],
      onlyWhenAsked: true,
    });
    expect(workLines([], [run("run1", "a2")], "")).toEqual([]);
  });
});
