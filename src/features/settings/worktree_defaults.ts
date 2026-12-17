import { worktreePrefix } from "@/shared/lib/worktree_branch";
import { resolveSetting } from "./device-preferences/setting_resolution";
import { useDevicePreferences } from "./device-preferences/store";

export function worktreeDefaults(value: unknown) {
  const settings = (value ?? {}) as Record<string, unknown>;
  return {
    branchPrefix: worktreePrefix(settings.branch_prefix) ?? "",
    startFromRemote: settings.start_from_remote === true,
  };
}

export function useWorktreeDefaults() {
  const state = useDevicePreferences((store) => (store.ready ? store.state : null));
  return worktreeDefaults(
    state && {
      branch_prefix: resolveSetting(state, "app.worktrees.branch_prefix").value,
      start_from_remote: resolveSetting(state, "app.worktrees.start_from_remote").value,
    },
  );
}
