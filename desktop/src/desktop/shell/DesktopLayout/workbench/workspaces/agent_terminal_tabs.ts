import { createDeviceSetting } from "@/shared/lib/device_setting";

const MOST = 200;

/**
 * The agent terminals that were opened as tabs of their own: the agent's CLI in place of a chat.
 * Kept on this computer by the terminal's ID, so such a tab comes back as its terminal from the
 * sidebar and after a restart. Nothing else about a running terminal says which it was meant to be.
 */
const useSavedTerminalTabs = createDeviceSetting<string[]>({
  scope: "shell.agent-terminal-tabs.v1",
  defaults: [],
  normalize: (stored) =>
    Array.isArray(stored)
      ? stored.filter((id): id is string => typeof id === "string").slice(-MOST)
      : [],
});

export const useOpenedAsTerminal = (target: string) =>
  useSavedTerminalTabs((state) => state.value.includes(target));

/** Every terminal opened as a tab of its own, for a list that marks them. */
export const useTerminalTabs = (): readonly string[] =>
  useSavedTerminalTabs((state) => state.value);

export function rememberTerminalTab(target: string) {
  useSavedTerminalTabs
    .getState()
    .set((ids) => (ids.includes(target) ? ids : [...ids, target].slice(-MOST)));
}
