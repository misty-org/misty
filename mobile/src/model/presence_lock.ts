import type { AppStateStatus } from "react-native";
import { create } from "zustand";
import * as engine from "../../modules/session";
import { apiOf } from "./servers";
import { useAccount } from "./account_store";

/** Lock Misty when returning to foreground after more than 3 minutes away. */
export const INACTIVITY_LOCK_MS = 3 * 60 * 1000;

type PresenceLockState = {
  locked: boolean;
  unlocking: boolean;
  backgroundedAt: number | null;
  error?: string;
  onAppStateChange: (nextState: AppStateStatus, signedIn: boolean, now?: number) => void;
  unlock: () => Promise<boolean>;
  lockNow: () => void;
  reset: () => void;
};

/**
 * Stolen-phone inactivity lock and Face ID / Touch ID / passcode step-up verification.
 * Locks the app when returning after >3 minutes away, and gates actions visible to other people.
 */
export const usePresenceLock = create<PresenceLockState>((set, get) => ({
  locked: false,
  unlocking: false,
  backgroundedAt: null,
  error: undefined,

  onAppStateChange: (nextState, signedIn, now = Date.now()) => {
    if (!signedIn) {
      if (get().locked || get().backgroundedAt !== null) {
        set({ locked: false, backgroundedAt: null, error: undefined });
      }
      return;
    }
    if (nextState === "background" || nextState === "inactive") {
      if (get().backgroundedAt === null) {
        set({ backgroundedAt: now });
      }
      return;
    }
    if (nextState === "active") {
      const awaySince = get().backgroundedAt;
      if (awaySince !== null && now - awaySince > INACTIVITY_LOCK_MS) {
        set({ locked: true, backgroundedAt: null, error: undefined });
      } else {
        set({ backgroundedAt: null });
      }
    }
  },

  unlock: async () => {
    if (get().unlocking) return false;
    set({ unlocking: true, error: undefined });
    try {
      const verified = await engine.authenticateUserPresence("Unlock Misty");
      if (!verified) {
        set({ unlocking: false, error: "Authentication was not completed." });
        return false;
      }
      set({ locked: false, unlocking: false, backgroundedAt: null, error: undefined });
      return true;
    } catch (reason) {
      const message = reason instanceof Error && reason.message ? reason.message : "Could not unlock Misty.";
      set({ unlocking: false, error: message });
      return false;
    }
  },

  lockNow: () => set({ locked: true, error: undefined }),

  reset: () => set({ locked: false, unlocking: false, backgroundedAt: null, error: undefined }),
}));

/**
 * Requires Face ID / Touch ID / passcode confirmation before performing an action visible to other
 * people (posting messages, pushing code, confirming a device, or
 * raising a Bot's powers).
 */
export async function requirePresenceStepUp(reason: string): Promise<void> {
  const verified = await engine.authenticateUserPresence(reason);
  if (!verified) {
    throw new Error("Confirmation was canceled.");
  }
}

/**
 * Signs a domain-separated `misty-record+jwt` with Face ID / Touch ID / passcode confirmation
 * against the active server's origin.
 */
export async function signWithPresence(
  domain: string,
  payloadJson: string,
  version: number,
  reason: string,
): Promise<engine.SignedRecordResult> {
  const base = apiOf(useAccount.getState().server);
  return engine.signRecordWithPresence(base, domain, payloadJson, version, reason);
}

/** Signs a record without asking the person, for a change that gives nobody more than they had. */
export const signQuietly = (domain: string, payloadJson: string, version: number): Promise<engine.SignedRecordResult> =>
  engine.signRecord(apiOf(useAccount.getState().server), domain, payloadJson, version);
