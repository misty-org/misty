import type { ExtensionItem } from "@misty/agent-kit/extensions/extensionItems";
import type {
  ExtensionRequests,
  ListedExtension,
} from "@misty/agent-kit/extensions/extensionRequests";
import { Refused } from "@misty/agent-kit/host/refused";
import { directAppsAPI, listenDirectApps } from "@api/directApps";
import { mcpAPI } from "@features/agents/engine-config/mcp";
import { readonlyReasonText } from "@features/agents/engine-config/mcpInventory";
import {
  fetchAndScanGitHubRepo,
  loadExtensionHubState,
  removeExtensionRepo,
  saveExtensionInstall,
  saveExtensionRepo,
  type AddedExtensionRepo,
} from "@features/settings/extensions/githubRepos";
import { botsPersistence } from "@features/agents/sessions/persistence";
import { extensionItems, type ExtensionItemActions } from "@features/hub/extensionItems";
import {
  changedBinding,
  extensionsChanged,
  findRepoUpdates,
  listedRepo,
  readLocalSkills,
  scannedRepo,
  signOutOfApp,
} from "@features/hub/hubSources";
import { openExternalLink } from "@shared/platform/openExternalLink";
import { handleOf } from "./handles";
import type { Owner } from "./openWorkspace";

/** Newer versions of added repositories, as they were last looked for by another device. */
let updates: Record<string, AddedExtensionRepo> = {};

/** Sign-ins that another device started here, by the extension's ID. */
const signIns = new Map<string, { waiting: boolean; problem?: string }>();
let heard: Promise<unknown> | undefined;

/** Hears how a sign-in ended. It isn't said which one, so every one that is open ends with it. */
function hearSignIns() {
  heard ??= listenDirectApps(({ ok, message }) => {
    for (const [id, { waiting }] of signIns) {
      if (!waiting) continue;
      if (ok) signIns.delete(id);
      else signIns.set(id, { waiting: false, problem: message ?? "The sign-in didn’t finish." });
    }
    extensionsChanged.run();
  });
  return heard;
}

/** Opens the sign-in in this computer's browser. It ends here, and what it gives never leaves. */
async function openSignIn({ id, name, url }: ExtensionItem & { url: string }) {
  await hearSignIns();
  const signIn = await directAppsAPI.connect(url, name);
  await openExternalLink(signIn.url);
  signIns.set(id, { waiting: true });
}

const none = () => undefined;
const noActions: ExtensionItemActions = {
  connectApp: async () => none(),
  disconnectApp: async () => none(),
  installFromRepo: async () => none(),
  uninstall: none,
  updateRepo: none,
};

async function readHub() {
  const [hub, inventory, connections, localSkills] = await Promise.all([
    loadExtensionHubState(),
    mcpAPI.inventory(),
    directAppsAPI.list(),
    readLocalSkills(),
  ]);
  const localServers = inventory.engines.flatMap((engine) => engine.config.entries);
  const items = extensionItems(
    { ...hub, localServers, localSkills, connections, pendingUpdates: updates },
    noActions,
  );
  return { ...hub, localServers, items };
}
type Hub = Awaited<ReturnType<typeof readHub>>;

const serverOf = ({ localServers }: Hub, item: ExtensionItem) =>
  localServers.find((entry) => `local-mcp:${entry.id}` === item.id);
const isLocalSkill = (item: ExtensionItem) => item.id.startsWith("local-skill:");

/** An address without what a person may have signed in with. */
function shownUrl(url: string | null | undefined) {
  if (!url || !URL.canParse(url)) return undefined;
  const { origin, pathname } = new URL(url);
  return origin + pathname;
}

/** What the ID of a listed extension stands for, with everything around it. */
export async function findExtension(id: string) {
  const hub = await readHub();
  const handles = await Promise.all(hub.items.map((item) => handleOf(item.id)));
  const item = hub.items[handles.indexOf(id)];
  return item && { hub, item };
}

/** The newer version of what an extension came from, as it was last looked for. */
export const updateOf = ({ id }: ExtensionItem) =>
  Object.values(updates).find((repo) => repo.extensions.some((extension) => extension.id === id));

/** Says which agents may use an extension, all at once. */
export async function setExtensionAgents(
  { hub, item }: { hub: Hub; item: ExtensionItem },
  engines: string[],
) {
  await saveExtensionInstall({
    extensionId: item.id,
    installed: hub.installedIds.includes(item.id),
    engines,
    bots: item.enabledBots,
  });
  extensionsChanged.run();
}

/** The item without what it can do here and without any path on this computer. */
export async function listed(hub: Hub, item: Hub["items"][number]): Promise<ListedExtension> {
  const { onPrimaryAction: _open, onUpdate: _update, onUninstall, ...told } = item;
  const server = serverOf(hub, item);
  const local = Boolean(server) || isLocalSkill(item);
  const command = server?.command?.split(/[\\/]/).at(-1);
  return {
    ...told,
    id: await handleOf(item.id),
    path: local ? command : item.path,
    url: shownUrl(item.url),
    removable: Boolean(onUninstall) && item.installed,
    signIn: item.connected ? undefined : signIns.get(item.id),
    ...(server
      ? {
          description: shownUrl(server.url) ?? command ?? "Local MCP server",
          config: {
            on: server.enabled,
            readonly: server.writable ? undefined : readonlyReasonText(server),
          },
        }
      : {}),
    ...(isLocalSkill(item) && item.path && item.description.includes(item.path)
      ? { description: "Found on that computer." }
      : {}),
  };
}

const refuseBlocked = (repo: AddedExtensionRepo) => {
  if (repo.security.verdict === "blocked")
    throw new Refused("Misty blocked this repository. Look at what it found on that computer.");
};

/** What the owner's other devices can do with the skills and MCP servers here. */
export const extensionAnswers: {
  [Op in keyof ExtensionRequests]: (
    owner: Owner,
    args: ExtensionRequests[Op]["args"],
  ) => Promise<ExtensionRequests[Op]["answer"]>;
} = {
  "extensions.list": async ({ account }, args) => {
    if (args.updates) updates = await findRepoUpdates((await loadExtensionHubState()).repos);
    const [hub, bots] = await Promise.all([
      readHub(),
      botsPersistence.list(account).catch(() => []),
    ]);
    return {
      items: await Promise.all(hub.items.map((item) => listed(hub, item))),
      bots: bots.map(({ record }) => ({ id: record.botId, name: record.name })),
      repos: hub.repos.map(listedRepo),
    };
  },
  "extensions.change": async (_owner, { id, change }) => {
    const found = await findExtension(id);
    if (!found || found.item.builtin)
      throw new Refused("That computer doesn’t have this extension anymore.");
    const { hub, item } = found;
    const binding = { engines: item.enabledEngines, bots: item.enabledBots };
    const save = (installed: boolean, uses = binding) =>
      saveExtensionInstall({ extensionId: item.id, installed, ...uses });
    if ("config" in change) {
      const server = serverOf(hub, item);
      if (!server?.writable) throw new Refused("This server can only be changed in its own file.");
      await mcpAPI.setEnabled(server, change.config);
    } else if ("updated" in change) {
      const repo = updateOf(item);
      if (!repo) throw new Refused("There is no newer version of this anymore.");
      refuseBlocked(repo);
      await saveExtensionRepo(repo);
      const { [repo.repoUrl]: _done, ...rest } = updates;
      updates = rest;
    } else if ("installed" in change) {
      if (!change.installed && !item.onUninstall)
        throw new Refused("This was found on that computer, so it can only be removed there.");
      if (change.installed && item.securityVerdict === "blocked")
        throw new Refused("Misty blocked this repository, so nothing from it can be installed.");
      if (change.installed && item.url && !item.connected)
        await openSignIn({ ...item, url: item.url });
      if (!change.installed) signIns.delete(item.id);
      if (!change.installed && item.connected) await signOutOfApp(item.url);
      if (!item.id.startsWith("remote:")) await save(change.installed);
    } else {
      await save(hub.installedIds.includes(item.id), changedBinding(binding, change));
    }
    extensionsChanged.run();
    return {};
  },
  "extensions.repo.scan": async (_owner, { url }) =>
    scannedRepo(await fetchAndScanGitHubRepo(url.trim())),
  "extensions.repo.save": async (_owner, { url, commit }) => {
    const repo = await fetchAndScanGitHubRepo(url);
    if (repo.commitSha !== commit)
      throw new Refused("This repository changed since you read it. Scan it again.");
    refuseBlocked(repo);
    await saveExtensionRepo(repo);
    extensionsChanged.run();
    return {};
  },
  "extensions.repo.remove": async (_owner, { url }) => {
    await removeExtensionRepo(url);
    extensionsChanged.run();
    return {};
  },
};
