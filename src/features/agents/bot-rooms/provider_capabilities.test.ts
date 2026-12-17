import { describe, expect, it, vi } from "vitest";
import type { AgentProfile } from "@/shared/schemas";
import type { EngineInfo } from "@/features/agents/engines/engines_api";
import type { Room } from "./room_records";
import {
  BOT_ROOM_ENGINES,
  botRoomEngineLabel,
  describeProviderSupport,
  isBotRoomEngine,
  recoverInterruptedRoomReplies,
} from "./provider_capabilities";
import { ownRoomBot } from "./room_runs";

vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => "me",
}));

function makeBot(engine: string): AgentProfile {
  return {
    id: `bot-${engine}`,
    owner_user_id: "me",
    space_id: "space-1",
    name: `Bot ${engine}`,
    engine,
    enabled: true,
    system_managed: false,
    revision: "rev-1",
    role: "assistant",
    instructions: "",
  } as unknown as AgentProfile;
}

describe("provider_capabilities", () => {
  it("accepts all five offered engines in bot rooms and rejects unknown engines", () => {
    const owner = { account: "me", profile: "desktop", spaceId: "space-1", generation: 1 };
    for (const engine of BOT_ROOM_ENGINES) {
      expect(isBotRoomEngine(engine)).toBe(true);
      expect(ownRoomBot(owner, makeBot(engine))).toBe(true);
      expect(botRoomEngineLabel(engine).length).toBeGreaterThan(0);
    }
    expect(isBotRoomEngine("unknown-cli")).toBe(false);
    expect(ownRoomBot(owner, makeBot("unknown-cli"))).toBe(false);
  });

  it("describes live MCP, worker worktree, and private scratch support accurately", () => {
    const gemini: EngineInfo = {
      id: "gemini",
      name: "Gemini CLI",
      installed: true,
      version: "0.68.0",
      supportsMcp: true,
      supportsWorkerWorktrees: true,
      supportsPrivateScratch: true,
      supportsPrivateAttachments: false,
    };
    expect(describeProviderSupport(gemini)).toEqual({
      id: "gemini",
      name: "Gemini CLI",
      installed: true,
      liveMcpInspection: true,
      isolatedWorkerCheckout: true,
      privateBotRoom: true,
      privateAttachments: false,
    });

    expect(describeProviderSupport({ ...gemini, installed: false })).toMatchObject({
      installed: false,
      liveMcpInspection: false,
      isolatedWorkerCheckout: false,
      privateBotRoom: false,
    });
  });

  it("recovers an interrupted engine without disturbing a surviving engine reply", () => {
    const room: Room = {
      id: "11111111-1111-4111-8111-111111111111",
      revision: "22222222-2222-4222-8222-222222222222",
      savedAt: 100,
      name: "Multi-engine room",
      botIds: ["bot-claude", "bot-gemini"],
      mode: "everyone",
      turns: [
        {
          id: "33333333-3333-4333-8333-333333333333",
          prompt: "Compare plans",
          replies: [
            {
              id: "bot-claude",
              name: "Ada",
              engine: "claude",
              phase: "completed",
              text: "Claude finished cleanly.",
            },
            {
              id: "bot-gemini",
              name: "Gem",
              engine: "gemini",
              phase: "running",
              text: "Partial stream",
            },
          ],
        },
      ],
    };

    const recovered = recoverInterruptedRoomReplies(room, "Engine crashed.");
    expect(recovered.recoveredCount).toBe(1);
    expect(recovered.recoveredEngines).toEqual(["gemini"]);
    expect(recovered.room.revision).toBe(room.revision);
    expect(recovered.room.turns[0].replies[0]).toEqual(room.turns[0].replies[0]);
    expect(recovered.room.turns[0].replies[1]).toEqual({
      id: "bot-gemini",
      name: "Gem",
      engine: "gemini",
      phase: "failed",
      text: "Partial stream\n\nEngine crashed.",
    });
  });

  it("recovers two simultaneously crashed engines independently and leaves clean rooms untouched", () => {
    const clean: Room = {
      id: "11111111-1111-4111-8111-111111111111",
      revision: "22222222-2222-4222-8222-222222222222",
      savedAt: 100,
      name: "Clean",
      botIds: ["bot-grok", "bot-agy"],
      mode: "everyone",
      turns: [
        {
          id: "33333333-3333-4333-8333-333333333333",
          prompt: "Hi",
          replies: [
            { id: "bot-grok", name: "Grok", engine: "grok", phase: "completed", text: "Done" },
            { id: "bot-agy", name: "Agy", engine: "agy", phase: "stopped", text: "" },
          ],
        },
      ],
    };
    const unchanged = recoverInterruptedRoomReplies(clean);
    expect(unchanged.recoveredCount).toBe(0);
    expect(unchanged.room).toBe(clean);

    const bothCrashed: Room = {
      ...clean,
      turns: [
        {
          ...clean.turns[0],
          replies: [
            { id: "bot-grok", name: "Grok", engine: "grok", phase: "preparing", text: "" },
            { id: "bot-agy", name: "Agy", engine: "agy", phase: "running", text: "" },
          ],
        },
      ],
    };
    const res = recoverInterruptedRoomReplies(bothCrashed);
    expect(res.recoveredCount).toBe(2);
    expect(res.recoveredEngines).toEqual(["grok", "agy"]);
    expect(res.room.turns[0].replies.every((r) => r.phase === "failed")).toBe(true);
  });
});
