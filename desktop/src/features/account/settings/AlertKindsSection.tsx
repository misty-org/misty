import { useEffect, useMemo, useRef, useState } from "react";
import { Play, RotateCcw, Square } from "lucide-react";
import { Button, IconButton } from "@misty-ui/desktop";
import {
  DEFAULT_DESKTOP_SEVERITIES,
  noticeKindOn,
  noticeKinds,
  withNoticeKind,
  type NoticeKind,
  type SeverityToggleMap,
} from "@misty/work/notices/phoneNotices";
import {
  accountAPI,
  computerDevicesOf,
  useAuth,
  useRemoteDevicesStore,
  useSessionsStore,
} from "@/features/account";
import {
  DesktopSettingsRow as Row,
  DesktopSettingsSection,
  resolveSetting,
  useDevicePreferences,
} from "@/features/settings";
import { DropdownControl, SwitchControl } from "@/features/settings/SettingsControls";
import { CHIME_OPTIONS, playChime, type SoundChoice } from "@/shared/lib/chimes";
import {
  severitiesForHost,
  useNotificationPreferences,
} from "@/shared/lib/notificationPreferences";
import { setKindSound, useSoundPreferences } from "@/shared/lib/soundPreferences";

const THIS_COMPUTER = "__this_computer__";

export function AlertKindsSection() {
  const { user } = useAuth();
  const devices = useRemoteDevicesStore((state) => state.devices);
  const devicesLoaded = useRemoteDevicesStore((state) => state.loaded);
  const sessionsLoaded = useSessionsStore((state) => state.sessions !== null);
  const currentDeviceId = useSessionsStore(
    (state) => state.sessions?.find((row) => row.current)?.device_id ?? null,
  );
  const prefs = useNotificationPreferences((state) => state.value);
  const severitySounds = useSoundPreferences((state) => state.value.severitySounds);
  const agentSoundsEnabled = useDevicePreferences(({ state }) =>
    state ? Boolean(resolveSetting(state, "agents.run_sounds").value) : true,
  );
  const [selectedHost, setSelectedHost] = useState<string>(THIS_COMPUTER);
  const [playing, setPlaying] = useState<NoticeKind | null>(null);
  const abortRef = useRef<AbortController | null>(null);

  useEffect(() => () => abortRef.current?.abort(), []);

  useEffect(() => {
    if (!user) return;
    if (!devicesLoaded) void useRemoteDevicesStore.getState().load();
    if (!sessionsLoaded) void useSessionsStore.getState().load();
    let cancelled = false;
    void accountAPI
      .notificationPreferences()
      .then((remote) => {
        if (cancelled || !remote) return;
        const hosts: Record<string, SeverityToggleMap> = {};
        if (remote.hosts && typeof remote.hosts === "object") {
          for (const [hostId, raw] of Object.entries(remote.hosts)) {
            if (!hostId || !raw) continue;
            hosts[hostId] = {
              needs_action: raw.needs_action ?? DEFAULT_DESKTOP_SEVERITIES.needs_action,
              failure: raw.failure ?? DEFAULT_DESKTOP_SEVERITIES.failure,
              done: raw.done ?? DEFAULT_DESKTOP_SEVERITIES.done,
              info: raw.info ?? DEFAULT_DESKTOP_SEVERITIES.info,
            };
          }
        }
        const remoteDefault: SeverityToggleMap | undefined =
          remote.default && typeof remote.default === "object"
            ? {
                needs_action:
                  remote.default.needs_action ?? DEFAULT_DESKTOP_SEVERITIES.needs_action,
                failure: remote.default.failure ?? DEFAULT_DESKTOP_SEVERITIES.failure,
                done: remote.default.done ?? DEFAULT_DESKTOP_SEVERITIES.done,
                info: remote.default.info ?? DEFAULT_DESKTOP_SEVERITIES.info,
              }
            : undefined;
        const reconciledLocal =
          (currentDeviceId ? hosts[currentDeviceId] : undefined) ?? remoteDefault;
        if (reconciledLocal || Object.keys(hosts).length > 0) {
          useNotificationPreferences.getState().set((current) => ({
            local: reconciledLocal ?? current.local,
            byHost: { ...current.byHost, ...hosts },
          }));
        }
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [user, devicesLoaded, sessionsLoaded, currentDeviceId]);

  const pairedComputers = useMemo(
    () =>
      computerDevicesOf(devices).filter(
        (device) => !currentDeviceId || device.id !== currentDeviceId,
      ),
    [devices, currentDeviceId],
  );

  const hostOptions = useMemo(
    () => [
      { value: THIS_COMPUTER, label: "This computer" },
      ...pairedComputers.map((device) => ({
        value: device.id,
        label: device.online ? device.name : `${device.name} (offline)`,
      })),
    ],
    [pairedComputers],
  );

  const activeHostId =
    selectedHost === THIS_COMPUTER || !pairedComputers.some((d) => d.id === selectedHost)
      ? undefined
      : selectedHost;
  const activeSeverities = severitiesForHost(prefs, activeHostId);
  const hasHostOverride = Boolean(activeHostId && prefs.byHost[activeHostId]);

  function stopPreview() {
    abortRef.current?.abort();
    abortRef.current = null;
    setPlaying(null);
  }

  async function preview(kind: NoticeKind, choice: SoundChoice) {
    stopPreview();
    if (choice === "none") return;
    const controller = new AbortController();
    abortRef.current = controller;
    setPlaying(kind);
    try {
      await playChime(choice, { signal: controller.signal });
    } finally {
      if (abortRef.current === controller) {
        abortRef.current = null;
        setPlaying(null);
      }
    }
  }

  function toggleKind(kind: NoticeKind, enabled: boolean) {
    const nextMap = withNoticeKind(activeSeverities, kind, enabled);
    useNotificationPreferences.getState().set((current) => {
      if (!activeHostId) {
        return { ...current, local: nextMap };
      }
      return {
        ...current,
        byHost: { ...current.byHost, [activeHostId]: nextMap },
      };
    });
    if (user) {
      const serverHostId = activeHostId ?? currentDeviceId ?? "";
      void accountAPI.saveNotificationPreferences(serverHostId, nextMap).catch(() => undefined);
    }
  }

  function resetHostOverride() {
    if (!activeHostId) return;
    useNotificationPreferences.getState().set((current) => {
      const nextByHost = { ...current.byHost };
      delete nextByHost[activeHostId];
      return { ...current, byHost: nextByHost };
    });
    if (user) {
      void accountAPI.deleteNotificationPreferences(activeHostId).catch(() => undefined);
    }
  }

  function chooseSound(kind: NoticeKind, value: string) {
    const next = value as SoundChoice;
    setKindSound(kind, next);
    if (next !== "none") {
      void preview(kind, next);
    } else if (playing === kind) {
      stopPreview();
    }
  }

  return (
    <DesktopSettingsSection
      title="Alerts by kind"
      description={
        agentSoundsEnabled
          ? "Choose which kinds alert you and the chime each one plays."
          : "Choose which kinds alert you. Agent sounds are currently off above."
      }
      section="notifications-severities"
    >
      {pairedComputers.length > 0 ? (
        <Row
          label="Computer"
          description="Set default alerts for this computer or override a paired computer."
        >
          {hasHostOverride ? (
            <Button variant="quiet" size="sm" icon={RotateCcw} onClick={resetHostOverride}>
              Use default
            </Button>
          ) : null}
          <DropdownControl
            value={activeHostId ?? THIS_COMPUTER}
            label="Notification computer scope"
            options={hostOptions}
            onValueChange={setSelectedHost}
          />
        </Row>
      ) : null}
      {noticeKinds.map(({ id, label, description, severities }) => {
        const enabled = noticeKindOn(activeSeverities, id);
        const sound = severitySounds[severities[0]!];
        const isPlaying = playing === id;
        return (
          <Row key={id} label={label} description={description}>
            <DropdownControl
              value={sound}
              label={`${label} chime`}
              className="w-36"
              options={[...CHIME_OPTIONS]}
              disabled={!agentSoundsEnabled}
              onValueChange={(next) => chooseSound(id, next)}
            />
            <IconButton
              label={
                isPlaying
                  ? `Stop ${label.toLowerCase()} chime`
                  : `Play ${label.toLowerCase()} chime`
              }
              disabled={sound === "none"}
              onClick={() => (isPlaying ? stopPreview() : void preview(id, sound))}
            >
              {isPlaying ? <Square /> : <Play />}
            </IconButton>
            <SwitchControl
              checked={enabled}
              disabled={false}
              onChange={(next) => toggleKind(id, next)}
            />
          </Row>
        );
      })}
    </DesktopSettingsSection>
  );
}
