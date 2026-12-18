import { useState } from "react";
import { isMobileApp } from "@/shared/platform/mobile";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { SwitchControl } from "@/features/settings/SettingsControls";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { Button, ErrorState, PaneLoading, useNotice } from "@misty/ui";
import { mcpAPI } from "./api";
import { readonlyReasonText } from "./copy";
import type { McpConfigEntry } from "./types";
import { useMcpInventory } from "./use_mcp_inventory";
import { McpSecretDialog } from "./McpSecretDialog";
import {
  setOnePasswordAccount,
  useOnePasswordAccount,
} from "@/features/engine-config/onepassword_account";
import { engineLabel } from "./secret_reference";

function shortTarget(entry: McpConfigEntry): string | null {
  if (entry.url) {
    try {
      return new URL(entry.url).hostname;
    } catch {
      return entry.transport;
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
  const [secret, setSecret] = useState(false);
  const native = hasTauriInternals();
  const { inventory, loading, error, reload, setEnabled, pendingId } = useMcpInventory(null);
  const errorMessage = error ? "Check your CLI configuration and try again." : "";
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

  const savedOnePasswordAccount = useOnePasswordAccount("default");
  const entries = (inventory?.engines ?? []).flatMap((engine) => engine.config.entries);
  return (
    <>
      {!isMobileApp() && (
        <>
          <Row
            label="1Password references"
            description={
              savedOnePasswordAccount
                ? `Saved 1Password account: ${savedOnePasswordAccount}`
                : "Check a vault reference or use one with a new local MCP server."
            }
          >
            {savedOnePasswordAccount && (
              <Button
                variant="quiet"
                size="sm"
                onClick={() => setOnePasswordAccount("default", null)}
              >
                Clear saved account
              </Button>
            )}
            <Button variant="quiet" onClick={() => setSecret(true)}>
              Set up 1Password
            </Button>
          </Row>
          {secret && (
            <McpSecretDialog
              inventory={inventory}
              scope="default"
              onClose={() => setSecret(false)}
              onAdded={() => {
                setSecret(false);
                void reload().catch(() => undefined);
              }}
            />
          )}
        </>
      )}
      {!entries.length && (
        <Row
          label="No MCP servers configured"
          description="Servers added in your engine's config file also appear here."
        >
          {null}
        </Row>
      )}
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
