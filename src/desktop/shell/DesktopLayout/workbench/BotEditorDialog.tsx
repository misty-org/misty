import { useEffect, useMemo, useState } from "react";
import { Bot, ShieldAlert, Trash2 } from "lucide-react";
import {
  BOT_SPRITES,
  Badge,
  BotIcon,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  Mark,
  OptionSelect,
  Text,
  Textarea,
  deviceIcons,
  devicePlatform,
  hasMark,
  notify,
  type BotSpriteVariant,
  type SelectOption,
} from "@misty/ui";
import { useHostsStore } from "@/features/account/devices/remote_control";
import { listUnifiedDevices } from "@/features/account/devices/device_compatibility";
import { hostProvidersProbe } from "@/features/account/devices/host_transport";
import type { HostProviderStatus } from "@/features/environment";
import { isDedicatedBotHost, type BotRecord } from "@/features/sessions";
import { errorText } from "@/shared/lib/format";
import { useCurrentDeviceId } from "./bot_registry";

function deviceMark(platform?: string) {
  const Icon = deviceIcons[devicePlatform(platform ?? "")];
  return <Icon aria-hidden="true" />;
}

function providerMark(id: string) {
  const key = `engine:${id}`;
  return hasMark(key) ? <Mark of={key} /> : <Bot />;
}

const PROVIDER_OPTIONS: SelectOption[] = [
  { value: "claude", label: "Claude Code", icon: providerMark("claude") },
  { value: "codex", label: "Codex", icon: providerMark("codex") },
  { value: "grok", label: "Grok", icon: providerMark("grok") },
  { value: "gemini", label: "Gemini CLI", icon: providerMark("gemini") },
  { value: "opencode", label: "OpenCode", icon: providerMark("opencode") },
  { value: "cursor", label: "Cursor", icon: providerMark("cursor") },
  { value: "kiro", label: "Kiro", icon: providerMark("kiro") },
  { value: "pi", label: "Pi", icon: providerMark("pi") },
];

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
  existing?: BotRecord | null;
  onSave: (input: {
    botId?: string;
    sessionId?: string;
    account: string;
    name: string;
    avatar?: string | null;
    deviceId: string;
    deviceName: string;
    locationOverride?: string | null;
    provider: string;
    model: string;
    instructions: string;
  }) => Promise<void>;
  onDelete?: (botId: string) => Promise<void>;
  onClose(): void;
}) {
  const hosts = useHostsStore((state) => state.devices);
  const loadHosts = useHostsStore((state) => state.load);
  const currentDeviceId = useCurrentDeviceId();
  const unifiedComputers = useMemo(
    () => listUnifiedDevices(hosts, currentDeviceId).filter((d) => d.isComputer),
    [hosts, currentDeviceId],
  );
  const [name, setName] = useState("");
  const [avatar, setAvatar] = useState<BotSpriteVariant["id"]>(BOT_SPRITES[0].id);
  const [deviceId, setDeviceId] = useState("");
  const [locationOverride, setLocationOverride] = useState("");
  const [provider, setProvider] = useState("claude");
  const [model, setModel] = useState("");
  const [instructions, setInstructions] = useState("");
  const [busy, setBusy] = useState(false);
  const [probeStatus, setProbeStatus] = useState<HostProviderStatus | null>(null);

  const defaultRemoteDeviceId = useMemo(() => {
    const online = unifiedComputers.find((d) => d.online);
    return online?.id ?? unifiedComputers[0]?.id ?? "";
  }, [unifiedComputers]);

  useEffect(() => {
    if (!open) return;
    void loadHosts();
    setName(existing?.name ?? "");
    setAvatar(existing?.avatar || BOT_SPRITES[0].id);
    if (existing) {
      setDeviceId(isDedicatedBotHost(existing.deviceId) ? existing.deviceId : "");
    } else {
      setDeviceId(defaultRemoteDeviceId);
    }
    setLocationOverride(existing?.locationOverride ?? "");
    setProvider(existing?.provider ?? "claude");
    setModel(existing?.model ?? "");
    setInstructions(existing?.instructions ?? "");
  }, [open, existing, loadHosts, defaultRemoteDeviceId]);

  useEffect(() => {
    if (!open || existing || deviceId) return;
    if (defaultRemoteDeviceId) {
      setDeviceId(defaultRemoteDeviceId);
    }
  }, [open, existing, deviceId, defaultRemoteDeviceId]);

  const deviceOptions = useMemo<SelectOption[]>(() => {
    const options: SelectOption[] = [];
    for (const device of unifiedComputers) {
      const label = !device.online
        ? `${device.name} (offline)`
        : device.isCurrent
          ? `${device.name} (this device)`
          : device.name;
      options.push({
        value: device.id,
        label,
        icon: deviceMark(device.platform),
      });
    }
    if (
      existing &&
      isDedicatedBotHost(existing.deviceId) &&
      !options.some((o) => o.value === existing.deviceId)
    ) {
      options.push({
        value: existing.deviceId,
        label: existing.deviceName || existing.deviceId,
        icon: deviceMark(undefined),
      });
    }
    return options;
  }, [unifiedComputers, existing]);

  useEffect(() => {
    if (!open || !isDedicatedBotHost(deviceId)) {
      setProbeStatus(null);
      return;
    }
    let active = true;
    setProbeStatus(null);
    const runProbe = async () => {
      try {
        const list = (await hostProvidersProbe(deviceId, false)).providers ?? [];
        if (!active) return;
        const match = list.find((item) => item.id.toLowerCase() === provider.toLowerCase()) ?? null;
        setProbeStatus(match);
      } catch {
        if (active) setProbeStatus(null);
      }
    };
    void runProbe();
    return () => {
      active = false;
    };
  }, [open, deviceId, provider]);

  const selectedDeviceLabel = useMemo(() => {
    const found = unifiedComputers.find((d) => d.id === deviceId);
    return found?.name || existing?.deviceName || deviceId;
  }, [deviceId, unifiedComputers, existing?.deviceName]);

  const hasValidRemoteHost = isDedicatedBotHost(deviceId);

  async function handleSubmit() {
    if (!name.trim()) {
      notify({ tone: "error", message: "Enter a name for this bot." });
      return;
    }
    if (!isDedicatedBotHost(deviceId)) {
      notify({
        tone: "error",
        message: "Bots require an enrolled dedicated remote computer.",
      });
      return;
    }
    if (locationOverride.trim().split(/[\\/]/).includes("..")) {
      notify({ tone: "error", message: "Location override must not contain \"..\"." });
      return;
    }
    setBusy(true);
    try {
      await onSave({
        botId: existing?.botId,
        sessionId: existing?.sessionId,
        account,
        name: name.trim(),
        avatar,
        deviceId,
        deviceName: selectedDeviceLabel,
        locationOverride: locationOverride.trim() || null,
        provider,
        model: model.trim(),
        instructions: instructions.trim(),
      });
      onClose();
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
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
          <DialogTitle>{existing ? `Edit ${existing.name}` : "New Bot"}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <Field label="Name">
            <Input
              placeholder="Researcher"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
          </Field>

          <Field label="Look">
            <div
              role="radiogroup"
              aria-label="Bot sprite"
              className="flex flex-wrap items-center gap-2"
            >
              {BOT_SPRITES.map((sprite) => {
                const selected = avatar === sprite.id;
                return (
                  <button
                    key={sprite.id}
                    type="button"
                    role="radio"
                    aria-checked={selected}
                    aria-label={sprite.id.replace(/-/g, " ")}
                    data-testid={`bot-sprite-option-${sprite.id}`}
                    onClick={() => setAvatar(sprite.id)}
                    className={`flex size-10 items-center justify-center rounded-xl border transition-colors ${
                      selected
                        ? "border-ink bg-[var(--color-surface-subtle)]"
                        : "border-transparent bg-transparent hover:border-charcoal-border hover:bg-[var(--color-surface-subtle)]"
                    }`}
                  >
                    <BotIcon
                      variant={sprite.id}
                      state={selected ? "working" : "idle"}
                      seed={sprite.id}
                      className="size-6"
                    />
                  </button>
                );
              })}
            </div>
          </Field>

          <div className="flex items-start justify-between gap-4">
            <div className="min-w-0 flex-1 flex flex-col gap-0.5">
              <Text size="control" weight="medium">
                Dedicated computer
              </Text>
              <Text size="meta" tone="muted" wrap>
                Enrolled dedicated remote computer running misty-agents host.
              </Text>
            </div>
            {deviceOptions.length > 0 ? (
              <OptionSelect
                aria-label="Dedicated computer"
                value={deviceId}
                options={deviceOptions}
                className="w-56 shrink-0"
                onValueChange={setDeviceId}
              />
            ) : (
              <Badge tone="amber">No remote computers</Badge>
            )}
          </div>

          {deviceOptions.length === 0 ? (
            <div
              role="status"
              data-testid="no-remote-computers-notice"
              className="flex items-start gap-2.5 rounded-lg border border-charcoal-border bg-[var(--color-surface-subtle)] px-3 py-2.5"
            >
              <ShieldAlert className="mt-0.5 size-4 shrink-0 text-tone-amber" />
              <Text size="meta" tone="muted" wrap>
                Bots require an enrolled dedicated remote computer. Pair and enroll a remote
                computer in Devices before creating a Bot.
              </Text>
            </div>
          ) : null}

          <div className="flex items-start justify-between gap-4">
            <div className="min-w-0 flex-1 flex flex-col gap-0.5">
              <Text size="control" weight="medium">
                Provider CLI
              </Text>
              <Text size="meta" tone="muted" wrap>
                Must be signed in locally on that device.
              </Text>
            </div>
            <OptionSelect
              aria-label="Provider CLI"
              value={provider}
              options={PROVIDER_OPTIONS}
              className="w-56 shrink-0"
              onValueChange={setProvider}
            />
          </div>

          {probeStatus ? (
            <div className="flex items-center justify-between gap-3 rounded-lg border border-charcoal-border px-3 py-2">
              <div className="flex min-w-0 items-center gap-2">
                <span className="flex size-4 shrink-0 items-center justify-center">
                  {providerMark(provider)}
                </span>
                <Text size="meta" tone="muted" className="truncate">
                  {probeStatus.setupHint || probeStatus.version || `${provider} status`}
                </Text>
              </div>
              <Badge
                tone={
                  !probeStatus.installed || probeStatus.authState === "signed_out"
                    ? "red"
                    : probeStatus.authState === "expired"
                      ? "amber"
                      : probeStatus.authState === "signed_in"
                        ? "green"
                        : undefined
                }
              >
                {!probeStatus.installed
                  ? "Not installed"
                  : probeStatus.authState === "signed_in"
                    ? "Signed in"
                    : probeStatus.authState === "expired"
                      ? "Expired"
                      : probeStatus.authState === "signed_out"
                        ? "Signed out"
                        : "Unknown"}
              </Badge>
            </div>
          ) : null}

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <Field label="Location override (optional)">
              <Input
                placeholder="Uses environment.toml root"
                value={locationOverride}
                onChange={(e) => setLocationOverride(e.target.value)}
              />
            </Field>
            <Field label="Model (optional)">
              <Input
                placeholder="Provider default"
                value={model}
                onChange={(e) => setModel(e.target.value)}
              />
            </Field>
          </div>

          <Field label="Instructions (optional)">
            <Textarea
              rows={3}
              value={instructions}
              onChange={(e) => setInstructions(e.target.value)}
              placeholder="What this Bot focuses on, tone, guardrails..."
            />
          </Field>
        </DialogBody>
        <DialogFooter className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Button variant="secondary" onClick={onClose} disabled={busy}>
              Cancel
            </Button>
            {existing && onDelete ? (
              <Button
                variant="danger"
                icon={Trash2}
                disabled={busy}
                onClick={() => void handleDelete()}
              >
                Delete
              </Button>
            ) : null}
          </div>
          <Button
            variant="primary"
            disabled={busy || !hasValidRemoteHost}
            onClick={() => void handleSubmit()}
          >
            {busy ? "Saving…" : existing ? "Save" : "Create Bot"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
