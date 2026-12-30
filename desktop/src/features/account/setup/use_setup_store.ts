import { create } from "zustand";
import { createDeviceSetting } from "@/shared/lib/device_setting";

interface SetupChoices {
  welcomed: boolean;
}

interface SetupState extends SetupChoices {
  finishWelcome: () => void;
}

function normalize(stored: unknown): SetupChoices {
  const outer = (stored ?? {}) as { state?: unknown };
  const inner = (outer.state && typeof outer.state === "object" ? outer.state : outer) as {
    welcomed?: unknown;
  };
  return { welcomed: inner.welcomed === true };
}

const savedSetup = createDeviceSetting<SetupChoices>({
  scope: "first-run-setup",
  defaults: { welcomed: false },
  normalize,
});

export const useSetupStore = create<SetupState>()(() => ({
  ...savedSetup.getState().value,
  finishWelcome: () => savedSetup.getState().set({ welcomed: true }),
}));

savedSetup.subscribe(({ value }, previous) => {
  if (value !== previous.value) useSetupStore.setState(value);
});
