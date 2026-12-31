import { hasTauriInternals } from "@/shared/platform/tauri";
import { invoke } from "./invoke";

export type ProfileTone = "blue" | "green" | "violet" | "amber" | "orange" | "red" | "gray";

export const PROFILE_TONES: readonly {
  value: ProfileTone;
  label: string;
  tagColor: number;
}[] = [
  { value: "blue", label: "Blue", tagColor: 4 },
  { value: "green", label: "Green", tagColor: 2 },
  { value: "violet", label: "Purple", tagColor: 3 },
  { value: "amber", label: "Yellow", tagColor: 5 },
  { value: "orange", label: "Orange", tagColor: 7 },
  { value: "red", label: "Red", tagColor: 6 },
  { value: "gray", label: "Gray", tagColor: 1 },
];

export function profileToneTagColor(tone: ProfileTone): number {
  return PROFILE_TONES.find((entry) => entry.value === tone)?.tagColor ?? 4;
}

export interface AccountProfileView {
  id: string;
  engine: string;
  name: string;
  tone: ProfileTone;
  enabled: boolean;
  shareLocalExtras: boolean;
  configDir: string;
  signedIn: boolean | null;
  detail: string | null;
  createdAtMs: number;
}

export interface CreateProfileInput {
  engine: string;
  name: string;
  tone: ProfileTone;
  shareLocalExtras?: boolean;
}

export interface UpdateProfileInput {
  name?: string;
  tone?: ProfileTone;
  enabled?: boolean;
}

export interface ProfileSignInStatus {
  engine: string;
  profileId: string;
  installed: boolean;
  signedIn: boolean | null;
  detail: string | null;
}

export const ACCOUNT_PROFILES_CHANGED_EVENT = "misty:engine-account-profiles-changed";

export function notifyAccountProfilesChanged() {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new Event(ACCOUNT_PROFILES_CHANGED_EVENT));
  }
}

export const accountProfilesAPI = {
  list: async (engine?: string): Promise<AccountProfileView[]> => {
    if (!hasTauriInternals()) return [];
    return invoke<AccountProfileView[]>("engine_account_profiles_list", {
      engine: engine ?? null,
    });
  },
  create: (input: CreateProfileInput) =>
    invoke<AccountProfileView>("engine_account_profile_create", { input }),
  update: (engine: string, profileId: string, patch: UpdateProfileInput) =>
    invoke<AccountProfileView>("engine_account_profile_update", { engine, profileId, patch }),
  remove: (engine: string, profileId: string) =>
    invoke<void>("engine_account_profile_delete", { engine, profileId }),
  checkSignIn: (engine: string, profileId: string) =>
    invoke<ProfileSignInStatus>("engine_account_profile_check_sign_in", { engine, profileId }),
  getChatProfile: async (
    account: string,
    conversationId: string,
    engine: string,
  ): Promise<string | null> => {
    if (!hasTauriInternals() || !conversationId) return null;
    return invoke<string | null>("engine_chat_profile_get", {
      account,
      conversationId,
      engine,
    });
  },
  setChatProfile: async (
    account: string,
    conversationId: string,
    engine: string,
    profileId: string | null,
  ): Promise<void> => {
    if (!hasTauriInternals() || !conversationId) return;
    await invoke<void>("engine_chat_profile_set", {
      account,
      conversationId,
      engine,
      profileId,
    });
  },
};
