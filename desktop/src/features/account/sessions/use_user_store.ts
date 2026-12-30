import { create } from "zustand";
import type { AccountMeResponse } from "@/features/account/api/account_types";

export const useUserStore = create<UserStore>((set) => ({
  me: null,
  accountId: "",
  setAccountId: (accountId) => set({ accountId }),
  setMe: (me) => set({ me }),
  patchMe: (patch) => set((state) => ({ me: state.me ? { ...state.me, ...patch } : state.me })),
  clear: () => set({ me: null }),
}));

interface UserStore {
  me: AccountMeResponse | null;
  accountId: string;
  setAccountId: (accountId: string) => void;
  setMe: (me: AccountMeResponse) => void;
  patchMe: (patch: Partial<AccountMeResponse>) => void;
  clear: () => void;
}
