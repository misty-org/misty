import { beforeEach, describe, expect, it } from "vitest";
import { classifySessionStatus, useSessionRegistry } from "./index";

describe("SessionRegistry", () => {
  beforeEach(() => {
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
  });

  it("classifies all live states into strictly 3 buckets (needs_you, working, idle — never done)", () => {
    expect(classifySessionStatus("blocked")).toBe("needs_you");
    expect(classifySessionStatus("needs_input")).toBe("needs_you");
    expect(classifySessionStatus("working")).toBe("working");
    expect(classifySessionStatus("queued")).toBe("working");
    expect(classifySessionStatus("idle")).toBe("idle");
    expect(classifySessionStatus("done")).toBe("idle");
    expect(classifySessionStatus("completed")).toBe("idle");
    expect(classifySessionStatus(undefined)).toBe("idle");
  });

  it("finds the chat an older Misty kept a terminal behind", () => {
    useSessionRegistry.getState().upsertSession({
      account: "acc_1",
      workspaceId: "local-1",
      workspaceName: "misty",
      checkoutId: "main",
      activeDeviceId: "local",
      agentName: "Refactoring",
      provider: "claude",
      model: "",
      status: "idle",
      statusDetail: "",
      sessionId: "sess_pty_mode-terminal-agent-1",
    });
    const { findByRuntimeId } = useSessionRegistry.getState();
    expect(findByRuntimeId("mode-terminal-agent-1")).toMatchObject({ agentName: "Refactoring" });
    expect(findByRuntimeId("mode-terminal-agent-2")).toBeUndefined();
  });

  it("preserves logical sessionId and bumps ownerLeaseEpoch when switching devices", () => {
    const reg = useSessionRegistry.getState();
    const created = reg.upsertSession({
      sessionId: "sess_abc",
      account: "acc_1",
      workspaceId: "local-1",
      workspaceName: "misty",
      checkoutId: "feat-env",
      activeDeviceId: "local",
      agentName: "Claude",
      provider: "claude",
      model: "claude-opus-4-6",
      status: "idle",
      statusDetail: "",
    });
    expect(created.ownerLeaseEpoch).toBe(1);

    const ok = reg.switchSessionDevice("sess_abc", "device:studio", "Mac Studio");
    expect(ok).toBe(true);
    const updated = useSessionRegistry.getState().sessionsById["sess_abc"];
    expect(updated?.sessionId).toBe("sess_abc");
    expect(updated?.activeDeviceId).toBe("device:studio");
    expect(updated?.ownerLeaseEpoch).toBe(2);
  });
});
