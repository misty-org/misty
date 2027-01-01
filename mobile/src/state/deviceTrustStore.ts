import { confirmProblems } from "@misty/core/devices/confirmProblems";
import { createDeviceTrustApi } from "@misty/core/devices/deviceTrustApi";
import type {
  AccountBotControls,
  AccountRecoveryRequest,
  DeviceConfirmationRequest,
  DevicePlatform,
  TrustedDeviceRecord,
} from "@misty/core/devices/deviceTrustTypes";
import {
  DOMAIN_DEVICE_CONFIRM,
  DOMAIN_DEVICE_REVOKE,
  deviceConfirmSignPayload,
  deviceRevokeSignPayload,
} from "@misty/core/devices/signedRecords";
import { hostTransport } from "@misty/agent-kit/host/hostRequests";
import { Platform } from "react-native";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { phoneName, phoneWord } from "@/app/shell/thisPhone";
import * as engine from "../../modules/session";
import type { Proof } from "./accountTypes";
import { client, useAccount } from "./accountStore";
import { reasonOf } from "./reason";
import { keptOnPhone } from "./kept";
import { requirePresenceStepUp, signWithPresence } from "./presenceLock";
import { currentApiBase, server, ServerError } from "./server";

export const deviceTrustApi = createDeviceTrustApi(server);

export type CurrentDeviceConfirmationState = {
  confirmed: boolean;
  confirmation: DeviceConfirmationRequest | null;
  shortCode: string | null;
};

type DeviceTrustStore = {
  devices: TrustedDeviceRecord[];
  confirmations: DeviceConfirmationRequest[];
  recoveries: AccountRecoveryRequest[];
  botControls: AccountBotControls | null;
  currentDeviceId: string | null;
  currentConfirmation: CurrentDeviceConfirmationState | null;
  loaded: boolean;
  problem?: string;
  load: () => Promise<void>;
  loadCurrentConfirmation: () => Promise<CurrentDeviceConfirmationState>;
  requestThisDeviceConfirmation: (deviceName: string) => Promise<CurrentDeviceConfirmationState>;
  approveConfirmation: (confirmation: DeviceConfirmationRequest, shortCode: string) => Promise<void>;
  refuseConfirmation: (confirmationId: string) => Promise<void>;
  /** With the password, or with what Google proved for an account without one. */
  revokeDevice: (deviceId: string, proof: string | Proof) => Promise<{ affectedBotIds: string[] }>;
  removeThisDevice: (proof: string | Proof) => Promise<{ affectedBotIds: string[] }>;
  stopAllBots: () => Promise<AccountBotControls>;
  updateBotControls: (patch: { bot_to_bot_enabled?: boolean; global_daily_minutes_limit?: number }) => Promise<void>;
  startRecovery: (backupCode: string, deviceName: string) => Promise<AccountRecoveryRequest>;
  completeRecovery: (recoveryId: string) => Promise<AccountRecoveryRequest>;
  cancelRecovery: (recoveryId: string) => Promise<AccountRecoveryRequest>;
};

const currentPlatform = (): DevicePlatform => (Platform.OS === "android" ? "android" : "ios");

/** How the server takes it, or nothing when none was given. */
function provenBy(proof: string | Proof) {
  if (typeof proof !== "string" && "googleToken" in proof) return { reauthentication_token: proof.googleToken };
  const password = (typeof proof === "string" ? proof : proof.password).trim();
  return password ? { password } : undefined;
}

export const useDeviceTrust = create<DeviceTrustStore>()(
  persist(
    (set, get) => ({
      devices: [],
      confirmations: [],
      recoveries: [],
      botControls: null,
      currentDeviceId: null,
      currentConfirmation: null,
      loaded: false,
      problem: undefined,

      load: async () => {
        set({ problem: undefined });
        // A phone that isn't confirmed yet may read only what gets it confirmed.
        if (useAccount.getState().unconfirmed) {
          try {
            const [recoveries] = await Promise.all([deviceTrustApi.listRecoveryRequests(), get().loadCurrentConfirmation()]);
            set({ recoveries, loaded: true });
          } catch (reason) {
            set({ problem: reasonOf(reason) });
          }
          return;
        }
        try {
          const [devices, confirmations, recoveries, botControls, identity, current] = await Promise.all([
            deviceTrustApi.listDevices(),
            deviceTrustApi.listConfirmations().catch(() => [] as DeviceConfirmationRequest[]),
            deviceTrustApi.listRecoveryRequests().catch(() => [] as AccountRecoveryRequest[]),
            deviceTrustApi.getBotControls().catch(() => null),
            engine.hasEngine ? engine.deviceIdentity(currentApiBase()).catch(() => null) : Promise.resolve(null),
            get().loadCurrentConfirmation().catch(() => null),
          ]);
          set({
            devices,
            confirmations,
            recoveries,
            botControls,
            currentDeviceId: identity?.deviceId ?? get().currentDeviceId,
            currentConfirmation: current ?? get().currentConfirmation,
            loaded: true,
            problem: undefined,
          });
        } catch (reason) {
          set({ problem: reasonOf(reason) });
        }
      },

      loadCurrentConfirmation: async () => {
        const res = await server<{
          confirmed: boolean;
          confirmation?: DeviceConfirmationRequest | null;
          short_code?: string;
        }>("/me/device-confirmations/current");
        const state: CurrentDeviceConfirmationState = {
          confirmed: Boolean(res.confirmed),
          confirmation: res.confirmation ?? null,
          shortCode: res.short_code ?? res.confirmation?.short_code ?? null,
        };
        set({ currentConfirmation: state });
        return state;
      },

      requestThisDeviceConfirmation: async (deviceName) => {
        const keys = await engine.deviceKeys(currentApiBase());
        const res = await server<{
          confirmed: boolean;
          confirmation: DeviceConfirmationRequest;
          short_code?: string;
        }>("/me/device-confirmations/current", {
          method: "POST",
          body: JSON.stringify({
            device_id: keys.deviceId,
            name: deviceName.trim() || phoneName,
            platform: currentPlatform(),
            user_present_jkt: keys.userPresentJkt,
            user_present_jwk: keys.userPresentJwk,
            background_jkt: keys.backgroundJkt,
            background_jwk: keys.backgroundJwk,
          }),
        });
        const state: CurrentDeviceConfirmationState = {
          confirmed: Boolean(res.confirmed),
          confirmation: res.confirmation,
          shortCode: res.short_code ?? res.confirmation.short_code ?? null,
        };
        set({ currentDeviceId: keys.deviceId, currentConfirmation: state });
        return state;
      },

      approveConfirmation: async (confirmation, shortCode) => {
        const rec = confirmation as DeviceConfirmationRequest & {
          user_present_jkt?: string;
          background_jkt?: string;
        };
        const payload = deviceConfirmSignPayload({
          confirmationId: confirmation.id,
          targetDeviceId: confirmation.target_device_id,
          userPresentJkt: rec.user_present_jkt ?? "",
          backgroundJkt: rec.background_jkt ?? "",
        });
        const signed = await signWithPresence(
          DOMAIN_DEVICE_CONFIRM,
          payload,
          1,
          `Confirm ${confirmation.target_name || "new device"} on your account`,
        );
        await deviceTrustApi
          .confirmDevice(confirmation.id, {
            short_code: shortCode.trim().toUpperCase(),
            signed_note: signed.signature,
          })
          .catch((reason: unknown) => {
            const why = reason instanceof ServerError && reason.code ? confirmProblems[reason.code] : undefined;
            throw why ? new Error(why) : reason;
          });
        await get().load();
      },

      refuseConfirmation: async (confirmationId) => {
        await deviceTrustApi.refuseDevice(confirmationId);
        await get().load();
      },

      revokeDevice: async (deviceId, proof) => {
        const proven = provenBy(proof);
        if (!proven) {
          throw new Error("Enter your password to revoke this device.");
        }
        const signed = await signWithPresence(
          DOMAIN_DEVICE_REVOKE,
          deviceRevokeSignPayload(deviceId),
          1,
          "Revoke and remove this device from your account",
        );
        const res = await server<{ affected_bot_ids?: string[] }>(
          `/me/devices/${encodeURIComponent(deviceId)}`,
          {
            method: "DELETE",
            body: JSON.stringify({
              ...proven,
              signed_note: signed.signature,
            }),
          },
        );
        await get().load();
        return { affectedBotIds: res?.affected_bot_ids ?? [] };
      },

      removeThisDevice: async (proof) => {
        const proven = provenBy(proof);
        if (!proven) {
          throw new Error("Enter your password to remove this device.");
        }
        const identity = await engine.deviceIdentity(currentApiBase());
        const deviceId = identity.deviceId;
        const signed = await signWithPresence(
          DOMAIN_DEVICE_REVOKE,
          deviceRevokeSignPayload(deviceId),
          1,
          `Remove this ${phoneWord} from your Misty account`,
        );
        const res = await server<{ affected_bot_ids?: string[] }>(
          `/me/devices/${encodeURIComponent(deviceId)}`,
          {
            method: "DELETE",
            body: JSON.stringify({
              ...proven,
              signed_note: signed.signature,
            }),
          },
        );
        return { affectedBotIds: res?.affected_bot_ids ?? [] };
      },

      stopAllBots: async () => {
        await requirePresenceStepUp("Stop all running Bots immediately");
        const controls = await deviceTrustApi.stopAllBots();
        set({ botControls: controls });
        const onlineComputers = get().devices.filter(
          (device) =>
            (device.platform === "macos" || device.platform === "windows" || device.platform === "linux") &&
            device.host_online &&
            !device.revoked_at,
        );
        await Promise.allSettled(
          onlineComputers.map((device) => hostTransport().request(device.device_id, "bot.stop_all", {})),
        );
        return controls;
      },

      updateBotControls: async (patch) => {
        await requirePresenceStepUp("Update global Bot safety controls");
        const controls = await deviceTrustApi.updateBotControls(patch);
        set({ botControls: controls });
      },

      startRecovery: async (backupCode, deviceName) => {
        const keys = await engine.deviceKeys(currentApiBase());
        const res = await server<{ recovery?: AccountRecoveryRequest } & AccountRecoveryRequest>("/me/recovery", {
          method: "POST",
          body: JSON.stringify({
            backup_code: backupCode.trim(),
            device_id: keys.deviceId,
            name: deviceName.trim() || phoneName,
            platform: currentPlatform(),
            user_present_jkt: keys.userPresentJkt,
            user_present_jwk: keys.userPresentJwk,
            background_jkt: keys.backgroundJkt,
            background_jwk: keys.backgroundJwk,
          }),
        });
        const recovery = res.recovery ?? res;
        await get().load();
        return recovery;
      },

      completeRecovery: async (recoveryId) => {
        await requirePresenceStepUp("Complete 24-hour device recovery");
        const res = await server<{ recovery?: AccountRecoveryRequest } & AccountRecoveryRequest>(
          `/me/recovery/${encodeURIComponent(recoveryId)}/complete`,
          { method: "POST", body: JSON.stringify({}) },
        );
        const recovery = res.recovery ?? res;
        await client.lookConfirmed();
        await get().load();
        return recovery;
      },

      cancelRecovery: async (recoveryId) => {
        const res = await server<{ recovery?: AccountRecoveryRequest } & AccountRecoveryRequest>(
          `/me/recovery/${encodeURIComponent(recoveryId)}/cancel`,
          { method: "POST", body: JSON.stringify({}) },
        );
        const recovery = res.recovery ?? res;
        await get().load();
        return recovery;
      },
    }),
    {
      name: "device-trust",
      storage: keptOnPhone(),
      partialize: ({ devices, botControls, currentDeviceId }) => ({
        devices,
        botControls,
        currentDeviceId,
      }),
    },
  ),
);
