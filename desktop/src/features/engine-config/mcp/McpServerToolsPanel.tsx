import { useState } from "react";
import { LogIn, RefreshCw } from "lucide-react";
import {
  Badge,
  Button,
  PaneLoading,
  SettingsRow,
  SettingsSection,
  Surface,
  Switch,
  Text,
  notify,
} from "@misty-ui/desktop";
import { directAppsAPI } from "@/api/directApps";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { errorMessageOf } from "./errorMessage";
import type { McpToolsListResult } from "./types";

export interface McpServerToolsPanelProps {
  serverKey: string;
  serverName: string;
  engine?: string;
  remoteUrl?: string | null;
  result: McpToolsListResult | null;
  probing: boolean;
  disabledTools: readonly string[];
  onProbe: () => void;
  onSetToolsEnabled: (toolNames: string[], enabled: boolean) => Promise<void>;
}

export function McpServerToolsPanel({
  serverName,
  remoteUrl,
  result,
  probing,
  disabledTools,
  onProbe,
  onSetToolsEnabled,
}: McpServerToolsPanelProps) {
  const [busyTool, setBusyTool] = useState<string | null>(null);
  const [signingIn, setSigningIn] = useState(false);

  const disabledSet = new Set(disabledTools);

  const handleToggle = async (toolName: string, nextEnabled: boolean) => {
    setBusyTool(toolName);
    try {
      await onSetToolsEnabled([toolName], nextEnabled);
    } catch (cause) {
      notify({
        tone: "error",
        message: errorMessageOf(cause, `Couldn't update ${toolName}.`),
      });
    } finally {
      setBusyTool(null);
    }
  };

  const handleBulkToggle = async (nextEnabled: boolean) => {
    if (!result?.tools.length) return;
    setBusyTool("__bulk__");
    try {
      await onSetToolsEnabled(
        result.tools.map((tool) => tool.name),
        nextEnabled,
      );
    } catch (cause) {
      notify({
        tone: "error",
        message: errorMessageOf(cause, "Couldn't update tool switches."),
      });
    } finally {
      setBusyTool(null);
    }
  };

  const handleSignIn = async () => {
    if (!remoteUrl || !remoteUrl.startsWith("https://")) return;
    setSigningIn(true);
    try {
      const started = await directAppsAPI.connect(remoteUrl, serverName);
      await openExternalLink(started.url);
      notify({ message: `Opened sign-in for ${serverName} in your browser.` });
    } catch (cause) {
      notify({
        tone: "error",
        message: errorMessageOf(cause, `Couldn't start sign-in for ${serverName}.`),
      });
    } finally {
      setSigningIn(false);
    }
  };

  if (probing && !result) {
    return (
      <div className="px-3 pb-3">
        <PaneLoading inline label={`Checking ${serverName}`} />
      </div>
    );
  }

  if (!result) {
    return (
      <div className="flex items-center justify-between gap-2 px-3 pb-3">
        <Text size="meta" tone="muted" wrap>
          Run a connection check to inspect health and configure individual tools.
        </Text>
        <Button size="sm" variant="secondary" icon={RefreshCw} onClick={onProbe}>
          Check server
        </Button>
      </div>
    );
  }

  const allToolNames = result.tools.map((t) => t.name);
  const enabledCount = allToolNames.filter((name) => !disabledSet.has(name)).length;
  const canSignIn =
    result.status === "needs_auth" &&
    result.supportsOauth &&
    Boolean(remoteUrl?.startsWith("https://"));

  return (
    <div className="grid gap-3 px-3 pb-3">
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          {result.status === "connected" ? (
            <Badge tone="green">Connected</Badge>
          ) : result.status === "needs_auth" ? (
            <Badge tone="amber">Needs sign-in</Badge>
          ) : (
            <Badge tone="red">Error</Badge>
          )}
          {result.status === "connected" ? (
            <Text size="meta" tone="muted">
              {`${enabledCount} of ${result.toolCount} ${result.toolCount === 1 ? "tool" : "tools"} enabled`}
            </Text>
          ) : null}
          {result.protocolVersion ? (
            <Text size="caption" tone="muted">
              {`MCP ${result.protocolVersion}`}
            </Text>
          ) : null}
          <Text size="caption" tone="muted">
            {`${result.elapsedMs} ms`}
          </Text>
        </div>
        <div className="flex items-center gap-1.5">
          {canSignIn ? (
            <Button
              size="sm"
              variant="primary"
              icon={LogIn}
              disabled={signingIn}
              onClick={() => void handleSignIn()}
            >
              Sign in
            </Button>
          ) : null}
          {result.status === "connected" && result.tools.length > 1 ? (
            <>
              <Button
                size="sm"
                variant="quiet"
                disabled={busyTool !== null || enabledCount === result.tools.length}
                onClick={() => void handleBulkToggle(true)}
              >
                Enable all
              </Button>
              <Button
                size="sm"
                variant="quiet"
                disabled={busyTool !== null || enabledCount === 0}
                onClick={() => void handleBulkToggle(false)}
              >
                Disable all
              </Button>
            </>
          ) : null}
          <Button size="sm" variant="quiet" icon={RefreshCw} disabled={probing} onClick={onProbe}>
            Refresh
          </Button>
        </div>
      </div>

      {result.message ? (
        <Text
          size="meta"
          tone={result.status === "failed" ? "danger" : "muted"}
          role={result.status === "failed" ? "alert" : undefined}
          wrap
        >
          {result.status === "needs_auth"
            ? `${result.message} Sign in to discover tools for this server.`
            : result.message}
        </Text>
      ) : null}

      {result.instructions ? (
        <Surface tone="faint" edge="hairline" radius="md" className="px-3 py-2">
          <Text size="caption" tone="muted" as="p" wrap>
            {result.instructions}
          </Text>
        </Surface>
      ) : null}

      {result.status === "connected" && result.tools.length === 0 ? (
        <Text size="meta" tone="muted">
          This server connected without advertising any tools.
        </Text>
      ) : null}

      {result.status === "connected" && result.tools.length > 0 ? (
        <SettingsSection title={`Tools (${result.tools.length})`}>
          {result.tools.map((tool) => {
            const isEnabled = !disabledSet.has(tool.name);
            return (
              <SettingsRow
                key={tool.name}
                label={tool.title ? `${tool.title} (${tool.name})` : tool.name}
                description={tool.description ?? undefined}
                compact
              >
                <div className="flex items-center gap-2">
                  {tool.hasUi ? <Badge tone="violet">Interactive app</Badge> : null}
                  {tool.readOnly ? <Badge tone="blue">Read-only</Badge> : null}
                  {tool.destructive ? <Badge tone="amber">Destructive</Badge> : null}
                  <Switch
                    aria-label={`Enable tool ${tool.name}`}
                    checked={isEnabled}
                    disabled={busyTool !== null}
                    onCheckedChange={(checked) => void handleToggle(tool.name, checked)}
                  />
                </div>
              </SettingsRow>
            );
          })}
        </SettingsSection>
      ) : null}
    </div>
  );
}
