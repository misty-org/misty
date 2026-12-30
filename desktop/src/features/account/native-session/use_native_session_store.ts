import {
  isAccountSessionTransitioning,
  readAccountSessionGeneration,
} from "@/features/account/sessions/use_auth_token_store";
import type { CurrentUser, NativeSession } from "./native_session_types";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";

let sessionRequestSequence = 0;

function beginSessionRequest() {
  return {
    sequence: ++sessionRequestSequence,
    accountGeneration: readAccountSessionGeneration(),
  };
}

function isCurrentSessionRequest(request: { sequence: number; accountGeneration: number }) {
  return (
    request.sequence === sessionRequestSequence &&
    request.accountGeneration === readAccountSessionGeneration()
  );
}

export const useNativeSessionStore = create<NativeSessionStore>((set) => ({
  status: null,
  loadSystem: async () => {
    if (isAccountSessionTransitioning()) return;
    const request = beginSessionRequest();
    try {
      if (!hasTauriInternals()) {
        if (!isCurrentSessionRequest(request)) return;
        set({ status: null });
        return;
      }
      const session = await invoke<NativeSession>("check_system");
      if (!isCurrentSessionRequest(request)) return;
      set({ status: session });
    } catch {}
  },
  refreshSession: async () => {
    if (isAccountSessionTransitioning() || !hasTauriInternals()) return;
    const request = beginSessionRequest();
    try {
      const session = await invoke<NativeSession>("check_system");
      if (!isCurrentSessionRequest(request)) return;
      set({ status: session });
    } catch {}
  },
  saveAuthenticatedUser: async (user) => {
    if (!hasTauriInternals()) return;
    const session = await invoke<NativeSession>("save_authenticated_user", { user });
    beginSessionRequest();
    set({ status: session });
  },
  signOut: async () => {
    beginSessionRequest();
    if (!hasTauriInternals()) throw new Error("Signing out is only available in the Misty app.");
    const session = await invoke<NativeSession>("sign_out_misty");
    beginSessionRequest();
    set({ status: session });
  },
}));

type NativeSessionStore = {
  status: NativeSession | null;
  loadSystem: () => Promise<void>;
  refreshSession: () => Promise<void>;
  saveAuthenticatedUser: (user: CurrentUser) => Promise<void>;
  signOut: () => Promise<void>;
};
