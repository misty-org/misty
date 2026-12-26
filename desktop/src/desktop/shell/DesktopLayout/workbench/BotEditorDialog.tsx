import { useEffect, useMemo, useState } from "react";
import { Trash2 } from "lucide-react";
import {
  BOT_SPRITES,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Surface,
  Text,
  notify,
  type BotSpriteVariant,
  type SelectOption,
} from "@misty/ui";
import type { BotCardSpec, BotPermissionMode } from "@misty/work/bots/bot_card_types";
import { listReachableDevices } from "@misty/work/devices/device_picker";
import { createDeviceTrustApi } from "@misty/work/devices/device_trust_api";
import type { TrustedDeviceRecord } from "@misty/work/devices/device_trust_types";
import { DOMAIN_BOT_CARD, botCardSignPayload } from "@misty/work/devices/signed_records";
import { apiRequest } from "@/api/client/request";
import { useHostsStore } from "@/features/account";
import { useSpacesStore, useTeamListResource } from "@/features/spaces";
import { createBotId, type StoredBotRecord, type UpsertBotInput } from "@/features/sessions";
import {
  checkBiometricAvailability,
  signDeviceRecordWithBiometrics,
  type BiometricAvailability,
} from "@/native/agent_control";
import { errorText } from "@/shared/lib/format";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useCurrentDeviceId } from "./bot_registry";
import {
  fallbackTrustedDevices,
  cardFolders,
  cardTeams,
  isBypassRisky,
  isRaisingBotPowers,
  parseCsvList,
  parseSiteOrigins,
  toBotCardDisplayData,
} from "./bot_card_draft";
import { BotCardReviewFields } from "./BotCardReviewFields";
import { BotDescribeFields } from "./BotDescribeFields";

const NO_DEVICE_VALUE = "__choose_each_time__";

export function BotEditorDialog({
  open,
  account,
  existing,
  onSave,
  onDelete,
  onClose,
}: {
  open: boolean;
  account: string;
  existing?: StoredBotRecord | null;
  onSave: (input: UpsertBotInput) => Promise<void>;
  onDelete?: (botId: string) => Promise<void>;
  onClose(): void;
}) {
  const spaces = useSpacesStore((state) => state.spaces);
  const hosts = useHostsStore((state) => state.devices);
  const loadHosts = useHostsStore((state) => state.load);
  const currentDeviceId = useCurrentDeviceId();

  const [step, setStep] = useState<"describe" | "card">("describe");
  const [name, setName] = useState("");
  const [avatar, setAvatar] = useState<BotSpriteVariant["id"]>(BOT_SPRITES[0].id);
  const [provider, setProvider] = useState("claude");
  const [model, setModel] = useState("");
  const [jobText, setJobText] = useState("");
  const [usualSpaceId, setUsualSpaceId] = useState("");
  const [defaultDeviceId, setDefaultDeviceId] = useState<string>(NO_DEVICE_VALUE);
  const [permissionMode, setPermissionMode] = useState<BotPermissionMode>("ask");
  const [dailyMinutes, setDailyMinutes] = useState("60");
  const [dailyDollars, setDailyDollars] = useState("");
  const [sitesInput, setSitesInput] = useState("");
  const [foldersInput, setFoldersInput] = useState("");
  const [teamIds, setTeamIds] = useState<string[]>([]);
  const teams = useTeamListResource(usualSpaceId).data;
  const [openWebEnabled, setOpenWebEnabled] = useState(false);
  const [commandLineEnabled, setCommandLineEnabled] = useState(false);

  const [trustedDevices, setTrustedDevices] = useState<TrustedDeviceRecord[]>([]);
  const [biometrics, setBiometrics] = useState<BiometricAvailability | null>(null);
  const [formError, setFormError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setStep("describe");
    setFormError(null);
    setName(existing?.name ?? "");
    setAvatar(existing?.avatar || BOT_SPRITES[0].id);
    setProvider(existing?.provider === "codex" ? "codex" : "claude");
    setModel(existing?.model ?? "");
    setJobText(existing?.card?.job || existing?.instructions || "");
    setUsualSpaceId(existing?.usual_space_id ?? spaces[0]?.id ?? "");
    setDefaultDeviceId(existing?.default_device_id ?? NO_DEVICE_VALUE);
    setPermissionMode(existing?.permission_mode ?? "ask");
    setDailyMinutes(String(existing?.daily_minutes_limit ?? 60));
    setDailyDollars(
      existing && existing.daily_usd_limit_cents > 0
        ? String(existing.daily_usd_limit_cents / 100)
        : "",
    );
    setSitesInput(existing?.card?.sites?.map((site) => site.label || site.origin).join(", ") ?? "");
    const reach = existing?.card?.allowed_projects ?? [];
    setFoldersInput(cardFolders(reach).join(", "));
    setTeamIds(cardTeams(reach));
    setOpenWebEnabled(Boolean(existing?.card?.open_web_enabled));
    setCommandLineEnabled(Boolean(existing?.card?.command_line_enabled));

    void loadHosts();
    let active = true;
    void createDeviceTrustApi(apiRequest)
      .listDevices()
      .then((rows) => {
        if (active) setTrustedDevices(rows);
      })
      .catch(() => undefined);
    void checkBiometricAvailability()
      .then((status) => {
        if (active) setBiometrics(status);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [open, existing, loadHosts, spaces]);

  const effectiveTrusted = useMemo(
    () =>
      trustedDevices.length > 0 ? trustedDevices : fallbackTrustedDevices(hosts, currentDeviceId),
    [trustedDevices, hosts, currentDeviceId],
  );

  const reachableOptions = useMemo(
    () =>
      listReachableDevices(effectiveTrusted, {
        currentDesktopDeviceId: currentDeviceId,
        provider,
        requireConfirmed: false,
      }),
    [effectiveTrusted, currentDeviceId, provider],
  );

  const deviceSelectOptions = useMemo<SelectOption[]>(() => {
    const out: SelectOption[] = [{ value: NO_DEVICE_VALUE, label: "Choose each time" }];
    for (const option of reachableOptions) {
      const reason = option.unmetReasons[0];
      out.push({
        value: option.device.device_id,
        label: reason ? `${option.device.name} (${reason})` : option.device.name,
        disabled: !option.eligible,
      });
    }
    return out;
  }, [reachableOptions]);

  const spaceSelectOptions = useMemo<SelectOption[]>(
    () => spaces.map((space) => ({ value: space.id, label: space.name || space.id })),
    [spaces],
  );

  const selectedDeviceId = defaultDeviceId === NO_DEVICE_VALUE ? null : defaultDeviceId;
  const selectedDeviceName =
    effectiveTrusted.find((d) => d.device_id === selectedDeviceId)?.name ??
    (selectedDeviceId ? selectedDeviceId : "Choose each time");
  const selectedSpaceName =
    spaces.find((s) => s.id === usualSpaceId)?.name ?? (usualSpaceId || "None");

  const draftCard = useMemo<BotCardSpec>(() => {
    const parsedMinutes = Math.max(5, Math.min(1440, Number(dailyMinutes) || 60));
    const parsedDollars = Number(dailyDollars);
    const dailyUsdCents =
      Number.isFinite(parsedDollars) && parsedDollars > 0 ? Math.round(parsedDollars * 100) : 0;
    return {
      job: jobText.trim(),
      provider,
      model: model.trim(),
      usual_space_id: usualSpaceId || null,
      allowed_spaces: usualSpaceId ? [usualSpaceId] : [],
      allowed_projects: [...cardFolders(parseCsvList(foldersInput)), ...teamIds],
      sites: parseSiteOrigins(sitesInput),
      open_web_enabled: openWebEnabled,
      command_line_enabled: commandLineEnabled,
      allowed_network_hosts: existing?.card?.allowed_network_hosts ?? [],
      approved_actions: existing?.card?.approved_actions ?? [],
      permission_mode: permissionMode,
      daily_minutes_limit: parsedMinutes,
      daily_usd_limit_cents: dailyUsdCents,
      default_device_id: selectedDeviceId,
      automations_summary: existing?.card?.automations_summary ?? [],
    };
  }, [
    commandLineEnabled,
    dailyDollars,
    dailyMinutes,
    existing?.card?.allowed_network_hosts,
    existing?.card?.approved_actions,
    existing?.card?.automations_summary,
    jobText,
    model,
    openWebEnabled,
    permissionMode,
    foldersInput,
    provider,
    selectedDeviceId,
    sitesInput,
    teamIds,
    usualSpaceId,
  ]);

  const typedFolders = parseCsvList(foldersInput);
  const foldersError =
    cardFolders(typedFolders).length < typedFolders.length
      ? "Type a folder's whole path, such as /Users/you/code/shop."
      : undefined;
  const raisingPowers = useMemo(
    () => isRaisingBotPowers(existing?.card ?? null, draftCard),
    [existing?.card, draftCard],
  );
  const blockedOnPlatform = Boolean(
    raisingPowers && biometrics && !biometrics.can_raise_bot_powers,
  );
  const nextVersion = (existing?.card_version ?? 0) + 1;

  const cardDisplay = useMemo(
    () =>
      toBotCardDisplayData({
        name,
        botSeed: existing?.botId ?? name,
        botVariant: avatar,
        card: draftCard,
        defaultDeviceName: selectedDeviceName,
        usualSpaceName: selectedSpaceName,
        teams,
        cardVersion: nextVersion,
        signerDeviceName:
          effectiveTrusted.find((d) => d.device_id === currentDeviceId)?.name || "This computer",
        status: existing ? "needs_resign" : "unsigned",
      }),
    [
      avatar,
      currentDeviceId,
      draftCard,
      effectiveTrusted,
      existing,
      name,
      nextVersion,
      selectedDeviceName,
      selectedSpaceName,
      teams,
    ],
  );

  const needsSpaceFirst = !existing && spaces.length === 0;

  function goToReview() {
    if (!name.trim()) {
      setFormError("Name your Bot first.");
      return;
    }
    if (!jobText.trim()) {
      setFormError("Tell this Bot what job it should do.");
      return;
    }
    if (!usualSpaceId && spaces.length > 0) setUsualSpaceId(spaces[0]!.id);
    setFormError(null);
    setStep("card");
  }

  async function handleConfirmCard() {
    if (blockedOnPlatform || foldersError) return;
    setBusy(true);
    setFormError(null);
    try {
      const botId = existing?.botId || createBotId();
      const signed = await signDeviceRecordWithBiometrics({
        accountId: account || "local",
        domain: DOMAIN_BOT_CARD,
        payloadJson: botCardSignPayload(botId, nextVersion, draftCard),
        version: nextVersion,
        reason: existing
          ? `Sign updated card for ${name.trim()}`
          : `Create and sign Bot ${name.trim()}`,
        requireBiometric: raisingPowers,
      });

      await onSave({
        botId,
        sessionId: existing?.sessionId,
        account,
        name: name.trim(),
        avatar,
        deviceId: selectedDeviceId,
        deviceName: selectedDeviceId ? selectedDeviceName : "",
        default_device_id: selectedDeviceId,
        usual_space_id: usualSpaceId || null,
        permission_mode: draftCard.permission_mode,
        daily_minutes_limit: draftCard.daily_minutes_limit,
        daily_usd_limit_cents: draftCard.daily_usd_limit_cents,
        card_version: nextVersion,
        card: draftCard,
        card_signature: signed.signature,
        signed_by_device_id: signed.signer_device_id,
        signed_at: new Date(signed.issued_at ? signed.issued_at * 1000 : Date.now()).toISOString(),
        requires_reconfirm: false,
        provider,
        model: model.trim(),
        instructions: jobText.trim(),
      });
      onClose();
    } catch (err) {
      const message = errorText(err);
      setFormError(message);
      notify({ tone: "error", message });
    } finally {
      setBusy(false);
    }
  }

  async function handleDelete() {
    if (!existing || !onDelete) return;
    setBusy(true);
    try {
      await onDelete(existing.botId);
      onClose();
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>
            {needsSpaceFirst
              ? "Create a Space first"
              : step === "card"
                ? `Review ${name.trim() || "Bot"} card`
                : existing
                  ? `Edit ${existing.name}`
                  : "New Bot"}
          </DialogTitle>
        </DialogHeader>

        <DialogBody className="flex flex-col gap-4">
          {needsSpaceFirst ? (
            <Surface
              tone="card"
              edge="hairline"
              radius="lg"
              data-testid="bot-requires-space-notice"
              className="flex flex-col gap-3 p-4"
            >
              <Text size="body" wrap>
                Bots belong to your account and work with your Spaces. Create or join at least one
                Space before creating a Bot.
              </Text>
              <div className="flex items-center justify-between gap-2">
                <Button variant="secondary" onClick={onClose}>
                  Close
                </Button>
                <Button
                  variant="primary"
                  onClick={() => {
                    onClose();
                    requestOpenRoute("/chats", false);
                  }}
                >
                  Open Spaces
                </Button>
              </div>
            </Surface>
          ) : step === "describe" ? (
            <BotDescribeFields
              name={name}
              onNameChange={setName}
              jobText={jobText}
              onJobTextChange={setJobText}
              provider={provider}
              onProviderChange={setProvider}
              usualSpaceId={usualSpaceId}
              spaceOptions={spaceSelectOptions}
              onUsualSpaceChange={(id) => {
                setUsualSpaceId(id);
                if (id !== usualSpaceId) setTeamIds([]);
              }}
              defaultDeviceId={defaultDeviceId}
              deviceOptions={deviceSelectOptions}
              onDefaultDeviceChange={setDefaultDeviceId}
              model={model}
              onModelChange={setModel}
              avatar={avatar}
              onAvatarChange={setAvatar}
              formError={formError}
            />
          ) : (
            <BotCardReviewFields
              cardDisplay={cardDisplay}
              existing={Boolean(existing)}
              busy={busy}
              blockedOnPlatform={blockedOnPlatform}
              platformReason={biometrics?.reason}
              bypassRisk={isBypassRisky(draftCard)}
              permissionMode={permissionMode}
              onPermissionModeChange={setPermissionMode}
              dailyMinutes={dailyMinutes}
              onDailyMinutesChange={setDailyMinutes}
              dailyDollars={dailyDollars}
              onDailyDollarsChange={setDailyDollars}
              sitesInput={sitesInput}
              onSitesInputChange={setSitesInput}
              foldersInput={foldersInput}
              foldersError={foldersError}
              onFoldersInputChange={setFoldersInput}
              teams={teams ?? []}
              teamIds={teamIds}
              onTeamIdsChange={setTeamIds}
              openWebEnabled={openWebEnabled}
              onOpenWebChange={setOpenWebEnabled}
              commandLineEnabled={commandLineEnabled}
              onCommandLineChange={setCommandLineEnabled}
              formError={formError}
              onCancel={onClose}
              onEdit={() => setStep("describe")}
              onConfirm={() => void handleConfirmCard()}
            />
          )}
        </DialogBody>

        {!needsSpaceFirst && step === "describe" ? (
          <DialogFooter
            start={
              existing && onDelete ? (
                <Button
                  variant="danger"
                  icon={Trash2}
                  disabled={busy}
                  onClick={() => void handleDelete()}
                >
                  Delete
                </Button>
              ) : null
            }
          >
            <Button variant="quiet" onClick={onClose} disabled={busy}>
              Cancel
            </Button>
            <Button variant="primary" disabled={busy} onClick={goToReview}>
              Review
            </Button>
          </DialogFooter>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
