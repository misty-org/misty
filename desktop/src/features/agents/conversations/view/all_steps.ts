import { createContext, useContext, useState } from "react";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

const allSteps = createDeviceSettingMap<true>({
  scope: "agents.show-all-steps.v1",
  limit: 500,
  normalize: (stored) => (stored === true ? true : undefined),
});

/** Whether a chat keeps every step, its output and the agent's reasoning open. Off until someone turns it on. */
export function useShowAllSteps(chatId: string) {
  return {
    showAllSteps: allSteps.useEntry(chatId) ?? false,
    setShowAllSteps: (on: boolean) => allSteps.set(chatId, on ? true : undefined),
  };
}

export const AllStepsContext = createContext(false);

/** Whether one fold is open: what the person chose for it, until they switch `Show all steps`. */
export function useStepFold(openByItself: boolean) {
  const all = useContext(AllStepsContext);
  const [choice, setChoice] = useState<{ all: boolean; open: boolean }>();
  const chosen = choice?.all === all ? choice.open : undefined;
  return {
    all,
    chosen,
    open: chosen ?? (all || openByItself),
    setOpen: (open: boolean) => setChoice({ all, open }),
  };
}
