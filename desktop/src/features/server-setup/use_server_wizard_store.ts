import { create } from "zustand";
import { errorText } from "@/shared/lib/format";
import { serverWizard, type ServerWizardProgress, type ServerWizardState } from "./server_wizard";
import type { SetupProgress } from "./setup_steps";

interface ServerWizardStore {
  /** Null until the first read. */
  info: ServerWizardState | null;
  error: string;
  load: () => Promise<void>;
  save: (progress: SetupProgress) => Promise<void>;
  forget: (address: string) => Promise<void>;
}

// One write at a time, so a later step never loses to an earlier one.
let writing: Promise<unknown> = Promise.resolve();

export const useServerWizardStore = create<ServerWizardStore>()((set) => {
  const write = (change: () => Promise<ServerWizardProgress[]>) => {
    const next = writing
      .catch(() => undefined)
      .then(change)
      .then((saved) => set(({ info }) => ({ info: info && { ...info, saved } })));
    writing = next;
    return next;
  };
  return {
    info: null,
    error: "",
    load: async () => {
      try {
        set({ info: await serverWizard.state(), error: "" });
      } catch (error) {
        set({ error: errorText(error) });
      }
    },
    save: (progress) => write(() => serverWizard.save({ ...progress, updatedAt: Date.now() })),
    forget: (address) => write(() => serverWizard.forget(address)),
  };
});
