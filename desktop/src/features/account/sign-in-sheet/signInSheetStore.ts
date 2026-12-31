import { create } from "zustand";

type SetupReason = "setup";

type SignInReason = "account" | "sync" | "space" | "invite" | "agents" | "expired" | SetupReason;

export const setupReasonTitle = "Set up Misty";

export function isSetupReason(reason: SignInReason): reason is SetupReason {
  return reason === "setup";
}

interface SignInSheetState {
  reason: SignInReason | null;
  email: string;
  open: (reason: SignInReason, email?: string) => void;
  close: () => void;
}

export const useSignInSheetStore = create<SignInSheetState>((set) => ({
  reason: null,
  email: "",
  open: (reason, email = "") => set({ reason, email }),
  close: () => set({ reason: null, email: "" }),
}));

export function openSignInSheet(reason: SignInReason, email?: string) {
  useSignInSheetStore.getState().open(reason, email);
}
