import { readDeviceHeaders } from "@api/client/deviceHeaders";
import { apiRequest } from "@api/client/request";

export { pairVerificationDigits } from "@misty/core/devices/pairVerification";

export interface PhonePairingOffer {
  id: string;
  code: string;
  pairing_url: string;
  expires_in: number;
  expires_at: string;
}

export interface PhonePairingClaim {
  confirmation_id: string;
  target_device_id: string;
  target_name: string;
  target_platform: "ios" | "android" | string;
  user_present_jkt: string;
  background_jkt: string;
  claimed_at: string;
  claim_expires_at: string;
}

export type PhonePairingState =
  | "waiting"
  | "claimed"
  | "approved"
  | "refused"
  | "expired"
  | "superseded";

export interface PhonePairingStatus {
  id: string;
  state: PhonePairingState;
  expires_at: string;
  claim?: PhonePairingClaim;
}

export interface PhonePairingApproveResponse {
  state: "approved";
  confirmed: boolean;
}

export interface PhonePairingRefuseResponse {
  state: "refused";
}

async function pairingRequest<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  const deviceHeaders = await readDeviceHeaders();
  for (const [key, value] of Object.entries(deviceHeaders)) {
    if (!headers.has(key)) headers.set(key, value);
  }
  return apiRequest<T>(path, { ...init, headers });
}

export const phonePairingAPI = {
  start: () =>
    pairingRequest<PhonePairingOffer>("/auth/device/pair", {
      method: "POST",
    }),

  status: (offerId: string, signal?: AbortSignal) =>
    pairingRequest<PhonePairingStatus>(`/auth/device/pair/${encodeURIComponent(offerId)}`, {
      signal,
    }),

  approve: (offerId: string, input: { signed_note?: string }) =>
    pairingRequest<PhonePairingApproveResponse>(
      `/auth/device/pair/${encodeURIComponent(offerId)}/approve`,
      {
        method: "POST",
        body: JSON.stringify(input),
      },
    ),

  refuse: (offerId: string) =>
    pairingRequest<PhonePairingRefuseResponse>(
      `/auth/device/pair/${encodeURIComponent(offerId)}/refuse`,
      {
        method: "POST",
      },
    ),
};
