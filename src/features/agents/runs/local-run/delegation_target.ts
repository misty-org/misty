// Adapted from T3 Code's OrchestratorMcpService.resolveTarget
// (MIT, Copyright (c) 2026 T3 Tools Inc.). See NOTICE.
import {
  mistyModesOf,
  savedModeKind,
  type EngineModeOption,
} from "@/features/agents/engines/engine_modes";
import { listEngineModels, listEngines } from "@/features/agents/engines/engines_api";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { LocalToolRejected } from "@/features/agents/tools/host";
import { spacesSnapshot } from "@/features/app-windows";
import { OFFERED_ENGINES } from "@/features/engine-config/channels";
import {
  geminiRequirement,
  officialGemini,
  supportedGemini,
} from "@/features/engine-config/gemini";
import { invoke } from "@/native/invoke";

import type { WorkerPlacement } from "@/features/agents/tools/orchestration/contract";
import {
  selectedWorkerRef,
  validWorkerSelection,
  workerSelection,
  type WorkerSelection,
} from "@/features/agents/tools/orchestration/worker_selection";

interface Parent {
  parentRunId?: string;
  coordinatorOrigin?: unknown;
  engineId?: string;
  modelId?: string;
  permissionMode?: string;
  collaborationMode?: string;
  account?: string;
  spaceId: string;
  runId: string;
}

export interface DelegationTarget extends WorkerSelection {
  engine: string;
  model?: string;
  effort?: string;
  worktree?: WorkerPlacement;
  mode: EngineModeOption;
  parentRunId: string;
  spaceId: string;
  owner: string;
}

const invalid = (message: string) => new LocalToolRejected("invalid_request", message);
const offered = (id: string | undefined) => OFFERED_ENGINES.some((engine) => id === engine);

export function assertDelegationScope({
  owner,
  parentRunId,
  spaceId,
}: Pick<DelegationTarget, "owner" | "parentRunId" | "spaceId">): void {
  if (!owner?.trim() || !parentRunId?.trim() || owner !== agentAccountId())
    throw invalid("The parent run is no longer available in this account.");
  // Only an explicitly Personal parent may delegate outside a Space.
  if (spaceId !== "" && (!spaceId || !spacesSnapshot().spaces.some((s) => s.id === spaceId)))
    throw invalid("The parent run's Space is no longer available.");
}

export async function resolveDelegationTargets(
  entry: Parent,
  tasks: readonly (WorkerSelection & {
    engine?: string;
    model?: string;
    effort?: string;
    worktree?: WorkerPlacement;
  })[],
): Promise<(DelegationTarget | undefined)[]> {
  const explicit = (task: (typeof tasks)[number]) =>
    task.engine !== undefined ||
    task.model !== undefined ||
    task.effort !== undefined ||
    selectedWorkerRef(task);
  if (
    tasks.some(
      (task) =>
        selectedWorkerRef(task) &&
        (!validWorkerSelection(task) ||
          !!entry.parentRunId ||
          (task.repo !== undefined && !!entry.coordinatorOrigin)),
    )
  )
    throw invalid("Select a valid local branch and detached worktree in the original workspace.");
  if (!tasks.some(explicit)) return tasks.map(() => undefined);
  const scope = { owner: entry.account ?? "", parentRunId: entry.runId, spaceId: entry.spaceId };
  assertDelegationScope(scope);
  if (!entry.engineId || !offered(entry.engineId))
    throw invalid("Choose a local CLI for the parent run before selecting a delegation target.");
  // Permission IDs on the run are Misty IDs. A native ID can mean different things on two CLIs.
  const saved = savedModeKind([], entry.permissionMode);
  if (
    !saved ||
    typeof saved !== "string" ||
    (entry.collaborationMode && !["act", "plan"].includes(entry.collaborationMode))
  )
    throw invalid("The parent run's permission mode could not be verified.");
  const kind = entry.collaborationMode === "plan" ? "plans" : saved;
  const [engines, channels] = await Promise.all([
    listEngines(),
    invoke<{ engine: string; enabled: boolean; current?: string | null; channels?: unknown[] }[]>(
      "engine_channels_list",
    ),
  ]).catch(() => {
    throw invalid("The available local CLIs could not be verified.");
  });
  assertDelegationScope(scope);
  const checks = new Map<string, { model: string; effort?: string }[]>();
  const targets = tasks.map((task) => {
    if (!explicit(task)) return undefined;
    const engine = task.engine === undefined ? entry.engineId : task.engine;
    const cli = engines.find((item) => item.id === engine);
    if (
      !engine ||
      !offered(engine) ||
      cli?.installed !== true ||
      cli.supportsMcp !== true ||
      !channels.some((channel) => channel.engine === engine && channel.enabled === true)
    )
      throw invalid("Choose an installed and enabled local CLI that supports Misty's MCP tools.");
    if (engine === "gemini") {
      if (!supportedGemini(cli.version)) throw invalid(geminiRequirement);
      if (!officialGemini(channels)) throw invalid("Choose Gemini CLI’s own sign-in in Settings.");
      if (task.model !== undefined || task.effort !== undefined)
        throw invalid("Gemini CLI uses its session’s default model and effort.");
      if (task.worktree || kind !== "asks")
        throw invalid("Gemini CLI supports supervised sessions without a worker worktree.");
    }
    // No default fallback here. It could silently turn planning into an editing run.
    const mode = mistyModesOf(cli.modes ?? []).find((candidate) => candidate.kind === kind);
    if (!mode?.native?.trim() || (engine === "gemini" && mode.native !== "default"))
      throw invalid("The selected CLI cannot preserve the parent run's permission mode.");
    if (
      task.worktree &&
      ((task.worktree !== "new-child" && task.worktree !== "new-top-level") ||
        (task.worktree === "new-top-level" && cli.supportsTopLevelWorkerWorktrees !== true) ||
        cli.supportsWorkerWorktrees !== true ||
        mode.kind !== "asks")
    )
      throw invalid("Choose a supervised CLI and a desktop host that supports worker worktrees.");
    if (
      selectedWorkerRef(task) &&
      ((engine !== "claude" && engine !== "codex") ||
        cli.supportsWorkerRepositorySelection !== true)
    )
      throw invalid(
        "Choose Claude Code or Codex and update the desktop host to select a repository or base branch.",
      );
    const inherited =
      engine !== "gemini" && engine === entry.engineId ? entry.modelId || undefined : undefined;
    const model = task.model === undefined ? inherited : task.model;
    // Match the native plain_choice check even for custom models listed in Settings.
    if (
      model !== undefined &&
      (typeof model !== "string" || !/^[a-z0-9][a-z0-9._:/@+[\]~-]{0,199}$/i.test(model))
    )
      throw invalid("Choose a valid local model ID.");
    const { effort } = task;
    if (effort !== undefined && (!model || !/^[a-z0-9][a-z0-9._-]{0,63}$/i.test(effort)))
      throw invalid("Choose a model and one of its listed effort levels.");
    if (model && (task.model !== undefined || effort !== undefined)) {
      const wanted = checks.get(engine) ?? [];
      wanted.push({ model, effort });
      checks.set(engine, wanted);
    }
    return {
      ...scope,
      engine,
      ...(model ? { model } : {}),
      ...(effort ? { effort } : {}),
      mode,
      ...(task.worktree ? { worktree: task.worktree } : {}),
      ...workerSelection(task),
    };
  });
  await Promise.all(
    Array.from(checks, async ([engine, wanted]) => {
      const models = await listEngineModels(engine).catch(() => {
        throw invalid("The selected CLI's models could not be verified.");
      });
      for (const { model, effort } of wanted) {
        const selected = models.find((candidate) => candidate.id === model);
        if (!selected) throw invalid("Choose a model listed for the selected CLI.");
        if (effort && !selected.efforts?.some((level) => level.id === effort))
          throw invalid("Choose an effort level listed for the selected CLI and model.");
      }
    }),
  );
  assertDelegationScope(scope);
  return targets;
}
