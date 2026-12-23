import { create } from "zustand";

export const useSignedInAccount = create<{ userId: string | undefined }>(() => ({
  userId: undefined,
}));

export const useSignedInUserId = () => useSignedInAccount((state) => state.userId);
