import { useCallback, useEffect, useMemo, useState } from "react";
import { AlertTriangle, History, RefreshCw } from "lucide-react";
import {
  ActivityPanel,
  ActivitySection,
  Badge,
  BotCard,
  Button,
  ChoiceGroup,
  Disclosure,
  IconButton,
  Progress,
  RowTools,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import type {
  BotCardSpec,
  BotCardVersionRecord,
  BotPermissionMode,
} from "@misty/work/bots/bot_card_types";
import { createBotJobsApi } from "@misty/work/bots/bot_jobs_api";
import type { BotDailyUsage } from "@misty/work/bots/bot_job_types";
import { listCardVersions, restoreCardVersion, saveSignedBot } from "@misty/work/bots/bots_api";
import { DOMAIN_BOT_CARD, botCardSignPayload } from "@misty/work/devices/signed_records";
import { apiRequest } from "@/api/client/request";
import { useSpacesStore, useTeamListResource } from "@/features/spaces";
import { useBotsStore, toSignedBotRecord, type StoredBotRecord } from "@/features/sessions";
import { checkBiometricAvailability, signDeviceRecordWithBiometrics } from "@/native/agent_control";
import { errorText } from "@/shared/lib/format";
import {
  formatDollarsCents,
  formatWorkingTime,
  isBypassRisky,
  isRaisingBotPowers,
  signedBotCardDisplay,
} from "@/desktop/shell/DesktopLayout/workbench/bot_card_draft";
import { BotAuditLogPanel } from "./BotAuditLogPanel";
import { BotAutomationsPanel } from "./BotAutomationsPanel";
import { BotExchangesPanel } from "./BotExchangesPanel";
import { BotGroupChatView } from "./BotGroupChatView";
import { BotMentionsPanel } from "./BotMentionsPanel";
import { BotSitesPanel } from "./BotSitesPanel";
import type { useBotHost } from "./use_bot_host";

type DetailsTab = "card" | "sites" | "automations" | "exchanges" | "audit";

const TAB_OPTIONS = [
  { value: "card" as const, label: "Card" },
  { value: "sites" as const, label: "Sites" },
  { value: "automations" as const, label: "Automations" },
  { value: "exchanges" as const, label: "Exchanges" },
  { value: "audit" as const, label: "Audit" },
];

const MODE_OPTIONS = [
  { value: "ask" as const, label: "Ask" },
  { value: "approved_ahead" as const, label: "Approved ahead" },
  { value: "bypass" as const, label: "Bypass" },
];

export function BotDetails({
  bot,
  host,
  statusLabel,
  onEdit,
}: {
  bot: StoredBotRecord;
  host: ReturnType<typeof useBotHost>;
  statusLabel: string;
  onEdit(): void;
}) {
  const spaces = useSpacesStore((state) => state.spaces);
  const jobsApi = useMemo(() => createBotJobsApi(apiRequest), []);
  const [tab, setTab] = useState<DetailsTab>("card");
  const [versions, setVersions] = useState<BotCardVersionRecord[]>([]);
  const [usage, setUsage] = useState<BotDailyUsage | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);

  const deviceNameOf = useCallback(
    (id: string) => host.trustedDevices.find((d) => d.device_id === id)?.name || id,
    [host.trustedDevices],
  );

  const loadCardMeta = useCallback(async () => {
    const [verRows, usageRows] = await Promise.all([
      listCardVersions(apiRequest, bot.botId).catch(() => []),
      jobsApi.getDailyUsage(bot.botId).catch(() => []),
    ]);
    setVersions(verRows.slice(0, 20));
    setUsage(usageRows[0] ?? null);
  }, [bot.botId, jobsApi]);

  useEffect(() => {
    void loadCardMeta();
  }, [loadCardMeta, bot.card_version]);

  const teams = useTeamListResource(bot.usual_space_id ?? "").data;
  const cardDisplay = useMemo(() => {
    const signed = toSignedBotRecord(bot);
    return signedBotCardDisplay(signed, {
      defaultDeviceName: bot.default_device_id
        ? deviceNameOf(bot.default_device_id)
        : "Choose each time",
      usualSpaceName:
        spaces.find((s) => s.id === bot.usual_space_id)?.name ?? (bot.usual_space_id || "None"),
      teams,
      signerDeviceName: bot.signed_by_device_id
        ? deviceNameOf(bot.signed_by_device_id)
        : "This device",
    });
  }, [bot, deviceNameOf, spaces, teams]);

  const signAndSaveCard = useCallback(
    async (nextCard: BotCardSpec, reason: string) => {
      const raising = isRaisingBotPowers(bot.card, nextCard);
      if (raising) {
        const bio = await checkBiometricAvailability();
        if (!bio.can_raise_bot_powers) {
          throw new Error(
            bio.reason || "Raising Bot powers requires Touch ID or Face ID on a Mac or phone.",
          );
        }
      }
      const nextVersion = (bot.card_version || 1) + 1;
      const signed = await signDeviceRecordWithBiometrics({
        accountId: bot.account || "local",
        domain: DOMAIN_BOT_CARD,
        payloadJson: botCardSignPayload(bot.botId, nextVersion, nextCard),
        version: nextVersion,
        reason,
        requireBiometric: raising,
      });
      const updated = await saveSignedBot(apiRequest, {
        id: bot.botId,
        default_device_id: nextCard.default_device_id,
        usual_space_id: nextCard.usual_space_id,
        name: bot.name,
        avatar: bot.avatar ?? "",
        thread_id: bot.sessionId,
        provider: nextCard.provider,
        model: nextCard.model,
        instructions: nextCard.job || bot.instructions,
        permission_mode: nextCard.permission_mode,
        daily_minutes_limit: nextCard.daily_minutes_limit,
        daily_usd_limit_cents: nextCard.daily_usd_limit_cents,
        card: nextCard,
        card_version: nextVersion,
        card_signature: signed.signature,
        signed_by_device_id: signed.signer_device_id,
        expected_revision: bot.revision,
      });
      useBotsStore.getState().applySignedBot(updated);
      await loadCardMeta();
    },
    [bot, loadCardMeta],
  );

  async function handleModeSwitch(mode: BotPermissionMode) {
    if (mode === bot.permission_mode) return;
    setBusyKey("mode");
    try {
      const nextCard: BotCardSpec = { ...bot.card, permission_mode: mode };
      await signAndSaveCard(nextCard, `Change ${bot.name} permission mode to ${mode}`);
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  async function handleRestoreVersion(version: BotCardVersionRecord) {
    setBusyKey(`restore:${version.card_version}`);
    try {
      const raising = isRaisingBotPowers(bot.card, version.card);
      const nextVersion = (bot.card_version || 1) + 1;
      const signed = await signDeviceRecordWithBiometrics({
        accountId: bot.account || "local",
        domain: DOMAIN_BOT_CARD,
        payloadJson: botCardSignPayload(bot.botId, nextVersion, version.card),
        version: nextVersion,
        reason: `Restore ${bot.name} card v${version.card_version}`,
        requireBiometric: raising,
      });
      const restored = await restoreCardVersion(apiRequest, bot.botId, version.card_version, {
        card_json: version.card,
        card_signature: signed.signature,
        signed_by_device_id: signed.signer_device_id,
      });
      useBotsStore.getState().applySignedBot(restored);
      await loadCardMeta();
      notify({ message: `Restored card version ${version.card_version}.` });
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  async function handleToggleOpenWeb(enabled: boolean) {
    const nextCard: BotCardSpec = { ...bot.card, open_web_enabled: enabled };
    await signAndSaveCard(
      nextCard,
      enabled ? `Enable open web research for ${bot.name}` : `Disable open web for ${bot.name}`,
    );
  }

  const usedMinutes = Math.round((usage?.working_seconds ?? 0) / 60);
  const minutesLimit = Math.max(1, bot.daily_minutes_limit || 60);
  const minutesPct = Math.min(100, Math.round((usedMinutes / minutesLimit) * 100));
  const usedDollars = formatDollarsCents(usage?.cost_cents ?? 0);
  const limitDollars = formatDollarsCents(bot.daily_usd_limit_cents);
  const bypassRisk = isBypassRisky(bot.card);

  return (
    <ActivityPanel label="Bot details">
      <div className="px-2 pb-2">
        <ChoiceGroup<DetailsTab>
          label="Bot detail sections"
          track="bare"
          value={tab}
          options={TAB_OPTIONS}
          onChange={setTab}
        />
      </div>

      {tab === "card" ? (
        <>
          <ActivitySection
            title="Signed card"
            subject={statusLabel}
            end={
              <RowTools>
                <IconButton
                  label="Refresh Bot state"
                  disabled={host.probing}
                  onClick={() => {
                    void host.refreshHostState(true);
                    void loadCardMeta();
                  }}
                >
                  <RefreshCw />
                </IconButton>
              </RowTools>
            }
          >
            <div className="flex flex-col gap-3">
              <BotCard
                {...cardDisplay}
                busy={busyKey !== null}
                onEdit={onEdit}
                onConfirm={
                  bot.requires_reconfirm
                    ? () =>
                        void signAndSaveCard(bot.card, `Re-confirm ${bot.name} card`).catch(
                          (err: unknown) => notify({ tone: "error", message: errorText(err) }),
                        )
                    : undefined
                }
                confirmLabel="Re-sign"
              />

              <Surface tone="faint" edge="hairline" radius="lg" className="flex flex-col gap-2 p-3">
                <div className="flex items-center justify-between gap-2">
                  <Text size="meta" weight="medium">
                    Daily working time
                  </Text>
                  <Text size="caption" tone="muted">
                    {`${formatWorkingTime(usedMinutes)} of ${formatWorkingTime(minutesLimit)}`}
                  </Text>
                </div>
                <Progress value={minutesPct} aria-label="Daily working time used" />
                {limitDollars ? (
                  <div className="flex items-center justify-between gap-2 pt-1">
                    <Text size="caption" tone="muted">
                      Daily spend
                    </Text>
                    <Text size="caption" tone="muted">
                      {`${usedDollars ?? "$0"} of ${limitDollars}`}
                    </Text>
                  </div>
                ) : null}
              </Surface>

              <Surface tone="faint" edge="hairline" radius="lg" className="flex flex-col gap-2 p-3">
                <Text size="meta" weight="medium">
                  Permission mode
                </Text>
                <ChoiceGroup<BotPermissionMode>
                  label="Bot permission mode"
                  value={bot.permission_mode}
                  options={MODE_OPTIONS}
                  disabled={busyKey === "mode"}
                  onChange={(mode) => void handleModeSwitch(mode)}
                />
                {bypassRisk ? (
                  <div className="flex items-start gap-2 pt-1">
                    <AlertTriangle aria-hidden="true" />
                    <Text size="caption" tone="waiting" wrap>
                      Bypass is active with commands and internet access. Raising to Bypass requires
                      biometric sign-off.
                    </Text>
                  </div>
                ) : null}
              </Surface>

              <Disclosure title={`Card history (${versions.length})`} kind="row">
                {versions.length === 0 ? (
                  <Text size="caption" tone="muted">
                    No previous card versions yet.
                  </Text>
                ) : (
                  <div className="flex flex-col gap-1.5">
                    {versions.map((ver) => (
                      <div key={ver.id} className="flex items-center justify-between gap-2 py-1">
                        <div className="flex min-w-0 items-center gap-1.5">
                          <History aria-hidden="true" />
                          <Text size="caption" weight="medium">
                            {`v${ver.card_version}`}
                          </Text>
                          <Text size="caption" tone="muted">
                            {new Date(ver.created_at).toLocaleDateString()}
                          </Text>
                        </div>
                        {ver.card_version === bot.card_version ? (
                          <Badge tone="green">Current</Badge>
                        ) : (
                          <Button
                            size="sm"
                            variant="secondary"
                            disabled={busyKey === `restore:${ver.card_version}`}
                            onClick={() => void handleRestoreVersion(ver)}
                          >
                            Restore
                          </Button>
                        )}
                      </div>
                    ))}
                  </div>
                )}
              </Disclosure>
            </div>
          </ActivitySection>

          <BotMentionsPanel botId={bot.botId} />
        </>
      ) : null}

      {tab === "sites" ? (
        <BotSitesPanel
          bot={bot}
          onToggleOpenWeb={async (enabled) => {
            try {
              await handleToggleOpenWeb(enabled);
            } catch (err) {
              notify({ tone: "error", message: errorText(err) });
            }
          }}
        />
      ) : null}

      {tab === "automations" ? (
        <BotAutomationsPanel
          bot={bot}
          trustedDevices={host.trustedDevices}
          reachableOptions={host.reachableOptions}
        />
      ) : null}

      {tab === "exchanges" ? (
        <>
          <BotExchangesPanel bot={bot} deviceNameOf={deviceNameOf} />
          <BotGroupChatView />
        </>
      ) : null}

      {tab === "audit" ? <BotAuditLogPanel botId={bot.botId} deviceNameOf={deviceNameOf} /> : null}
    </ActivityPanel>
  );
}
