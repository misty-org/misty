import type { EngineInfo } from "@/features/agents/engines/engines_api";
import type { Room } from "./room_records";

export const BOT_ROOM_ENGINES = ["claude", "codex", "gemini", "grok", "agy"] as const;
export type BotRoomEngine = (typeof BOT_ROOM_ENGINES)[number];

export const BOT_ROOM_ENGINE_LABELS: Record<BotRoomEngine, string> = {
  claude: "Claude Code",
  codex: "Codex",
  gemini: "Gemini CLI",
  grok: "Grok CLI",
  agy: "Antigravity",
};

export function isBotRoomEngine(engine: string | undefined): engine is BotRoomEngine {
  return typeof engine === "string" && (BOT_ROOM_ENGINES as readonly string[]).includes(engine);
}

export function botRoomEngineLabel(engine: string | undefined): string {
  return isBotRoomEngine(engine) ? BOT_ROOM_ENGINE_LABELS[engine] : (engine ?? "");
}

export interface ProviderSupportRow {
  id: string;
  name: string;
  installed: boolean;
  liveMcpInspection: boolean;
  isolatedWorkerCheckout: boolean;
  privateBotRoom: boolean;
  privateAttachments: boolean;
}

export function describeProviderSupport(engine: EngineInfo): ProviderSupportRow {
  return {
    id: engine.id,
    name: engine.name || botRoomEngineLabel(engine.id),
    installed: Boolean(engine.installed),
    liveMcpInspection: Boolean(engine.installed && engine.supportsMcp),
    isolatedWorkerCheckout: Boolean(engine.installed && engine.supportsWorkerWorktrees),
    privateBotRoom: Boolean(engine.installed && engine.supportsPrivateScratch),
    privateAttachments: Boolean(engine.installed && engine.supportsPrivateAttachments),
  };
}

export interface RoomCrashRecovery {
  room: Room;
  recoveredCount: number;
  recoveredEngines: BotRoomEngine[];
}

const defaultRecoveryReason = "Interrupted when the engine exited. Retry to continue.";

/**
 * Recovers any in-flight replies left in "preparing" or "running" after an
 * engine process crash or restart, without disturbing completed or stopped
 * replies from surviving engines in the same room.
 */
export function recoverInterruptedRoomReplies(
  room: Room,
  reason = defaultRecoveryReason,
): RoomCrashRecovery {
  let recoveredCount = 0;
  const recoveredEngines = new Set<BotRoomEngine>();

  const turns = room.turns.map((turn) => {
    let changed = false;
    const replies = turn.replies.map((reply) => {
      if (reply.phase !== "preparing" && reply.phase !== "running") {
        return reply;
      }
      changed = true;
      recoveredCount += 1;
      recoveredEngines.add(reply.engine);
      const existing = reply.text.trim();
      return {
        ...reply,
        phase: "failed" as const,
        text: existing ? `${existing}\n\n${reason}` : reason,
      };
    });
    return changed ? { ...turn, replies } : turn;
  });

  if (recoveredCount === 0) {
    return { room, recoveredCount: 0, recoveredEngines: [] };
  }

  return {
    room: { ...room, turns },
    recoveredCount,
    recoveredEngines: [...recoveredEngines],
  };
}
