import { OFFICIAL_REMOTE_MCP_DIRECTORY } from "@features/agents/engine-config/mcpDirectory";
import type { ExtensionBinding } from "./githubRepos";

export interface DirectConnectionRef {
  id: string;
  url?: string;
}

const REMOTE_ID_BY_URL = new Map(
  OFFICIAL_REMOTE_MCP_DIRECTORY.map((entry) => [entry.url.replace(/\/+$/, ""), entry.id]),
);

function bindingKeyForConnection(conn: DirectConnectionRef): string {
  const normalizedUrl = conn.url?.replace(/\/+$/, "");
  if (normalizedUrl) {
    const remoteId = REMOTE_ID_BY_URL.get(normalizedUrl);
    if (remoteId) return `remote:${remoteId}`;
  }
  return `direct:${conn.id}`;
}

export function isBindingEnabled(
  binding: ExtensionBinding | undefined,
  engineId: string | undefined,
  botId?: string,
): boolean {
  if (!binding) return true;
  if (engineId && !binding.engines.includes(engineId)) return false;
  if (botId && binding.bots.length > 0 && !binding.bots.includes(botId)) return false;
  return true;
}

/**
 * Computes which connected Direct Remote MCP IDs are enabled for a specific
 * engine (and optional bot). Connections with no saved override default to
 * enabled so existing connected apps keep working out of the box.
 */
export function resolveEnabledConnectionIds(params: {
  connections: readonly DirectConnectionRef[];
  bindings: Record<string, ExtensionBinding>;
  engineId?: string;
  botId?: string;
}): string[] {
  const { connections, bindings, engineId, botId } = params;
  return connections
    .filter((conn) => isBindingEnabled(bindings[bindingKeyForConnection(conn)], engineId, botId))
    .map((conn) => conn.id);
}

/**
 * Computes which installed Hub extension IDs (skills / repo MCPs) are enabled
 * for a specific engine (and optional bot).
 */
export function resolveEnabledExtensionIds(params: {
  installedIds: readonly string[];
  bindings: Record<string, ExtensionBinding>;
  engineId?: string;
  botId?: string;
}): string[] {
  const { installedIds, bindings, engineId, botId } = params;
  return installedIds.filter((id) => isBindingEnabled(bindings[id], engineId, botId));
}
