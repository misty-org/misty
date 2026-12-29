import type { DevicePlatform } from "@misty/work/devices/device_trust_types";
import { create } from "zustand";
import { readDeviceHeaders } from "@/api/client/device_headers";
import {
  deviceTrustAPI,
  signingInTrustAPI,
  isDeviceConfirmationRequiredError,
  type CurrentDeviceConfirmationResponse,
} from "@/features/account/api/device_trust";
import { agentControlPort, readLocalDeviceKeys } from "@/shared/lib/agent_control_port";
import { desktopOs } from "@/shared/platform/desktop_os";

const lookAgainMs = 3000;

interface ThisDeviceState {
  /** Set while another device of the account has yet to confirm this one. */
  waiting: { accountId: string; code: string; cancel: () => void } | null;
}

export const useThisDevice = create<ThisDeviceState>(() => ({ waiting: null }));

export class DeviceNotConfirmedError extends Error {
  name = "DeviceNotConfirmedError";
}

function platform(): DevicePlatform {
  const os = desktopOs().toLowerCase();
  return os === "windows" || os === "linux" ? os : "macos";
}

/** Tells the server which keys this computer signs with. A confirmed one is just known better afterwards. */
async function introduce(
  accountId: string,
  api: Pick<typeof deviceTrustAPI, "requestCurrentConfirmation">,
): Promise<CurrentDeviceConfirmationResponse> {
  const [keys, headers] = await Promise.all([readLocalDeviceKeys(accountId), readDeviceHeaders()]);
  const name = decodeURIComponent(headers["X-Misty-Device-Name"] ?? "");
  return api.requestCurrentConfirmation({
    device_id: keys.deviceId,
    user_present_jkt: keys.userPresentJkt,
    user_present_jwk: keys.userPresentJwk,
    background_jkt: keys.backgroundJkt,
    background_jwk: keys.backgroundJwk,
    name: name || "Computer",
    platform: platform(),
  });
}

/**
 * Nothing of the account can be read until another of its devices confirms this one, so this waits
 * for as long as that takes. Answers whether it had to.
 */
async function settle(
  accountId: string,
  api: Pick<typeof deviceTrustAPI, "requestCurrentConfirmation" | "getCurrentConfirmation">,
): Promise<boolean> {
  if (!agentControlPort.maybe()) return false;
  let canceled = false;
  let wake: () => void = () => undefined;
  const cancel = () => {
    canceled = true;
    wake();
  };
  const refused = (message: string) => new DeviceNotConfirmedError(message);
  try {
    let given = await introduce(accountId, api).catch((reason: unknown) => {
      // The server won't have this computer as it is, so the sign-in it just gave ends too.
      const { status, message } = (reason ?? {}) as { status?: unknown; message?: string };
      throw status === 409 ? refused(message || "This computer couldn't be confirmed.") : reason;
    });
    const waited = !given.confirmed;
    while (!given.confirmed) {
      const code = given.short_code ?? "";
      const expires = Date.parse(given.confirmation?.expires_at ?? "");
      if (!code || Number.isNaN(expires)) throw refused("This computer couldn't be confirmed.");
      useThisDevice.setState({ waiting: { accountId, code, cancel } });
      let now: CurrentDeviceConfirmationResponse = given;
      while (!now.confirmed && Date.now() < expires) {
        await new Promise<void>((resolve) => {
          const timer = setTimeout(resolve, lookAgainMs);
          wake = () => {
            clearTimeout(timer);
            resolve();
          };
        });
        if (canceled) throw refused("This computer wasn't confirmed, so it isn't signed in.");
        // A lost connection only means looking again. A refused device has no session anymore.
        const answer = await api.getCurrentConfirmation().catch((reason: unknown) => {
          const status = (reason as { status?: unknown } | null)?.status;
          if (status === 401 || isDeviceConfirmationRequiredError(reason))
            throw refused("Your other device refused this computer, so it isn't signed in.");
          return null;
        });
        if (answer?.confirmation?.state === "refused")
          throw refused("Your other device refused this computer, so it isn't signed in.");
        if (answer) now = answer;
      }
      given = now.confirmed ? now : await introduce(accountId, api);
    }
    return waited;
  } finally {
    useThisDevice.setState({ waiting: null });
  }
}

/** Right after a sign-in, which ends when this computer isn't confirmed. */
export async function confirmThisDevice(accountId: string): Promise<void> {
  await settle(accountId, signingInTrustAPI);
}

/**
 * Once per start: a computer that was confirmed before it had keys gives them now, and one that was
 * closed before it was confirmed goes on waiting. Answers whether it waited.
 */
export function registerThisDevice(accountId: string): Promise<boolean> {
  return settle(accountId, deviceTrustAPI);
}
