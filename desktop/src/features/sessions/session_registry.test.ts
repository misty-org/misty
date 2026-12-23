import { beforeEach, describe, expect, it } from "vitest";
import { classifySessionStatus, isAgentRuntimeSession, useSessionRegistry } from "./index";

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

  it("excludes ordinary shell terminals while adopting local, SSH, and paired agent sessions without duplicates", () => {
    const reg = useSessionRegistry.getState();
    reg.reconcileLiveTerminals("local-1", "misty", "main", [
      { id: "mode-terminal-shell-1", agent: null, state: "idle", title: "zsh" },
      { id: "mode-terminal-agent-1", agent: "Claude", state: "working", title: "Refactoring" },
      {
        id: "bridge-agent-2",
        agent: "Codex",
        state: "blocked",
        title: "Approve edit",
        deviceId: "ssh:studio",
        deviceName: "Mac Studio",
      },
      {
        id: "paired:dev2:agent-3:/work/misty",
        agent: "Gemini",
        state: "idle",
        deviceId: "device:dev2",
        deviceName: "Mac Mini",
      },
    ]);

    // Re-running reconciliation must NOT duplicate sessions
    reg.reconcileLiveTerminals("local-1", "misty", "main", [
      { id: "mode-terminal-agent-1", agent: "Claude", state: "idle", title: "Done" },
    ]);

    const list = useSessionRegistry.getState().listAgentSessions();
    expect(list).toHaveLength(3);
    expect(list.some((s) => s.bindings.some((b) => b.ptyId === "mode-terminal-shell-1"))).toBe(
      false,
    );
    expect(isAgentRuntimeSession({ id: "mode-terminal-shell-1", agent: null })).toBe(false);

    const claude = useSessionRegistry.getState().findByRuntimeId("mode-terminal-agent-1");
    expect(claude?.status).toBe("idle");

    const codex = useSessionRegistry.getState().findByRuntimeId("bridge-agent-2");
    expect(codex?.status).toBe("needs_you");
    expect(codex?.activeDeviceId).toBe("ssh:studio");
    expect(codex?.bindings[0]?.kind).toBe("terminal_pty");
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
