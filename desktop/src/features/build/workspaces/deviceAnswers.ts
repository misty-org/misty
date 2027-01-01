import { Refused } from "@misty/agent-kit/host/refused";
import type { AppRequestOp, AppRequests } from "@misty/agent-kit/host/appRequests";
import {
  fastSpeed,
  withSpeed,
  type EngineSpeedSettings,
} from "@misty/agent-kit/engines/engineModels";
import { resolveEngineMode } from "@misty/agent-kit/engines/engineModes";
import { isElsewhere } from "@misty/core/project/remoteFolder";
import {
  chatEffort,
  effectivePermissionMode,
  engineModesFor,
  useCollaborationStore,
  useComposerChoices,
} from "@features/agents/composerControls";
import {
  chatCommandList,
  engineCatalog,
  engineModels,
  findFiles,
  listEngines,
} from "@features/agents/engineCatalog";
import { useSessionRegistry } from "@features/agents/sessions";
import { useBrowserTabs } from "@features/browser";
import { goBack, goForward, goTo, livePage, reloadPage } from "@features/browser/place";
import { invoke } from "@api/native/invoke";
import { getBuildThreadsState } from "@features/build/buildThreads";
import { computerAnswers } from "./deviceComputer";
import { extensionAnswers } from "./deviceExtensions";
import { fileAnswers } from "./deviceFiles";
import { repositoryAnswers } from "./deviceRepository";
import { usageAnswers } from "./deviceUsage";
import { workspaceAnswers } from "./deviceWorkspaces";
import { openWorkspace, type Owner } from "./openWorkspace";
import { readWorkspaceFolder } from "./workspaceFolder";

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

/** The agent's own commands and skills in a workspace, or in a chat of Build. */
async function commandsIn({ account, scope }: Owner, engine: string, workspace?: string) {
  if (!workspace) return engineCatalog(engine, "");
  const thread = getBuildThreadsState(scope).threads.find((item) => item.id === workspace);
  if (thread) {
    let folder = "";
    const candidate = thread.checkoutPath || thread.folderPath;
    if (candidate && !isElsewhere(candidate)) {
      const verified = await readWorkspaceFolder(account, candidate).catch(() => null);
      folder = verified?.path ?? "";
    }
    return engineCatalog(engine, folder);
  }
  if (workspace.startsWith("bthr_") || useSessionRegistry.getState().sessionsById[workspace]) {
    return engineCatalog(engine, "");
  }
  const folder = (await openWorkspace(scope, account, workspace)).folder;
  return engineCatalog(engine, folder ?? "");
}

export const answers: {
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
  ...computerAnswers,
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
  "agents.commands": async (owner, { engine, workspace }) => {
    const [own, misty] = await Promise.all([
      commandsIn(owner, engine, workspace),
      chatCommandList(engine),
    ]);
    return { ...own, misty };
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
  "host.browsers.list": async () => {
    const tabs = useBrowserTabs
      .getState()
      .tabs.filter((tab) => !tab.private && /^https?:\/\//i.test(tab.url))
      .map((tab) => ({
        id: tab.id,
        title: tab.name?.trim() || tab.title?.trim() || tab.url,
        url: tab.url,
      }));
    return { tabs };
  },
  "host.browser.snapshot": async (_owner, { tabId }) => {
    const tab = useBrowserTabs.getState().tabs.find((t) => t.id === tabId && !t.private);
    if (!tab) throw new Refused("That browser tab is not open on this computer.");
    const title = tab.name?.trim() || tab.title?.trim() || tab.url;
    const isSigninPage =
      /\/(login|signin|sign-in|auth|oauth|sso|session|password)\b/i.test(tab.url) ||
      /sign\s*in|log\s*in|password/i.test(tab.title ?? "");
    if (isSigninPage) {
      return { title, url: tab.url, isSigninPage: true };
    }
    const view = livePage(tab.id)?.view;
    if (!view) {
      return { title, url: tab.url, isSigninPage: false };
    }
    try {
      const picture = await invoke<{ dataUrl?: string }>("browser_webview_picture", {
        request: { id: view, width: 1280 },
      });
      return {
        title,
        url: tab.url,
        isSigninPage: false,
        ...(picture?.dataUrl ? { dataUrl: picture.dataUrl } : {}),
      };
    } catch (cause) {
      const message =
        typeof cause === "string"
          ? cause
          : cause instanceof Error
            ? cause.message
            : String(cause ?? "");
      if (/sign[\s-]?in|password/i.test(message)) {
        return { title, url: tab.url, isSigninPage: true };
      }
      if (/private/i.test(message)) {
        throw new Refused("Private tabs can't be captured.");
      }
      throw cause;
    }
  },
  "host.browser.action": async (_owner, { tabId, action, url }) => {
    const tab = useBrowserTabs.getState().tabs.find((t) => t.id === tabId && !t.private);
    if (!tab) throw new Refused("That browser tab is not open on this computer.");
    if (action === "back") goBack(tab.id);
    else if (action === "forward") goForward(tab.id);
    else if (action === "reload") reloadPage(tab.id);
    else if (action === "navigate") {
      const target = typeof url === "string" ? url.trim() : "";
      if (!/^https?:\/\//i.test(target)) {
        throw new Refused("Only http:// and https:// URLs are allowed.");
      }
      await goTo(tab.id, target, true);
    }
    return { ok: true };
  },
};

export { trackerAnswers } from "./deviceTrackers";
