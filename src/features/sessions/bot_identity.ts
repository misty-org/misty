export interface BotRecord {
  botId: string;
  account: string;
  name: string;
  avatar?: string | null;
  deviceId: string;
  deviceName: string;
  locationOverride?: string | null;
  provider: string;
  model: string;
  instructions: string;
  sessionId: string;
  archived: boolean;
  createdAt: number;
  updatedAt: number;
}

export function botWorkspaceId(botId: string): string {
  return `bot:${botId}`;
}

export function parseBotWorkspaceId(id?: string | null): string | null {
  if (!id || !id.startsWith("bot:")) return null;
  const botId = id.slice(4).trim();
  return botId.length > 0 ? botId : null;
}

/**
 * Bots must execute on an enrolled dedicated remote computer — never `"local"`.
 */
export function isDedicatedBotHost(deviceId: string | null | undefined): boolean {
  if (typeof deviceId !== "string") return false;
  const trimmed = deviceId.trim();
  return Boolean(trimmed) && trimmed.toLowerCase() !== "local";
}

