import { ENGINE_NAMES } from "@features/agents/engine-config/channels";
import { readonlyReasonText } from "./copy";
import { engineLabel } from "./secretReference";
import type { McpConfigEntry, McpManagedServer } from "./types";

function shortHost(url: string | null, fallback: string | null): string | null {
  if (url) {
    try {
      return new URL(url).hostname;
    } catch {
      return fallback;
    }
  }
  return fallback;
}

function shortCommand(command: string | null, fallback: string | null): string | null {
  if (command) {
    return command.split(/[\\/]/).filter(Boolean).pop() ?? command;
  }
  return fallback;
}

export function cliEntrySummary(entry: McpConfigEntry): string {
  const parts: string[] = [engineLabel[entry.engine] ?? entry.engine];
  const target = entry.url
    ? shortHost(entry.url, entry.transport)
    : shortCommand(entry.command, entry.transport);
  if (target) parts.push(target);
  if (!entry.writable) {
    const reason = readonlyReasonText(entry);
    if (reason) parts.push(reason);
  }
  return parts.join(", ");
}

export function managedServerSummary(server: McpManagedServer): string {
  const engineNames = server.engines.map((id) =>
    id === "misty"
      ? "All agents, with misty mcp"
      : (ENGINE_NAMES[id as keyof typeof ENGINE_NAMES] ?? id),
  );
  const parts: string[] = [];
  if (engineNames.length > 0) parts.push(engineNames.join(", "));
  const target =
    server.transport === "stdio"
      ? shortCommand(server.command, "stdio")
      : shortHost(server.url, server.transport.toUpperCase());
  if (target) parts.push(target);
  if (server.authMode === "oauth") parts.push("OAuth");
  else if (server.authMode === "bearer") parts.push("Bearer token");
  else if (server.authMode === "headers") parts.push("Custom headers");
  return parts.join(", ");
}
