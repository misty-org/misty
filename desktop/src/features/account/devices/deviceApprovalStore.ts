import { create } from "zustand";
import { formatDeviceCode } from "./deviceCode";
import { accountResets } from "@/features/account/accountSeams";

interface DeviceApprovalState {
  open: boolean;
  code: string;
  /** Whether the code came from a link, and not from the person. */
  linked: boolean;
  request: number;
}

export const useDeviceApprovalStore = create<DeviceApprovalState>(() => ({
  open: false,
  code: "",
  linked: false,
  request: 0,
}));

export function openDeviceApproval(code = "", { linked = false } = {}): void {
  useDeviceApprovalStore.setState((state) => ({
    open: true,
    code: formatDeviceCode(code),
    linked,
    request: state.request + 1,
  }));
}

export function closeDeviceApproval(): void {
  useDeviceApprovalStore.setState({ open: false, code: "", linked: false });
}

accountResets.listen((previous) => {
  if (previous) closeDeviceApproval();
});
