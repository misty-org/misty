export interface BotRecord {
  botId: string;
  account: string;
  name: string;
  avatar?: string | null;
  deviceId: string | null;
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

/** Why a Bot can't work in the folder that was typed, or undefined when it can. */
export const folderProblem = (folder: string) =>
  folder.trim().split(/[\\/]/).includes("..") ? 'The folder must not contain "..".' : undefined;
