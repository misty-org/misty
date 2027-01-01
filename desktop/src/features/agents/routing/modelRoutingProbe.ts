import type { EngineModel } from "@misty/agent-kit/engines/engineModels";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import type { ProviderLimits } from "@misty/agent-kit/usage/providerUsage";
import { listEngineModels, listEngines } from "@features/agents/engines/enginesApi";
import { cliAPI } from "@features/agents/engine-config/host";
import { cachedUsageLimits } from "@features/agents/engine-config/usage";
import { accountProfilesAPI, type AccountProfileView } from "@api/native/accountProfiles";
import { planRoutingAction, type RoutingPlanResult } from "./modelRoutingEngine";
import type { ModelRoutingConfig, RoutingProblemKind } from "./modelRoutingStore";

export interface ModelProbeResult {
  engine: string;
  engineLabel: string;
  profileId: string | null;
  profileLabel: string;
  modelId: string;
  readiness: "ready" | "sign_in_needed" | "not_installed" | "model_missing" | "error";
  readinessLabel: string;
  detail: string;
  version: string | null;
  latencyMs: number;
  listedModelsCount: number;
  plan: RoutingPlanResult;
}

/**
 * Live readiness & latency probe + end-to-end routing policy preview for Settings > Model routing
 * ("Test a model"). Reuses existing native commands (`engine_cli_status`, `engine_cli_signed_in`,
 * `engine_account_profile_check_sign_in`, `engine_models`) without starting a billable turn.
 */
export async function probeAndTestModelRouting(input: {
  config: ModelRoutingConfig;
  engine: string;
  profileId: string | null;
  profileLabel: string;
  modelId: string;
  problem: RoutingProblemKind;
  simulatedWaitMs?: number;
  usageSnapshots?: readonly ProviderLimits[];
}): Promise<ModelProbeResult> {
  const startedAt = typeof performance !== "undefined" ? performance.now() : Date.now();
  const engineLabel = engineName(input.engine);
  let installed = false;
  let version: string | null = null;
  let signedIn: boolean | null = null;
  let detail = "";
  let probeError = "";
  let engineModelList: EngineModel[] = [];

  try {
    const [cliStatus, authStatus, models] = await Promise.all([
      cliAPI.status(input.engine).catch((err) => {
        probeError =
          typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
        return null;
      }),
      input.profileId
        ? accountProfilesAPI.checkSignIn(input.engine, input.profileId).catch(() => null)
        : cliAPI.signedIn(input.engine).catch(() => null),
      listEngineModels(input.engine).catch(() => [] as EngineModel[]),
    ]);

    if (cliStatus) {
      installed = cliStatus.installed;
      version = cliStatus.localVersion;
    }
    if (authStatus) {
      if ("installed" in authStatus && authStatus.installed) installed = true;
      signedIn = authStatus.signedIn;
      detail = authStatus.detail ?? "";
    }
    engineModelList = models;
  } catch (err) {
    probeError = typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
  }

  const finishedAt = typeof performance !== "undefined" ? performance.now() : Date.now();
  const latencyMs = Math.max(1, Math.round(finishedAt - startedAt));

  const [enginesInfo, allProfiles, cachedUsage] = await Promise.all([
    listEngines().catch(() => []),
    accountProfilesAPI.list().catch(() => [] as AccountProfileView[]),
    input.usageSnapshots?.length
      ? Promise.resolve({ providers: [...input.usageSnapshots] })
      : cachedUsageLimits().catch(() => ({ providers: [] as ProviderLimits[] })),
  ]);

  const installedEngines = enginesInfo
    .filter((entry) => entry.installed)
    .map((entry) => ({ id: entry.id, label: entry.name || engineName(entry.id) }));

  const modelsByEngine: Record<string, EngineModel[]> = { [input.engine]: engineModelList };
  await Promise.all(
    installedEngines
      .filter((item) => item.id !== input.engine)
      .map(async (item) => {
        modelsByEngine[item.id] = await listEngineModels(item.id).catch(() => [] as EngineModel[]);
      }),
  );

  const profilesByEngine: Record<string, AccountProfileView[]> = {};
  for (const profile of allProfiles) {
    (profilesByEngine[profile.engine] ??= []).push(profile);
  }

  const matchedModel = engineModelList.find(
    (model) => model.id === input.modelId || (input.modelId === "" && model.default),
  );
  const resolvedModelId = input.modelId || matchedModel?.id || "default";
  const resolvedModelLabel =
    matchedModel?.runs ||
    matchedModel?.label ||
    (resolvedModelId === "default" ? "Default model" : resolvedModelId);

  let readiness: ModelProbeResult["readiness"] = "ready";
  let readinessLabel = "Ready";
  if (probeError && !installed) {
    readiness = "error";
    readinessLabel = "Check failed";
    detail = probeError;
  } else if (!installed) {
    readiness = "not_installed";
    readinessLabel = "Not installed";
    detail = detail || `Install ${engineLabel} in Hub › Agents to run this model.`;
  } else if (signedIn === false) {
    readiness = "sign_in_needed";
    readinessLabel = "Sign in needed";
    detail = detail || `Sign in to ${engineLabel} (${input.profileLabel}) in Hub › Agents.`;
  } else if (
    input.modelId &&
    input.modelId !== "default" &&
    engineModelList.length > 0 &&
    !matchedModel
  ) {
    readiness = "model_missing";
    readinessLabel = "Model not listed";
    detail = `${input.modelId} was not returned by ${engineLabel}'s current model list.`;
  } else {
    detail =
      detail ||
      (version
        ? `${engineLabel} ${version} responded with ${engineModelList.length} listed models.`
        : `${engineLabel} is ready on this computer.`);
  }

  const now = Date.now();
  const simulatedResetAtMs =
    input.problem === "rate_limit" ? now + (input.simulatedWaitMs ?? 2 * 60 * 60 * 1000) : null;

  const plan = planRoutingAction({
    config: input.config,
    waitItOutHere: false,
    problem: input.problem,
    resetAtMs: simulatedResetAtMs,
    now,
    current: {
      engine: input.engine,
      engineLabel,
      model: resolvedModelId,
      modelLabel: resolvedModelLabel,
      effort: "",
      profileId: input.profileId,
      profileLabel: input.profileLabel,
    },
    installedEngines,
    modelsByEngine,
    profilesByEngine,
    usageSnapshots: cachedUsage.providers,
  });

  return {
    engine: input.engine,
    engineLabel,
    profileId: input.profileId,
    profileLabel: input.profileLabel,
    modelId: resolvedModelId,
    readiness,
    readinessLabel,
    detail,
    version,
    latencyMs,
    listedModelsCount: engineModelList.length,
    plan,
  };
}
