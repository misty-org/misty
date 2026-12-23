import { Refused } from "@misty/work/host/refused";
import { listen } from "@tauri-apps/api/event";
import type { AppRequestOp, AppRequests } from "@misty/work/host/app_requests";
import { fastSpeed, withSpeed, type EngineSpeedSettings } from "@misty/work/engines/engine_models";
import { resolveEngineMode } from "@misty/work/engines/engine_modes";
import {
  chatEffort,
  effectivePermissionMode,
  engineModesFor,
  useCollaborationStore,
  useComposerChoices,
} from "@/features/agents/composer_controls";
import {
  engineCatalog,
  engineModels,
  findFiles,
  listEngines,
} from "@/features/agents/engine_catalog";
import { useSessionRegistry } from "@/features/sessions";
import { invoke } from "@/native/invoke";
import { extensionAnswers } from "./device_extensions";
import { fileAnswers } from "./device_files";
import { repositoryAnswers } from "./device_repository";
import { usageAnswers } from "./device_usage";
import { workspaceAnswers } from "./device_workspaces";
import { openWorkspace, type Owner } from "./open_workspace";

const speedOf = ({ codexServiceTier, claudeFastMode }: EngineSpeedSettings) => ({
  codexServiceTier,
  claudeFastMode,
});
const engineSettings = () => invoke<EngineSpeedSettings>("engine_settings_get");

/** What a conversation on this computer uses, as its own composer shows it. */
async function chosenIn(account: string, id: string, engine: string) {
  await Promise.all([
    useComposerChoices.getState().load(account, id),
    useCollaborationStore.getState().load(id),
  ]);
  const { model = "", effort = "" } = useComposerChoices.getState().byConversation[id] ?? {};
  const collaboration = useCollaborationStore.getState();
  const [models, modes] = await Promise.all([engineModels(engine), engineModesFor(engine)]);
  const saved = effectivePermissionMode(collaboration.byConversation[id], "");
  return {
    model,
    effort: chatEffort({
      engine,
      modelId: model,
      model: models.find((item) => (model ? item.id === model : item.default)),
      chosen: effort,
    }),
    mode: resolveEngineMode(modes, saved, collaboration.modeFor(id) === "plan")?.id,
  };
}

const answers: {
  [Op in AppRequestOp]: (
    owner: Owner,
    args: AppRequests[Op]["args"],
  ) => Promise<AppRequests[Op]["answer"]>;
} = {
  ...repositoryAnswers,
  ...fileAnswers,
  ...workspaceAnswers,
  ...extensionAnswers,
  ...usageAnswers,
  "agents.list": async () => ({ agents: await listEngines() }),
  "agents.options": async ({ account }, { engine, conversation }) => {
    const [models, modes, settings] = await Promise.all([
      engineModels(engine),
      engineModesFor(engine),
      engineSettings(),
    ]);
    const known = conversation && useSessionRegistry.getState().sessionsById[conversation];
    return {
      models,
      modes,
      speed: speedOf(settings),
      chosen: known ? await chosenIn(account, conversation, engine) : undefined,
    };
  },
  "agents.commands": async ({ account, scope }, { engine, workspace }) => {
    const folder = workspace ? (await openWorkspace(scope, account, workspace)).folder : undefined;
    return engineCatalog(engine, folder ?? "");
  },
  "agents.speed": async (_owner, { engine, tier, fast }) => {
    const models = await engineModels(engine);
    if (!models.some((model) => fastSpeed(engine, model)?.tier === tier))
      throw new Refused("That agent has no faster speed on this computer.");
    const changed = withSpeed(engine, await engineSettings(), tier, fast);
    await invoke("engine_settings_set", { settings: changed });
    return speedOf(changed);
  },
  "workspace.terminal": async ({ account, scope }, { workspace }) => {
    const { folder } = await openWorkspace(scope, account, workspace);
    if (!folder) throw new Refused("This workspace has no folder on that computer.");
    return { folder };
  },
  "workspace.files.find": async ({ account, scope }, { workspace, query }) => {
    const { folder } = await openWorkspace(scope, account, workspace);
    if (!folder) return { files: [] };
    const found = await findFiles(folder, query);
    return { files: found.map(({ relative, isDir }) => ({ path: relative, isDir })) };
  },
};

interface AppRequest {
  op: string;
  args: object;
  /** The device that asks, and the thumbprint of the key it proved it holds. */
  from: string;
  key: string;
}

async function answer(owner: Owner, id: string) {
  const request = await invoke<AppRequest | null>("host_request_take", { id });
  if (!request) return;
  const answerTo = Object.hasOwn(answers, request.op)
    ? (answers[request.op as AppRequestOp] as (owner: Owner, args: object) => Promise<unknown>)
    : undefined;
  let result: unknown = null;
  let problem: string | null = null;
  let code: string | null = null;
  try {
    if (!answerTo) throw new Refused("Update Misty on that computer to do this.");
    result = (await answerTo(owner, request.args)) ?? null;
  } catch (error) {
    problem = error instanceof Error ? error.message : String(error);
    if (error instanceof Refused) code = error.code;
  }
  await invoke("host_request_answer", { id, answer: result, problem, code });
}

/** Answers what the owner's other devices ask of this computer's app. The host has checked who asks. */
export function answerDeviceRequests(owner: Owner): () => void {
  // Other devices open the folders linked here, also while Misty is closed.
  void invoke<void>("space_folders_share", { account: owner.account }).catch((error: unknown) =>
    console.warn("Your other devices don't have the current list of linked folders.", error),
  );
  const listening = listen<{ id: string }>("misty://host-request", ({ payload }) => {
    void answer(owner, payload.id).catch((error: unknown) =>
      console.warn("Another device didn't get its answer.", error),
    );
  });
  return () => void listening.then((stop) => stop()).catch(() => undefined);
}
