import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { create } from "zustand";
import { accountAPI } from "@/features/account";
import { useUserStore } from "@/features/account/core";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  buddyControls,
  type BuddyChat,
  type BuddyConfigPatch,
  type BuddyPermissions,
  type BuddySnapshot,
} from "./buddyControlsHelpers";

export const DEFAULT_BUDDY_NAME = "Buddy";
const MAX_BUDDY_NAME_LENGTH = 40;

export type BuddyShown = Pick<
  BuddySnapshot,
  | "visible"
  | "name"
  | "busy"
  | "listening"
  | "mode"
  | "engineId"
  | "chat"
  | "availableEngines"
  | "driveConsent"
  | "privateMode"
  | "speakReplies"
  | "voiceAvailable"
  | "permissions"
>;

const idlePermissions: BuddyPermissions = {
  accessibility: true,
  screenRecording: true,
  microphone: "granted",
  osPermissionsRequired: false,
};

const idle: BuddyShown = {
  visible: false,
  name: "",
  busy: false,
  listening: false,
  mode: "background",
  engineId: "",
  chat: { account: "", id: "", engine: "" },
  availableEngines: [],
  driveConsent: false,
  privateMode: false,
  speakReplies: false,
  voiceAvailable: false,
  permissions: idlePermissions,
};

/** One copy for the bottom bar's button and the panel's controls, so they never disagree. */
const useBuddyStore = create<{ state: BuddyShown; permissions: BuddyPermissions }>(() => ({
  state: idle,
  permissions: idlePermissions,
}));

const setPermissions = (permissions: BuddyPermissions) => useBuddyStore.setState({ permissions });
const applyBuddy = (next: BuddySnapshot) =>
  useBuddyStore.setState({ state: next, permissions: next.permissions });

/** Shown at once. Where the desktop app has no Buddy on screen, this window's copy is all there is. */
function change(patch: BuddyConfigPatch, shown: Pick<BuddyShown, "chat" | "engineId">) {
  useBuddyStore.setState(({ state }) => ({ state: { ...state, ...shown } }));
  if (!hasTauriInternals()) return;
  void buddyControls
    .setConfig(patch)
    .then(applyBuddy)
    .catch(() => undefined);
}

/** Opens a chat of Buddy's, in its panel and on screen. The next message starts a new one when it has no ID. */
export function showBuddyChat(chat: BuddyChat) {
  const { engineId } = useBuddyStore.getState().state;
  change({ chat }, { chat, engineId: chat.engine || engineId });
}

/** Picks the agent behind Buddy. A chat stays with the agent it began with, so another one starts a new chat. */
export function pickBuddyEngine(engineId: string) {
  const { chat } = useBuddyStore.getState().state;
  change(
    { engineId },
    { engineId, chat: chat.engine === engineId ? chat : { ...chat, id: "", engine: "" } },
  );
}

/** Calls back with Buddy as it is now and each time it changes, until it is stopped. */
export function followBuddy(onState: (state: BuddySnapshot) => void): () => void {
  if (!hasTauriInternals()) return () => undefined;
  let current = true;
  void buddyControls
    .state()
    .then((next) => {
      if (current) onState(next);
    })
    .catch(() => undefined);
  const stop = listen<BuddySnapshot>("misty://buddy-state", (event) => {
    if (current) onState(event.payload);
  });
  return () => {
    current = false;
    void stop.then((off) => off()).catch(() => undefined);
  };
}

/** Buddy as the desktop app reports it, kept current while the caller is on screen. */
export function useBuddyState() {
  const state = useBuddyStore((store) => store.state);
  const permissions = useBuddyStore((store) => store.permissions);

  useEffect(() => followBuddy(applyBuddy), []);

  return { state, permissions, setPermissions, applyBuddy };
}

export function normalizeBuddyName(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  if ([...trimmed].length > MAX_BUDDY_NAME_LENGTH || /[\p{Cc}]/u.test(trimmed)) {
    throw new Error("Name must be 40 characters or fewer without control characters.");
  }
  return trimmed;
}

export function buddyDisplayName(stored?: string | null): string {
  const trimmed = stored?.trim();
  return trimmed ? trimmed : DEFAULT_BUDDY_NAME;
}

/** Saves Buddy's custom name on the server (when signed in) and syncs it to local Buddy windows. */
export async function renameBuddy(raw: string): Promise<string> {
  const normalized = normalizeBuddyName(raw);
  const signedIn = Boolean(useUserStore.getState().me);
  let savedName = normalized;
  if (signedIn) {
    const response = await accountAPI.updateBuddyName(normalized);
    savedName = response.buddy_name ?? normalized;
    useUserStore.getState().patchMe({ buddy_name: savedName });
  }
  useBuddyStore.setState(({ state }) => ({ state: { ...state, name: savedName } }));
  if (hasTauriInternals()) {
    void buddyControls
      .setConfig({ name: savedName })
      .then(applyBuddy)
      .catch(() => undefined);
  }
  return savedName;
}

/** Buddy's current display name, preferring the server-stored account name and keeping native windows in sync. */
export function useBuddyName(): string {
  const serverName = useUserStore((store) => store.me?.buddy_name);
  const localName = useBuddyStore((store) => store.state.name);

  useEffect(() => followBuddy(applyBuddy), []);

  useEffect(() => {
    if (typeof serverName !== "string") return;
    if ((localName ?? "") === serverName) return;
    useBuddyStore.setState(({ state }) => ({ state: { ...state, name: serverName } }));
    if (!hasTauriInternals()) return;
    void buddyControls
      .setConfig({ name: serverName })
      .then(applyBuddy)
      .catch(() => undefined);
  }, [serverName, localName]);

  return buddyDisplayName(typeof serverName === "string" ? serverName : localName);
}

/** Whether Buddy is at work, and which of the computer's permissions it still lacks. */
export function buddyActivity(state: BuddyShown, permissions: BuddyPermissions) {
  const required = permissions.osPermissionsRequired;
  const missingScreen = required && !permissions.screenRecording;
  const missingAx = required && !permissions.accessibility;
  const missingMic = required && permissions.microphone !== "granted";
  return {
    active: state.busy || state.listening,
    needsSetup: missingScreen || missingAx,
    missingScreen,
    missingAx,
    missingMic,
  };
}
