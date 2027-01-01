import { useEffect, useState } from "react";
import { SettingsSection } from "@misty-ui/desktop";
import { OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import { McpServerToolsPanel } from "@features/agents/engine-config/mcp";
import type { McpToolsListResult } from "@features/agents/engine-config/mcp";
import { useMcpInventory } from "@features/agents/engine-config/mcpInventory";
import { errorText } from "@shared/lib/format";
import type { UnifiedExtensionItem } from "./extensionItems";

/** The tools an MCP server on this computer offers, each of which can be turned off. */
export function ExtensionToolsSection({ item }: { item: UnifiedExtensionItem }) {
  const [mcpToolsResult, setMcpToolsResult] = useState<McpToolsListResult | null>(null);
  const [probingMcpTools, setProbingMcpTools] = useState(false);
  const [resolvedMcpKey, setResolvedMcpKey] = useState<string | null>(null);
  const { managedServers, disabledToolsByServer, saveServer, probeTools, setToolEnabled } =
    useMcpInventory(null);

  const normalizedItemUrl = item.url?.trim().replace(/\/+$/, "").toLowerCase() ?? "";
  const matchedManagedServer = normalizedItemUrl
    ? managedServers.find(
        (server) => server.url?.trim().replace(/\/+$/, "").toLowerCase() === normalizedItemUrl,
      )
    : undefined;
  const activeMcpServerKey =
    resolvedMcpKey ??
    (item.id.startsWith("local-mcp:")
      ? item.id.slice("local-mcp:".length)
      : (matchedManagedServer?.entryId ?? null));
  const activeMcpDisabledTools = activeMcpServerKey
    ? (disabledToolsByServer[activeMcpServerKey] ?? [])
    : [];

  useEffect(() => {
    setMcpToolsResult(null);
    setProbingMcpTools(false);
    setResolvedMcpKey(null);
  }, [item.id]);

  const ensureMcpServerKey = async (): Promise<string | null> => {
    if (activeMcpServerKey) return activeMcpServerKey;
    if (!item.connected || !item.url) return null;
    const baseName =
      item.name
        .trim()
        .replace(/[^a-zA-Z0-9_-]/g, "-")
        .replace(/^-+/, "")
        .slice(0, 60) || "mcp-app";
    const safeName = baseName.toLowerCase() === "misty" ? "misty-app" : baseName;
    const saved = await saveServer({
      name: safeName,
      transport: "http",
      url: item.url,
      args: [],
      env: [],
      headers: [],
      authMode: "oauth",
      engines: item.enabledEngines.length ? [...item.enabledEngines] : [...OFFERED_ENGINES],
      enabled: true,
    });
    if (!saved) return null;
    setResolvedMcpKey(saved.entryId);
    return saved.entryId;
  };

  const handleProbeMcpTools = async () => {
    setProbingMcpTools(true);
    try {
      const key = await ensureMcpServerKey();
      if (!key) {
        setMcpToolsResult({
          status: "failed",
          message: "Could not locate a probeable MCP server entry for this connection.",
          serverName: item.name,
          protocolVersion: null,
          instructions: null,
          tools: [],
          toolCount: 0,
          elapsedMs: 0,
          supportsOauth: Boolean(item.url?.startsWith("https://")),
        });
        return;
      }
      const result = await probeTools(key);
      setMcpToolsResult(result);
    } catch (cause) {
      setMcpToolsResult({
        status: "failed",
        message: errorText(cause),
        serverName: item.name,
        protocolVersion: null,
        instructions: null,
        tools: [],
        toolCount: 0,
        elapsedMs: 0,
        supportsOauth: Boolean(item.url?.startsWith("https://")),
      });
    } finally {
      setProbingMcpTools(false);
    }
  };

  return (
    <SettingsSection
      title="Tools"
      description="Inspect advertised tools and disable individual tools for this server."
    >
      <div className="pt-2">
        <McpServerToolsPanel
          serverKey={activeMcpServerKey ?? item.id}
          serverName={matchedManagedServer?.name ?? item.name}
          remoteUrl={item.url ?? null}
          result={mcpToolsResult}
          probing={probingMcpTools}
          disabledTools={activeMcpDisabledTools}
          onProbe={() => void handleProbeMcpTools()}
          onSetToolsEnabled={async (toolNames, enabled) => {
            const key = await ensureMcpServerKey();
            if (!key) return;
            await setToolEnabled({
              serverKey: key,
              serverName: matchedManagedServer?.name ?? item.name,
              toolNames,
              enabled,
            });
          }}
        />
      </div>
    </SettingsSection>
  );
}
