import type { ServerRequest } from "../conversation/conversations_api";
import { trustedDevice, type DeviceRow } from "./device_rows";
import type {
  AccountBotControls,
  AccountRecoveryRequest,
  DeviceConfirmationRequest,
  DevicePlatform,
  TrustedDeviceRecord,
} from "./device_trust_types";

export interface DeviceRevocationRecord {
  device_id: string;
  revoked_by_device_id: string;
  signed_note: string;
  revoked_at: string;
}

export interface CreateDeviceConfirmationInput {
  target_device_id: string;
  target_name: string;
  target_platform: DevicePlatform;
  user_present_jkt: string;
  user_present_jwk: Record<string, unknown>;
  background_jkt?: string;
  background_jwk?: Record<string, unknown>;
}

export interface ConfirmDeviceInput {
  short_code?: string;
  signed_note: string;
}

export interface StartRecoveryInput {
  backup_code: string;
  device_id: string;
  name: string;
  platform: DevicePlatform;
  user_present_jkt: string;
  user_present_jwk: Record<string, unknown>;
  background_jkt?: string;
  background_jwk?: Record<string, unknown>;
}

export interface RemoveDeviceInput {
  password?: string;
  reauthentication_token?: string;
  signed_note?: string;
}

export interface UpdateBotControlsInput {
  bot_to_bot_enabled?: boolean;
  global_daily_minutes_limit?: number;
}

const send = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

type ConfirmationEnvelope =
  | DeviceConfirmationRequest
  | { confirmation?: DeviceConfirmationRequest | null; short_code?: string };

type RecoveryEnvelope = AccountRecoveryRequest | { recovery?: AccountRecoveryRequest | null };

function unwrapConfirmation(res: ConfirmationEnvelope): DeviceConfirmationRequest {
  if (res && typeof res === "object" && "confirmation" in res && res.confirmation) {
    return {
      ...res.confirmation,
      ...(res.short_code !== undefined ? { short_code: res.short_code } : {}),
    };
  }
  return res as DeviceConfirmationRequest;
}

function unwrapRecovery(res: RecoveryEnvelope): AccountRecoveryRequest {
  if (res && typeof res === "object" && "recovery" in res && res.recovery) {
    return res.recovery;
  }
  return res as AccountRecoveryRequest;
}

export function createDeviceTrustApi(request: ServerRequest) {
  return {
    listDevices: async (): Promise<TrustedDeviceRecord[]> => {
      const res = await request<{ devices?: DeviceRow[] }>("/me/devices");
      return (res.devices ?? []).map(trustedDevice);
    },

    listConfirmations: async (): Promise<DeviceConfirmationRequest[]> => {
      const res = await request<{ confirmations?: DeviceConfirmationRequest[] }>(
        "/me/devices/confirmations",
      );
      return res.confirmations ?? [];
    },

    createConfirmation: async (
      input: CreateDeviceConfirmationInput,
    ): Promise<DeviceConfirmationRequest> =>
      unwrapConfirmation(
        await request<ConfirmationEnvelope>("/me/devices/confirmations", send("POST", input)),
      ),

    confirmDevice: async (
      confirmationId: string,
      input: ConfirmDeviceInput,
    ): Promise<DeviceConfirmationRequest> =>
      unwrapConfirmation(
        await request<ConfirmationEnvelope>(
          `/me/devices/confirmations/${encodeURIComponent(confirmationId)}/confirm`,
          send("POST", input),
        ),
      ),

    refuseDevice: async (confirmationId: string): Promise<DeviceConfirmationRequest> =>
      unwrapConfirmation(
        await request<ConfirmationEnvelope>(
          `/me/devices/confirmations/${encodeURIComponent(confirmationId)}/refuse`,
          send("POST", {}),
        ),
      ),

    listRevocations: async (): Promise<DeviceRevocationRecord[]> => {
      const res = await request<{ revocations?: DeviceRevocationRecord[] }>(
        "/me/devices/revocations",
      );
      return res.revocations ?? [];
    },

    revokeDevice: (
      deviceId: string,
      input: { signed_note: string; password?: string; reauthentication_token?: string },
    ): Promise<DeviceRevocationRecord> =>
      request<DeviceRevocationRecord>(
        `/me/devices/${encodeURIComponent(deviceId)}/revoke`,
        send("POST", {
          signed_note: input.signed_note,
          ...(input.password !== undefined ? { password: input.password } : {}),
          ...(input.reauthentication_token !== undefined
            ? { reauthentication_token: input.reauthentication_token }
            : {}),
        }),
      ),

    removeDevice: (deviceId: string, input?: RemoveDeviceInput): Promise<void> =>
      request<void>(
        `/me/devices/${encodeURIComponent(deviceId)}`,
        input ? send("DELETE", input) : { method: "DELETE" },
      ),

    getBotControls: (): Promise<AccountBotControls> =>
      request<AccountBotControls>("/me/bot-controls"),

    updateBotControls: (patch: UpdateBotControlsInput): Promise<AccountBotControls> =>
      request<AccountBotControls>("/me/bot-controls", send("PATCH", patch)),

    stopAllBots: (): Promise<AccountBotControls> =>
      request<AccountBotControls>("/me/bot-controls/stop-all", send("POST", {})),

    listRecoveryRequests: async (): Promise<AccountRecoveryRequest[]> => {
      const res = await request<{
        recoveries?: AccountRecoveryRequest[];
        requests?: AccountRecoveryRequest[];
      }>("/me/recovery");
      return res.recoveries ?? res.requests ?? [];
    },

    startRecovery: async (input: StartRecoveryInput): Promise<AccountRecoveryRequest> =>
      unwrapRecovery(await request<RecoveryEnvelope>("/me/recovery", send("POST", input))),

    completeRecovery: async (recoveryId: string): Promise<AccountRecoveryRequest> =>
      unwrapRecovery(
        await request<RecoveryEnvelope>(
          `/me/recovery/${encodeURIComponent(recoveryId)}/complete`,
          send("POST", {}),
        ),
      ),

    cancelRecovery: async (recoveryId: string): Promise<AccountRecoveryRequest> =>
      unwrapRecovery(
        await request<RecoveryEnvelope>(
          `/me/recovery/${encodeURIComponent(recoveryId)}/cancel`,
          send("POST", {}),
        ),
      ),
  };
}

export type DeviceTrustApi = ReturnType<typeof createDeviceTrustApi>;
