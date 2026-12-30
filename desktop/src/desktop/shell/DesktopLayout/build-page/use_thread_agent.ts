import { useEffect, useMemo } from "react";
import type { TerminalAgentId } from "@/features/agents";
import { seedEngineChoices } from "@/features/agents/composer_controls";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import { defaultBuildEngine, updateBuildThread, type BuildThread } from "./build_threads";
import { useWorkspaceAgentLauncher } from "./workspaces/use_workspace_agent_launcher";
import { workspaceAgentProfile } from "./workspaces/workspace_agent_profile";

/** The agent a thread is with, and the ones that could be picked where it works. */
export function useThreadAgent({
  account,
  scope,
  thread,
  checkout,
  folder,
  spaceId,
}: {
  account: string;
  scope: string;
  thread: BuildThread;
  checkout?: string;
  /** The folder once it was found on its computer. */
  folder?: string;
  spaceId?: string;
}) {
  const launcher = useWorkspaceAgentLauncher(
    account,
    scope,
    thread.id,
    folder ?? thread.checkoutPath,
    checkout,
  );
  const discoverAgents = launcher.discover;
  useEffect(() => {
    discoverAgents(true);
  }, [discoverAgents]);
  const hasThreadEngine = Boolean(
    thread.engine &&
    (!launcher.options.length || launcher.options.some((opt) => opt.value === thread.engine)),
  );
  const fallbackEngine: TerminalAgentId | undefined =
    !hasThreadEngine && !thread.started && launcher.options.length > 0
      ? ((launcher.options.find((opt) => opt.value === defaultBuildEngine(scope))?.value ??
          launcher.options[0]?.value) as TerminalAgentId | undefined)
      : undefined;
  const selectedEngine: TerminalAgentId | undefined = hasThreadEngine
    ? thread.engine
    : fallbackEngine;

  useEffect(() => {
    if (!fallbackEngine || thread.started) return;
    updateBuildThread(scope, thread.id, { engine: fallbackEngine }, false);
    seedEngineChoices(account, thread.id, fallbackEngine);
  }, [account, fallbackEngine, scope, thread.id, thread.started]);
  const activeOption = launcher.options.find((opt) => opt.value === selectedEngine);
  const activeEngineLabel =
    activeOption?.label ?? (selectedEngine ? engineDisplayName(selectedEngine) : "Agent");

  const viewerUserId = account || "local";
  const profile = useMemo(
    () =>
      workspaceAgentProfile(thread.id, activeEngineLabel, {
        account,
        spaceId,
        engine: selectedEngine,
      }),
    [account, activeEngineLabel, selectedEngine, spaceId, thread.id],
  );

  return { launcher, selectedEngine, activeOption, activeEngineLabel, viewerUserId, profile };
}
