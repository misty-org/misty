import { openSignInSheet } from "@/features/account";
import { openSettings } from "@/features/settings";

export interface FailedState {
  title: string;
  /** What to do about it, when that isn't trying again. */
  action?: { label: string; run(): void };
}

const twoFactor = { label: "Turn on two-factor", run: () => openSettings("two-factor") };
const signIn = { label: "Sign in", run: () => openSignInSheet("account") };

const states: Record<string, FailedState> = {
  asleep: { title: "This computer can't be reached" },
  gone: { title: "This computer can't be reached" },
  off: { title: "Remote control is off there" },
  remote_control_off: { title: "Remote control is off there" },
  app_closed: { title: "Misty isn't open there" },
  files_off: { title: "Files is off there" },
  device_waiting: { title: "It's waiting for your yes" },
  device_refused: { title: "This device isn't allowed there" },
  two_factor_required: { title: "Two-factor authentication is off", action: twoFactor },
  timeout: { title: "There was no answer" },
  lost: { title: "There was no answer" },
  offline: { title: "You're offline" },
  signed_out: { title: "You're signed out", action: signIn },
  invalid_proof: { title: "Sign in again", action: signIn },
  op_not_allowed: { title: "Misty is out of date there" },
  unsupported: { title: "Misty is out of date there" },
};

/** The title and the one action for a code another computer answered with. */
export const failedState = (code: string | undefined): FailedState | undefined =>
  code && Object.hasOwn(states, code) ? states[code] : undefined;
