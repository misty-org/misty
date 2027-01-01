import type { Room } from "./room.js";
import type { AvatarTone, Identity } from "./types.js";

const TONE_COLORS: Record<AvatarTone, string> = {
  red: "#eab7ab",
  orange: "#f0c38e",
  yellow: "#f0d58c",
  green: "#c5cf8e",
  blue: "#a0c4d4",
  purple: "#d3b3c9",
  gray: "#d5c9b8",
};

export const TONE_INK = "#3c3836";

interface Peer extends Identity {
  clientId: number;
  color: string;
  colorLight: string;
  state: Record<string, unknown>;
}

export function colorsOf(tone: AvatarTone | null): { color: string; colorLight: string } {
  const color = TONE_COLORS[tone ?? "gray"];
  return { color, colorLight: `${color}55` };
}

export function peersOf(room: Room): Peer[] {
  const peers: Peer[] = [];
  for (const [clientId, raw] of room.awareness.getStates()) {
    if (clientId === room.doc.clientID) continue;
    const who = room.identity(clientId);
    if (!who) continue;
    peers.push({
      clientId,
      ...who,
      ...colorsOf(who.tone),
      state: (raw ?? {}) as Record<string, unknown>,
    });
  }
  return peers;
}
