import { describe, expect, it } from "vitest";
import type { ResourceSession } from "@misty/ui";
import type { AgentSession, BotRecord, UnifiedSessionStatus } from "@/features/sessions";
import { buildActivityGroups } from "./activity_sessions";

describe("buildActivityGroups (Work sidebar Activity)", () => {
  const catalog = {
    items: [
      { id: "ws-1", name: "misty-org", archived: false },
      { id: "ws-archived", name: "old-repo", archived: true },
    ],
  };

  it("reads live structured sessions from SessionRegistry, excludes plain shells, and deduplicates sessions", () => {
    const ptyAgentId = "mode-terminal-agent-11111111-1111-4111-8111-111111111111";
    const plainShellId = "mode-terminal-shell-22222222-2222-4222-8222-222222222222";
    const scratchShellId = "scratch-terminal-33333333";

    const sessionsById: Record<string, AgentSession> = {
      sess_struct_1: {
        sessionId: "sess_struct_1",
        account: "usr_alex",
        workspaceId: "ws-1",
        workspaceName: "misty-org",
        checkoutId: "main",
        activeDeviceId: "local",
        ownerLeaseEpoch: 1,
        agentName: "Claude Code",
        provider: "claude",
        model: "claude-sonnet",
        status: "needs_you",
        statusDetail: "Approve read_file",
        archived: false,
        createdAt: 100,
        lastActivityAt: 200,
        bindings: [
          {
            bindingId: ptyAgentId,
            sessionId: "sess_struct_1",
            deviceId: "local",
            kind: "terminal_pty",
            ptyId: ptyAgentId,
            alive: true,
            updatedAt: 200,
          },
        ],
      },
      sess_struct_only: {
        sessionId: "sess_struct_only",
        account: "usr_alex",
        workspaceId: "ws-1",
        workspaceName: "misty-org",
        checkoutId: "main",
        activeDeviceId: "local",
        ownerLeaseEpoch: 1,
        agentName: "Codex",
        provider: "codex",
        model: "gpt-5",
        status: "working",
        statusDetail: "Running tests",
        archived: false,
        createdAt: 100,
        lastActivityAt: 300,
        bindings: [],
      },
      sess_archived_ws: {
        sessionId: "sess_archived_ws",
        account: "usr_alex",
        workspaceId: "ws-archived",
        workspaceName: "old-repo",
        checkoutId: "main",
        activeDeviceId: "local",
        ownerLeaseEpoch: 1,
        agentName: "Old Agent",
        provider: "claude",
        model: "",
        status: "idle",
        statusDetail: "",
        archived: false,
        createdAt: 50,
        lastActivityAt: 50,
        bindings: [],
      },
    };

    const cards = new Map<string, { sessions: ResourceSession[] }>([
      [
        "ws-1",
        {
          sessions: [
            // Same session as sess_struct_1 (must be deduplicated, and keep needs_you from registry!)
            {
              id: ptyAgentId,
              agent: "claude",
              label: "Claude Code",
              state: "idle",
              workspace: "ws-1",
              folder: "/repo",
              binding: "bound",
            } as ResourceSession,
            // Plain shell terminals (must be strictly excluded!)
            {
              id: plainShellId,
              agent: "",
              label: "zsh",
              state: "idle",
              workspace: "ws-1",
              folder: "/repo",
              binding: "bound",
            } as ResourceSession,
            {
              id: scratchShellId,
              agent: "",
              label: "bash",
              state: "working",
              workspace: "ws-1",
              folder: "/repo",
              binding: "bound",
            } as ResourceSession,
          ],
        },
      ],
    ]);

    const bots: BotRecord[] = [
      {
        botId: "bot_1",
        sessionId: "sess_bot_1",
        account: "usr_alex",
        name: "Release Bot",
        provider: "claude",
        deviceId: "mac-studio",
        deviceName: "Mac Studio",
        avatar: "cloud",
        archived: false,
        createdAt: 100,
        updatedAt: 150,
      } as BotRecord,
      {
        botId: "bot_2",
        sessionId: "sess_bot_2",
        account: "usr_alex",
        name: "Researcher",
        provider: "claude",
        deviceId: "mac-studio",
        deviceName: "Mac Studio",
        avatar: "pill",
        archived: false,
        createdAt: 100,
        updatedAt: 160,
      } as BotRecord,
    ];

    // Stale PTY-mirrored session with no live card must be excluded from Activity.
    sessionsById.sess_pty_dead = {
      sessionId: "sess_pty_dead",
      account: "usr_alex",
      workspaceId: "ws-1",
      workspaceName: "misty-org",
      checkoutId: "main",
      activeDeviceId: "local",
      ownerLeaseEpoch: 1,
      agentName: "Codex",
      provider: "codex",
      model: "gpt-5",
      status: "idle",
      statusDetail: "",
      archived: false,
      createdAt: 10,
      lastActivityAt: 20,
      bindings: [
        {
          bindingId: "mode-terminal-agent-dead",
          sessionId: "sess_pty_dead",
          deviceId: "local",
          kind: "terminal_pty",
          ptyId: "mode-terminal-agent-dead",
          alive: true,
          updatedAt: 20,
        },
      ],
    };

    const botStatuses = new Map<string, UnifiedSessionStatus>([
      ["sess_bot_1", "idle"],
      ["sess_bot_2", "working"],
    ]);

    const { groups, count, workspaceCounts } = buildActivityGroups({
      catalog,
      cards,
      sessionsById,
      bots,
      botStatuses,
    });

    // Exactly 3 sessions: Claude Code (Needs you), Codex + Researcher (Working).
    // Idle Bots stay in the Bots section and dead sess_pty_* mirrors are excluded.
    expect(count).toBe(3);
    expect([...workspaceCounts]).toEqual([["ws-1", 2]]);
    expect(groups["Needs you"]?.map((r) => r.session.id)).toEqual([ptyAgentId]);
    expect(groups["Working"]?.map((r) => r.session.id)).toEqual(["sess_struct_only", "sess_bot_2"]);
    expect(groups["Working"]?.[1]?.avatar).toBe("pill");
    expect(groups["Idle"]).toEqual([]);

    // Plain shells, archived workspaces, and stale PTY mirrors must never appear in any bucket
    const allIds = Object.values(groups)
      .flat()
      .map((r) => r.session.id);
    expect(allIds).not.toContain(plainShellId);
    expect(allIds).not.toContain(scratchShellId);
    expect(allIds).not.toContain("sess_archived_ws");
    expect(allIds).not.toContain("sess_bot_1");
    expect(allIds).not.toContain("mode-terminal-agent-dead");
  });
});
