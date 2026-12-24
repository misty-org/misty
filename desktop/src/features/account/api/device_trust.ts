import { createDeviceTrustApi, type RemoveDeviceInput } from "@misty/work/devices/device_trust_api";
import type {
  DeviceConfirmationRequest,
  DevicePlatform,
} from "@misty/work/devices/device_trust_types";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { APIRequestError } from "@/api/client/errors";
import { apiRequest } from "@/api/client/request";
import { signingInRequest } from "./api";
import { AccountAPIError } from "./responses";

export interface CurrentDeviceConfirmationResponse {
  confirmed: boolean;
  confirmation?: DeviceConfirmationRequest | null;
  short_code?: string;
}

export interface RemoveDeviceResult {
  device_id: string;
  signed_out: boolean;
  affected_bot_ids: string[];
  refused_queue_count: number;
}

export interface OwnerBotTrustSummary {
  id: string;
  name: string;
  default_device_id: string;
  usual_space_id?: string;
  provider?: string;
  model?: string;
  instructions?: string;
  permission_mode?: string;
  card_version: number;
  card_json?: Record<string, unknown>;
  signed_by_device_id?: string;
  requires_reconfirm?: boolean;
  revision: number;
}

async function deviceRequest<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  const deviceHeaders = await readDeviceHeaders();
  for (const [key, value] of Object.entries(deviceHeaders)) {
    if (!headers.has(key)) headers.set(key, value);
  }
  return apiRequest<T>(path, { ...init, headers });
}

const baseApi = createDeviceTrustApi(deviceRequest);

export function isDeviceConfirmationRequiredError(error: unknown): boolean {
  if (error instanceof APIRequestError) {
    return error.code === "device_confirmation_required";
  }
  if (error instanceof AccountAPIError) {
    return error.code === "device_confirmation_required";
  }
  if (error && typeof error === "object" && "code" in error) {
    return (error as { code?: unknown }).code === "device_confirmation_required";
  }
  return false;
}

type TrustRequest = <T>(path: string, init?: RequestInit) => Promise<T>;

export interface ThisDeviceKeys {
  device_id: string;
  name: string;
  platform: DevicePlatform;
  user_present_jkt: string;
  user_present_jwk: Record<string, unknown>;
  background_jkt?: string;
  background_jwk?: Record<string, unknown>;
}

const thisDeviceApi = (request: TrustRequest) => ({
  getCurrentConfirmation: () =>
    request<CurrentDeviceConfirmationResponse>("/me/device-confirmations/current"),

  requestCurrentConfirmation: (input: ThisDeviceKeys) =>
    request<CurrentDeviceConfirmationResponse>("/me/device-confirmations/current", {
      method: "POST",
      body: JSON.stringify(input),
    }),
});

const signingIn: TrustRequest = (path, init) => signingInRequest(path, init);

/** What a computer may use while it signs in: only what gets it confirmed. */
export const signingInTrustAPI = {
  ...createDeviceTrustApi(signingIn),
  ...thisDeviceApi(signingIn),
};

export const deviceTrustAPI = {
  ...baseApi,
  ...thisDeviceApi(deviceRequest),

  removeDeviceWithResult: (
    deviceId: string,
    input: RemoveDeviceInput,
  ): Promise<RemoveDeviceResult> =>
    deviceRequest<RemoveDeviceResult>(`/me/devices/${encodeURIComponent(deviceId)}`, {
      method: "DELETE",
      body: JSON.stringify(input),
    }),

  listOwnerBots: async (): Promise<OwnerBotTrustSummary[]> => {
    const res = await deviceRequest<{ bots?: OwnerBotTrustSummary[] }>("/me/bots");
    return res.bots ?? [];
  },

  resignOwnerBot: (input: {
    id: string;
    name: string;
    default_device_id: string;
    card_version: number;
    card_json: Record<string, unknown>;
    card_signature: string;
    signed_by_device_id: string;
    requires_reconfirm: boolean;
    expected_revision: number;
  }): Promise<OwnerBotTrustSummary> =>
    deviceRequest<OwnerBotTrustSummary>("/me/bots", {
      method: "PUT",
      body: JSON.stringify(input),
    }),
};
