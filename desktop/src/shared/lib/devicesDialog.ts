import { create } from "zustand";

export const deviceSections = ["connections", "access", "device-hub", "mobile-pairing"] as const;
export type DeviceSection = (typeof deviceSections)[number];

export const isDeviceSection = (value: string): value is DeviceSection =>
  (deviceSections as readonly string[]).includes(value);

export const useDevicesDialog = create<{
  open: boolean;
  section?: DeviceSection;
  openDialog(section?: DeviceSection): void;
  close(): void;
}>((set) => ({
  open: false,
  section: undefined,
  openDialog: (section) => set({ open: true, section }),
  close: () => set({ open: false, section: undefined }),
}));

export function openDevicesDialog(section?: DeviceSection) {
  useDevicesDialog.getState().openDialog(section);
}
