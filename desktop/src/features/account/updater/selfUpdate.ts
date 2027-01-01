import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";
import { rememberReleaseNotes } from "./releaseNotes";

export interface SelfUpdateState {
  phase: "idle" | "checking" | "current" | "available" | "downloading" | "ready" | "failed";
  version: string | null;
  notes: string | null;
  date: string | null;
  received: number;
  total: number | null;
  error: string | null;
}

const IDLE: SelfUpdateState = {
  phase: "idle",
  version: null,
  notes: null,
  date: null,
  received: 0,
  total: null,
  error: null,
};

export const useSelfUpdate = create<SelfUpdateState>(() => IDLE);

function take(state: SelfUpdateState | null | undefined) {
  if (!state?.phase) return;
  useSelfUpdate.setState(state, true);
  if (state.phase === "ready" && state.version)
    rememberReleaseNotes({ version: state.version, date: state.date, body: state.notes });
}

let followed = false;

export function followSelfUpdate() {
  if (followed || !hasTauriInternals()) return;
  followed = true;
  void listen<SelfUpdateState>("misty://self-update", (event) => take(event.payload));
  void invoke<SelfUpdateState>("app_self_update_state")
    .then(take)
    .catch(() => undefined);
}

export const checkSelfUpdate = (force = false) =>
  hasTauriInternals() ? invoke<void>("app_self_update_check", { force }) : Promise.resolve();

export const downloadSelfUpdate = () => invoke<void>("app_self_update_download");

export const installSelfUpdate = () => invoke<void>("app_self_update_install");

export const selfUpdatePercent = (state: SelfUpdateState) =>
  state.total ? Math.min(100, Math.round((state.received / state.total) * 100)) : null;
