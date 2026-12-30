import { worktreePrefix } from "@misty/work/workspaces/worktree_names";
import { resolveSetting } from "./device-preferences/setting_resolution";
import { useDevicePreferences } from "./device-preferences/store";

export type AgentWorktreePolicy = "allow" | "ask" | "never";

export function worktreeDefaults(value: unknown) {
  const settings = (value ?? {}) as Record<string, unknown>;
  return {
    branchPrefix: worktreePrefix(settings.branch_prefix) ?? "",
    startFromRemote: settings.start_from_remote === true,
  };
}

type Preferences = ReturnType<typeof useDevicePreferences.getState>;
const from = (state: Preferences["state"] | null) =>
  worktreeDefaults(
    state && {
      branch_prefix: resolveSetting(state, "app.worktrees.branch_prefix").value,
      start_from_remote: resolveSetting(state, "app.worktrees.start_from_remote").value,
    },
  );

export function useWorktreeDefaults() {
  return from(useDevicePreferences((store) => (store.ready ? store.state : null)));
}

export function getWorktreeDefaults() {
  const { ready, state } = useDevicePreferences.getState();
  return from(ready ? state : null);
}
