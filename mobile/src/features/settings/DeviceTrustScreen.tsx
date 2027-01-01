import { deviceCheckCode } from "@misty/core/devices/checkCode";
import type { TrustedDeviceRecord } from "@misty/core/devices/deviceTrustTypes";
import {
  Badge,
  Button,
  ConfirmSheet,
  GroupRow,
  Icon,
  Notice,
  RowGroup,
  SectionHeading,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import { useFocusEffect } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Clock,
  Monitor,
  OctagonAlert,
  ShieldAlert,
  ShieldCheck,
  Smartphone,
  Trash2,
} from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { phoneName, phoneWord } from "@/app/shell/thisPhone";
import * as engine from "../../../modules/session";
import { ProofSheet } from "@/features/account/Proof";
import { useDoing } from "@/state/asked";
import { client, useAccount } from "@/state/accountStore";
import { useBots } from "@/state/botStore";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import { useExtensionCache } from "@/state/extensionCache";
import { pendingDevices } from "@/state/pendingDevices";
import { currentApiBase } from "@/state/server";
import { useStore } from "@/state/store";
import type { Pages } from "@/app/shell/pages";
import { SettingsPage } from "./SettingsPage";

/**
 * Device Trust & Safety Controls:
 * - Displays confirmation short code for an unconfirmed phone.
 * - Lets a trusted phone approve (signed with Face ID/passcode) or refuse pending devices.
 * - Provides emergency "Stop all Bots" + Bot-to-Bot safety toggle.
 * - Supports revoking any account device or removing this phone with password re-entry & affected-Bot notice.
 */
export function DeviceTrustScreen({ navigation }: NativeStackScreenProps<Pages, "DeviceTrust">) {
  const forget = useAccount((state) => state.forget);
  const {
    devices,
    confirmations,
    botControls,
    currentDeviceId,
    currentConfirmation,
    problem,
    load,
    requestThisDeviceConfirmation,
    revokeDevice,
    removeThisDevice,
    stopAllBots,
    updateBotControls,
  } = useDeviceTrust();
  const { doing, problem: actionProblem, setProblem, run } = useDoing();

  const [confirmStopAll, setConfirmStopAll] = useState(false);
  const [confirmRemoveSelf, setConfirmRemoveSelf] = useState(false);
  const [revokeTarget, setRevokeTarget] = useState<TrustedDeviceRecord | null>(null);
  const [statusNote, setStatusNote] = useState<string>();

  const [check, setCheck] = useState<string>();
  useEffect(() => {
    void engine.deviceKeys(currentApiBase()).then(
      (keys) => setCheck(deviceCheckCode(keys.userPresentJkt, keys.backgroundJkt)),
      () => undefined,
    );
  }, []);

  useFocusEffect(
    useCallback(() => {
      void load();
    }, [load]),
  );

  const activeDevices = devices.filter((d) => !d.revoked_at);
  const otherDevices = activeDevices.filter((d) => d.device_id !== currentDeviceId);
  const pending = pendingDevices(confirmations);
  const isConfirmed = currentConfirmation?.confirmed ?? true;
  const thisShortCode = currentConfirmation?.shortCode;
  const errorBanner = actionProblem ?? problem;

  const handleRequestCode = () =>
    void run("request-code", async () => {
      await requestThisDeviceConfirmation(phoneName);
    });

  return (
    <SettingsPage title="Device trust" onBack={navigation.goBack}>
      {errorBanner ? (
        <Notice
          tone="error"
          className="mx-3"
          message={errorBanner}
          action={{ label: "Dismiss", onPress: () => setProblem(undefined) }}
        />
      ) : null}
      {statusNote ? (
        <Notice
          className="mx-3"
          message={statusNote}
          action={{ label: "OK", onPress: () => setStatusNote(undefined) }}
        />
      ) : null}

      <View className="mx-3 gap-3 rounded-xl border-[0.5px] border-charcoal-border-strong bg-composer p-3.5">
        <View className="flex-row flex-wrap items-center justify-between gap-2">
          <View className="max-w-full shrink flex-row items-center gap-2">
            {isConfirmed ? (
              <Icon icon={ShieldCheck} color="tone-green" />
            ) : (
              <Icon icon={ShieldAlert} color="tone-amber" />
            )}
            <Text weight="semibold" tone="bright" className="shrink">
              {isConfirmed ? `This ${phoneWord} is trusted` : "Waiting for confirmation"}
            </Text>
          </View>
          <Badge
            label={isConfirmed ? "Confirmed" : "Unconfirmed"}
            tone={isConfirmed ? "green" : "amber"}
          />
        </View>
        {isConfirmed ? (
          <View className="gap-2.5">
            <Text size="meta" tone="muted">
              This {phoneWord} can sign Bot cards, answer approval questions, and confirm new
              devices.
            </Text>
            {check ? (
              <View className="gap-0.5">
                <Text size="meta" tone="muted">
                  A computer shows this check code when it asks whether this {phoneWord} may control
                  it:
                </Text>
                <Text
                  selectable
                  mono
                  tone="bright"
                  weight="medium"
                  accessibilityLabel={[...check].join(" ")}
                >
                  {check}
                </Text>
              </View>
            ) : null}
          </View>
        ) : (
          <View className="gap-3">
            <Text size="meta" tone="muted">
              Confirm this {phoneWord} from one of your already-trusted devices using this code
              before signing Bot cards or raising Bot powers.
            </Text>
            {thisShortCode ? (
              <Text
                selectable
                mono
                tone="bright"
                weight="semibold"
                className="rounded-xl bg-row-hover py-4 text-center text-[28px] tracking-[2px]"
              >
                {thisShortCode}
              </Text>
            ) : (
              <Button
                size="md"
                variant="primary"
                label="Show confirmation code"
                busy={doing === "request-code"}
                onPress={handleRequestCode}
              />
            )}
          </View>
        )}
      </View>

      {pending.length > 0 ? (
        <RowGroup note="A new device can't reach your computers, agents or Bots until you confirm it.">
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
        <SectionHeading title="Bot safety" />
        <RowGroup
          note={
            botControls?.stop_all_bots_at
              ? `Last stopped all Bots on ${new Date(botControls.stop_all_bots_at).toLocaleString()}.`
              : "Stops every Bot on all your computers at once. Each waits until you confirm it again."
          }
        >
          <GroupRow
            icon={OctagonAlert}
            label="Stop all Bots"
            line="Emergency stop across every computer"
            danger
            acts
            onPress={() => setConfirmStopAll(true)}
          />
          {botControls ? (
            <SwitchRow
              label="Allow Bot-to-Bot collaboration"
              line="Lets your Bots ask or delegate to each other"
              on={botControls.bot_to_bot_enabled}
              disabled={Boolean(doing)}
              onChange={(bot_to_bot_enabled) =>
                void run("controls", () => updateBotControls({ bot_to_bot_enabled }))
              }
            />
          ) : null}
        </RowGroup>
      </View>

      <View className="gap-1">
        <SectionHeading title="Account devices" count={activeDevices.length} />
        <RowGroup>
          {otherDevices.map((device) => (
            <GroupRow
              key={device.device_id}
              icon={
                device.platform === "ios" || device.platform === "android" ? Smartphone : Monitor
              }
              label={device.name || device.device_id}
              line={`${device.platform} · ${device.confirmed_at ? "Trusted" : "Pending"}`}
              value="Revoke"
              danger
              acts
              onPress={() => {
                setRevokeTarget(device);
              }}
            />
          ))}
          <GroupRow
            icon={Clock}
            label="24-hour device recovery"
            line="Recover access if you lose your last trusted device"
            onPress={() => navigation.navigate("Recovery")}
          />
          <GroupRow
            icon={Trash2}
            label="Remove this device"
            danger
            acts
            onPress={() => {
              setConfirmRemoveSelf(true);
            }}
          />
        </RowGroup>
      </View>

      <ConfirmSheet
        open={confirmStopAll}
        onClose={() => setConfirmStopAll(false)}
        title="Stop all Bots now?"
        body="Every Bot on all your computers stops. Each waits until you confirm it again."
        confirm="Stop all Bots"
        danger
        onConfirm={async () => {
          await stopAllBots();
          setStatusNote("All Bots are stopped. Open a Bot to confirm it again.");
        }}
      />

      <ProofSheet
        open={Boolean(revokeTarget)}
        onClose={() => {
          setRevokeTarget(null);
        }}
        title={`Revoke ${revokeTarget?.name || "this device"}?`}
        body="Confirm it's you to revoke this device's trust key and sign it out. Any Bots signed by it will require re-signing."
        confirm="Revoke device"
        danger
        onProven={async (proof) => {
          if (!revokeTarget) return;
          const target = revokeTarget;
          const { affectedBotIds } = await revokeDevice(target.device_id, proof);
          useStore.getState().removeComputer(target.device_id);
          useExtensionCache.getState().forgetComputer(target.device_id);
          setRevokeTarget(null);
          await Promise.allSettled([useBots.getState().load()]);
          setStatusNote(
            affectedBotIds.length > 0
              ? `${target.name || "Device"} was revoked. Re-sign ${affectedBotIds.length} affected ${affectedBotIds.length === 1 ? "Bot" : "Bots"} from a trusted device.`
              : `${target.name || "Device"} was revoked and removed from your account.`,
          );
        }}
      />

      <ProofSheet
        open={confirmRemoveSelf}
        onClose={() => {
          setConfirmRemoveSelf(false);
        }}
        title={`Remove this ${phoneWord}?`}
        body={`Confirm it's you to revoke this ${phoneWord}'s trust key. Any Bots signed by this ${phoneWord} will require re-signing, and Misty will sign out here.`}
        confirm="Remove this device"
        danger
        onProven={async (proof) => {
          const { affectedBotIds } = await removeThisDevice(proof);
          await client.signOut();
          const note =
            affectedBotIds.length > 0
              ? `This ${phoneWord} was removed. Re-sign ${affectedBotIds.length} affected ${affectedBotIds.length === 1 ? "Bot" : "Bots"} from another trusted device.`
              : `This ${phoneWord} was removed from your account.`;
          setTimeout(() => forget(note), 250);
        }}
      />
    </SettingsPage>
  );
}
