import { DesktopSettingsRow as Row } from "@/features/settings";
import { SwitchControl } from "@/features/settings/SettingsControls";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { Button, ErrorState, PaneLoading, useNotice } from "@misty/ui";
import { mcpAPI } from "./api";
import { readonlyReasonText } from "./copy";
import type { McpConfigEntry, McpEngineId } from "./types";
import { useMcpInventory } from "./use_mcp_inventory";

const engineLabel: Record<McpEngineId, string> = {
  claude: "Claude Code",
  codex: "Codex",
  grok: "Grok",
  agy: "Antigravity",
};

function shortTarget(entry: McpConfigEntry): string | null {
  if (entry.url) {
    try {
      return new URL(entry.url).hostname;
    } catch {
      return entry.url;
    }
  }
  if (entry.command) {
    return entry.command.split(/[\\/]/).filter(Boolean).pop() ?? entry.command;
  }
  return entry.transport;
}

function entrySummary(entry: McpConfigEntry): string {
  const parts = [engineLabel[entry.engine]];
  const target = shortTarget(entry);
  if (target) parts.push(target);
  if (!entry.writable) {
    const reason = readonlyReasonText(entry);
    if (reason) parts.push(reason);
  }
  return parts.join(", ");
}

export function McpServersSection() {
  const native = hasTauriInternals();
  const { inventory, loading, error, reload, setEnabled, pendingId } = useMcpInventory(null);
  const errorMessage = error ? (typeof error === "string" ? error : error.message) : "";
  useNotice(Boolean(errorMessage && inventory), { message: errorMessage, tone: "error" });

  if (!native) return null;
  if (loading && !inventory) return <PaneLoading label="MCP servers" inline />;
  if (errorMessage && !inventory) {
    return (
      <ErrorState
        inline
        title="MCP servers couldn't load"
        line={errorMessage}
        action={{ label: "Try again", variant: "secondary", onClick: () => void reload() }}
      />
    );
  }

  const entries = (inventory?.engines ?? []).flatMap((engine) => engine.config.entries);
  if (!entries.length) {
    return (
      <Row
        label="No MCP servers configured"
        description="Add servers in your engine's config file and they will appear here."
      >
        {null}
      </Row>
    );
  }

  return (
    <>
      {entries.map((entry) => (
        <Row key={entry.id} label={entry.name} description={entrySummary(entry)}>
          <Button
            variant="quiet"
            size="sm"
            onClick={() => void mcpAPI.reveal(entry.path, null).catch(() => undefined)}
          >
            Reveal
          </Button>
          <SwitchControl
            checked={entry.enabled}
            disabled={!entry.writable || pendingId === entry.id}
            onChange={(enabled) => void setEnabled(entry, enabled).catch(() => undefined)}
          />
        </Row>
      ))}
    </>
  );
}
