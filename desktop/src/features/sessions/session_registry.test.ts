import { beforeEach, describe, expect, it } from "vitest";
import { classifySessionStatus, runsAgent, useSessionRegistry } from "./index";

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

  it("holds chats only, and shows what the terminal behind an older one is doing", () => {
    const reg = useSessionRegistry.getState();
    const chat = {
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
    } as const;
    reg.upsertSession({ ...chat, sessionId: "sess_pty_mode-terminal-agent-1" });
    reg.upsertSession({ ...chat, sessionId: "sess_pty_mode-terminal-3" });
    const live = (state: string) =>
      reg.reconcileLiveTerminals([
        { id: "mode-terminal-agent-1", agent: "claude", state },
        // No chat is held with these. The last one is the person's own terminal, whatever was saved.
        { id: "mode-terminal-agent-2", agent: "codex", state },
        { id: "mode-terminal-3", agent: "claude", state },
      ]);
    live("working");
    live("blocked");
    live("blocked");

    expect(useSessionRegistry.getState().listAgentSessions()).toHaveLength(2);
    const older = useSessionRegistry.getState().findByRuntimeId("mode-terminal-agent-1");
    expect(older).toMatchObject({ agentName: "Refactoring", status: "needs_you" });
    expect(older?.bindings.map((b) => b.ptyId)).toEqual(["mode-terminal-agent-1"]);
    expect(useSessionRegistry.getState().findByRuntimeId("mode-terminal-agent-2")).toBeUndefined();
    const own = useSessionRegistry.getState().sessionsById["sess_pty_mode-terminal-3"];
    expect(own).toMatchObject({ status: "idle", bindings: [] });
  });

  it("tells a terminal an agent works in from a shell", () => {
    expect(runsAgent({ agent: "claude" })).toBe(true);
    for (const agent of [null, undefined, "", " "]) expect(runsAgent({ agent })).toBe(false);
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
