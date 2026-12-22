import { beforeEach, describe, expect, it } from "vitest";
import { useSessionRegistry } from "@/features/sessions";
import {
  confirmAndQueueTaskDispatch,
  getLastCheckouts,
  sanitizeSharedProgressSummary,
} from "./task_dispatch";

describe("task_dispatch", () => {
  beforeEach(() => {
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
  });

  it("strips local paths and caps length in shared progress summaries", () => {
    const clean = sanitizeSharedProgressSummary(
      "Working in /Users/alice/private/repo/auth.rs and C:\\Users\\alice\\secret.env\nStep 1 complete",
    );
    expect(clean).not.toContain("/Users/alice");
    expect(clean).not.toContain("C:\\Users");
    expect(clean).toContain("[local-path]");
    expect(sanitizeSharedProgressSummary("x".repeat(400)).length).toBeLessThanOrEqual(280);
  });

  it("preserves human assignee on Run in Work, remembers checkout, and allows concurrent agents on one task", async () => {
    const first = await confirmAndQueueTaskDispatch({
      scope: "test-scope",
      account: "acc_1",
      spaceId: "sp_1",
      taskId: "task_42",
      taskKey: "MISTY-42",
      workspaceName: "misty",
      agentDisplayName: "Claude",
      provider: "claude",
      confirmed: {
        mode: "run_in_work",
        sessionTarget: "new",
        agentId: "agt_1",
        workspaceId: "local-1",
        checkoutId: "feat-auth",
        createNewWorktree: false,
        deviceId: "local",
        completionPolicy: "human_review",
      },
    });

    expect(first.preservesHumanAssignee).toBe(true);
    expect(first.sharedPayload.status).toBe("queued");
    expect(first.sharedPayload.completion_policy).toBe("human_review");
    expect(getLastCheckouts("test-scope")["local-1"]).toBe("feat-auth");

    // Second concurrent agent on the same task & same checkout
    const second = await confirmAndQueueTaskDispatch({
      scope: "test-scope",
      account: "acc_1",
      spaceId: "sp_1",
      taskId: "task_42",
      taskKey: "MISTY-42",
      workspaceName: "misty",
      agentDisplayName: "Codex",
      provider: "codex",
      confirmed: {
        mode: "assign_agent",
        sessionTarget: "new",
        agentId: "agt_2",
        workspaceId: "local-1",
        checkoutId: "feat-auth",
        createNewWorktree: false,
        deviceId: "device:studio",
        completionPolicy: "human_review",
      },
    });

    expect(second.preservesHumanAssignee).toBe(false);
    expect(second.sessionId).not.toBe(first.sessionId);
    const sessions = useSessionRegistry.getState().listAgentSessions();
    expect(sessions.filter((s) => s.linkedTaskId === "task_42")).toHaveLength(2);
  });
});
