import type { TrustedDeviceRecord } from "@misty/core/devices/deviceTrustTypes";
import {
  ActionSheet,
  EmptyState,
  GroupRow,
  IconButton,
  Notice,
  PaneLoading,
  RowGroup,
  SectionHeading,
} from "@misty-ui/mobile";
import { useFocusEffect } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Clock,
  Monitor,
  Plus,
  Settings2,
  ShieldAlert,
  Smartphone,
  Star,
  Trash2,
} from "lucide-react-native";
import { useCallback, useState } from "react";
import { View } from "react-native";
import { ProofSheet } from "@/features/account/Proof";
import { useAttempt, useLoad } from "@/features/account/useAttempt";
import { agoText } from "@/features/account/words";
import { client, useAccount } from "@/state/accountStore";
import type { AccountComputer } from "@/state/accountTypes";
import { useBots } from "@/state/botStore";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import { useExtensionCache } from "@/state/extensionCache";
import { pendingDevices } from "@/state/pendingDevices";
import { useStore } from "@/state/store";
import type { Pages } from "@/app/shell/pages";
import { phoneName, phoneWord } from "@/app/shell/thisPhone";
import { SettingsPage } from "./SettingsPage";

const COMPUTER_PLATFORMS = new Set(["macos", "windows", "linux"]);

/** Every computer and account device on this account, including trust controls and 24-hour recovery. */
export function ComputersScreen({ navigation }: NativeStackScreenProps<Pages, "Computers">) {
  const { computers, loadComputers } = useAccount();
  const {
    devices,
    confirmations,
    currentDeviceId,
    currentConfirmation,
    load: loadTrust,
  } = useDeviceTrust();
  const { problem, retry } = useLoad(loadComputers);
  const { problem: refused, attempt } = useAttempt();
  const [picked, setPicked] = useState<AccountComputer>();
  const [revokeDeviceTarget, setRevokeDeviceTarget] = useState<TrustedDeviceRecord | null>(null);
  const [sheet, setSheet] = useState<"menu" | "remove">();
  const [affectedNote, setAffectedNote] = useState<string>();

  useFocusEffect(
    useCallback(() => {
      void loadTrust();
    }, [loadTrust]),
  );

  const close = () => setSheet(undefined);
  const makeMain = (id: string) =>
    attempt(async () => {
      await client.makeMain(id);
      await loadComputers();
    });
  const connect = () => navigation.navigate("ConnectComputer");

  const activeDevices = devices.filter((device) => !device.revoked_at);
  const otherAccountDevices = activeDevices.filter(
    (device) => !COMPUTER_PLATFORMS.has(device.platform),
  );
  const pending = pendingDevices(confirmations);
  const trustValue =
    currentConfirmation && !currentConfirmation.confirmed
      ? "Needs confirmation"
      : pending.length > 0
        ? `${pending.length} pending`
        : "Trusted";

  return (
    <SettingsPage
      title="Devices"
      onBack={navigation.goBack}
      actions={<IconButton label="Connect a computer" icon={Plus} onPress={connect} />}
    >
      {refused ? <Notice tone="error" className="mx-3" message={refused} /> : null}
      {affectedNote ? (
        <Notice
          className="mx-3"
          message={affectedNote}
          action={{ label: "OK", onPress: () => setAffectedNote(undefined) }}
        />
      ) : null}
      {currentConfirmation && !currentConfirmation.confirmed ? (
        <Notice
          className="mx-3"
          message={
            currentConfirmation.shortCode
              ? `This ${phoneWord} isn’t confirmed yet. Code: ${currentConfirmation.shortCode}`
              : `This ${phoneWord} needs confirmation from a trusted device.`
          }
          action={{ label: "Confirm", onPress: () => navigation.navigate("DeviceTrust") }}
        />
      ) : null}
      {pending.length > 0 ? (
        <RowGroup note="A new device can’t see your account until you confirm it.">
          {pending.map((item) => (
            <GroupRow
              key={item.id}
              icon={
                item.target_platform === "ios" || item.target_platform === "android"
                  ? Smartphone
                  : Monitor
              }
              label={item.target_name || "New device"}
              line="Waits to be confirmed"
              value="Confirm"
              onPress={() => navigation.navigate("ConfirmDevice")}
            />
          ))}
        </RowGroup>
      ) : null}

      <View className="gap-1">
        <SectionHeading title="Computers" />
        {!computers ? (
          <PaneLoading label="Loading your computers" problem={problem} onRetry={retry} />
        ) : computers.length ? (
          <RowGroup note="Work sent to a computer that is offline waits there until it is back.">
            {computers.map((item) => (
              <GroupRow
                key={item.id}
                acts
                label={item.name}
                line={item.main ? "Main computer" : undefined}
                icon={Monitor}
                tone={item.online ? "done" : "muted"}
                value={item.online ? "Online" : `Last seen ${agoText(item.lastSeenAt)}`}
                onPress={() => {
                  setPicked(item);
                  setSheet("menu");
                }}
              />
            ))}
          </RowGroup>
        ) : (
          <EmptyState
            title="No computers yet"
            action={{ label: "Connect a computer", onPress: connect }}
          />
        )}
      </View>

      <View className="gap-1">
        <SectionHeading title="Account devices" count={activeDevices.length || undefined} />
        <RowGroup>
          {otherAccountDevices.map((device) => {
            const isThis = device.device_id === currentDeviceId;
            return (
              <GroupRow
                key={device.device_id}
                icon={Smartphone}
                label={device.name || (isThis ? phoneName : device.device_id)}
                line={
                  isThis
                    ? `This ${phoneWord} · ${device.confirmed_at ? "Trusted" : "Pending"}`
                    : `${device.platform} · ${device.confirmed_at ? "Trusted" : "Pending"}`
                }
                tone={isThis && device.confirmed_at ? "done" : "muted"}
                value={isThis ? undefined : "Revoke"}
                danger={!isThis}
                acts={!isThis}
                onPress={
                  isThis
                    ? () => navigation.navigate("DeviceTrust")
                    : () => setRevokeDeviceTarget(device)
                }
              />
            );
          })}
          <GroupRow
            icon={ShieldAlert}
            label="Device trust & Bot safety"
            value={trustValue}
            onPress={() => navigation.navigate("DeviceTrust")}
          />
          <GroupRow
            icon={Clock}
            label="24-hour device recovery"
            line="Recover access if you lose your last trusted device"
            onPress={() => navigation.navigate("Recovery")}
          />
        </RowGroup>
      </View>

      <ActionSheet
        open={sheet === "menu"}
        onClose={close}
        label={picked?.name ?? "Computer"}
        rows={[
          ...(picked
            ? [
                {
                  label: "Open",
                  icon: Settings2,
                  onPress: () => navigation.navigate("Computer", { id: picked.id }),
                },
              ]
            : []),
          ...(picked && !picked.main
            ? [{ label: "Make main", icon: Star, onPress: () => void makeMain(picked.id) }]
            : []),
          {
            label: "Revoke & remove",
            icon: Trash2,
            danger: true,
            onPress: () => setTimeout(() => setSheet("remove"), 300),
          },
        ]}
      />
      <ProofSheet
        danger
        open={sheet === "remove"}
        onClose={close}
        title={`Remove ${picked?.name ?? "this computer"}?`}
        body="Confirm it’s you to revoke its trust key and sign it out. Bots signed by it pause until you sign them again."
        confirm="Remove"
        onProven={async (proof) => {
          if (!picked) return;
          const { affectedBotIds } = await useDeviceTrust.getState().revokeDevice(picked.id, proof);
          useStore.getState().removeComputer(picked.id);
          useExtensionCache.getState().forgetComputer(picked.id);
          await Promise.allSettled([loadComputers(), useBots.getState().load()]);
          if (affectedBotIds.length > 0) {
            setAffectedNote(
              `${picked.name} was removed. ${affectedBotIds.length} ${affectedBotIds.length === 1 ? "Bot needs" : "Bots need"} to be re-signed before running again.`,
            );
          }
        }}
      />
      <ProofSheet
        danger
        open={Boolean(revokeDeviceTarget)}
        onClose={() => setRevokeDeviceTarget(null)}
        title={`Revoke ${revokeDeviceTarget?.name || "this device"}?`}
        body="Confirm it’s you to revoke this device’s trust key and sign it out. Any Bots signed by it will require re-signing."
        confirm="Revoke device"
        onProven={async (proof) => {
          if (!revokeDeviceTarget) return;
          const target = revokeDeviceTarget;
          const { affectedBotIds } = await useDeviceTrust
            .getState()
            .revokeDevice(target.device_id, proof);
          setRevokeDeviceTarget(null);
          await Promise.allSettled([loadComputers(), useBots.getState().load()]);
          setAffectedNote(
            affectedBotIds.length > 0
              ? `${target.name || "Device"} was revoked. Re-sign ${affectedBotIds.length} affected ${affectedBotIds.length === 1 ? "Bot" : "Bots"} from a trusted device.`
              : `${target.name || "Device"} was revoked and removed from your account.`,
          );
        }}
      />
    </SettingsPage>
  );
}
