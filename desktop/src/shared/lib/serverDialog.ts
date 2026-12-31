import { create } from "zustand";

export const useServerDialog = create<{
  open: boolean;
  openDialog(): void;
  close(): void;
}>((set) => ({
  open: false,
  openDialog: () => set({ open: true }),
  close: () => set({ open: false }),
}));

export function openServerDialog() {
  useServerDialog.getState().openDialog();
}
