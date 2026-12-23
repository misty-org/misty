import { Activity, Bot, FolderOpen, Monitor, RefreshCw, ScrollText, Shield } from "lucide-react";
import { ActivityPanel, ActivityRow, ActivitySection, IconButton, RowTools } from "@misty/ui";
import type { ReactNode } from "react";
import { providerName, providerState } from "@misty/work/bots/provider_status";
import type { BotRecord } from "@/features/sessions";
import { BotMentionsPanel } from "./BotMentionsPanel";
import type { useBotHost } from "./use_bot_host";

/** The Bot's Activity: its computer and sign-in, then the sections passed in, then its mentions. */
export function BotDetails({
  bot,
  host,
  statusLabel,
  onEdit,
  children,
}: {
  bot: BotRecord;
  host: ReturnType<typeof useBotHost>;
  statusLabel: string;
  onEdit(): void;
  children: ReactNode;
}) {
  const { deviceOnline, envSummary, providerStatus } = host;
  const effectiveLocation = bot.locationOverride || envSummary?.root || "Not set";
  const cliStatus = !deviceOnline
    ? "Offline"
    : providerStatus
      ? providerState(providerStatus).label
      : "Not checked";

  return (
    <ActivityPanel label="Bot details">
      <ActivitySection
        title="Bot"
        subject={statusLabel}
        end={
          <RowTools>
            <IconButton
              label="Re-check"
              disabled={host.probing}
              onClick={() => void host.refreshHostState(true)}
            >
              <RefreshCw />
            </IconButton>
          </RowTools>
        }
      >
        <ActivityRow
          icon={Monitor}
          label="Device"
          value={`${bot.deviceName || bot.deviceId} (${deviceOnline ? "online" : "offline"})`}
        />
        {effectiveLocation !== "Not set" ? (
          <ActivityRow icon={FolderOpen} label="Location" value={effectiveLocation} />
        ) : null}
        <ActivityRow
          icon={Shield}
          label="Sandbox"
          value={`${envSummary?.sandboxProfile || "default"}, ${envSummary?.approvalPolicy || "supervised"}`}
        />
        <ActivityRow icon={Bot} label="Provider" value={providerName(bot.provider)} />
        <ActivityRow icon={Activity} label="Status" value={cliStatus} />
        {bot.instructions ? (
          <ActivityRow icon={ScrollText} label="Instructions" onOpen={onEdit} />
        ) : null}
      </ActivitySection>

      {children}

      <BotMentionsPanel botId={bot.botId} />
    </ActivityPanel>
  );
}
