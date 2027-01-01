import { OFFERED_ENGINES } from "@misty/agent-kit/engines/engineNames";
import type { ListedExtension } from "@misty/agent-kit/extensions/extensionRequests";
import { agentAccountId } from "@features/agents";
import {
  loadExtensions,
  removeExtension,
  setExtensionOn,
  useExtensions,
  type Extension,
} from "@features/browser/place/extensions";
import { browserStore } from "@features/browser/place/browserTabs";
import {
  extensionAnswers,
  findExtension,
  listed,
  setExtensionAgents,
  updateOf,
} from "@features/build/workspaces/deviceExtensions";
import { visibleExtensions, type HubTab } from "@features/hub/extensionItems";
import { extensionsChanged, scannedRepo } from "@features/hub/hubSources";
import {
  deleteManagedSkill,
  readSkillContent,
  updateSkillFromSource,
} from "@features/hub/skillManagement";
import { loadSkillGovernanceModeFromHost } from "@features/hub/skillStore";
import {
  fetchAndScanGitHubRepo,
  type AddedExtensionRepo,
} from "@features/settings/extensions/githubRepos";
import { needAgreement, ownerPlace, text, type Input } from "./shared";

type Found = NonNullable<Awaited<ReturnType<typeof findExtension>>>;

const CHROME = "chrome:";
const PROBLEMS_SHOWN = 8;
const owner = () => ({ account: agentAccountId(), scope: "" });

/** The agent programs that were named, or none when none were. */
function agentsIn(input: Input): string[] | undefined {
  if (!Array.isArray(input.agents)) return undefined;
  const known: readonly string[] = OFFERED_ENGINES;
  const unknown = input.agents.find((agent) => !known.includes(String(agent)));
  if (unknown !== undefined)
    throw new Error(`There is no agent program "${unknown}". Use ${known.join(", ")}.`);
  return input.agents.map(String);
}

/** Only these fields reach the agent. Commands, environments and headers can hold keys. */
const shown = (item: ListedExtension) => ({
  id: item.id,
  name: item.name,
  kind: item.kind,
  source: item.source,
  description: item.description,
  ...(item.version ? { version: item.version } : {}),
  installed: item.installed,
  ...(item.installed ? { agents: item.enabledEngines } : {}),
  ...(item.config ? { on: item.config.on } : {}),
  ...(item.hasUpdate ? { hasUpdate: true } : {}),
  ...(item.securityVerdict ? { check: item.securityVerdict } : {}),
  ...(item.signIn?.waiting ? { signIn: "The owner still has to finish it in their browser." } : {}),
  ...(item.signIn?.problem ? { signIn: item.signIn.problem } : {}),
});

const shownChrome = (extension: Extension) => ({
  id: CHROME + extension.id,
  name: extension.name,
  kind: "chrome",
  source: "Chrome Web Store",
  description: extension.description,
  version: extension.version,
  installed: true,
  on: extension.enabled,
  ...(extension.missing ? { problem: "Its files are missing. The owner can add it again." } : {}),
});

async function chromeExtensions(): Promise<Extension[]> {
  if (!browserStore()) return [];
  await loadExtensions();
  return useExtensions.getState().items;
}

async function chromeExtension(id: string): Promise<Extension | undefined> {
  if (!id.startsWith(CHROME)) return undefined;
  const found = (await chromeExtensions()).find((item) => CHROME + item.id === id);
  if (!found)
    throw new Error("There is no such Chrome extension. Look with extensions_list, kind chrome.");
  return found;
}

async function extensionOf(input: Input): Promise<Found> {
  const found = await findExtension(text(input.extensionId));
  if (!found || found.item.builtin)
    throw new Error("There is no such extension anymore. Look with extensions_list.");
  return found;
}

/** The owner can keep agents away from skills altogether. */
async function needSkillChanges() {
  const mode = await loadSkillGovernanceModeFromHost();
  if (mode === "frozen")
    throw new Error("The owner doesn't let agents change skills. Ask them to do it in the Hub.");
  return mode;
}

const isManaged = ({ hub, item }: Found) =>
  Boolean(hub.managedSkills?.some((skill) => skill.skillId === item.id));

const findingsOf = ({ security }: AddedExtensionRepo) => {
  const { findings } = security;
  const more = findings.length - PROBLEMS_SHOWN;
  return [
    ...findings.slice(0, PROBLEMS_SHOWN).map(({ message }) => message),
    ...(more > 0 ? [`And ${more} more.`] : []),
  ].join("\n");
};

/** Whether anything of a repository runs a program of its own on this computer. */
const runsProgram = (repo: AddedExtensionRepo, installedIds: readonly string[]) =>
  repo.extensions.some(
    (extension) =>
      installedIds.includes(extension.id) &&
      extension.kind === "mcp" &&
      extension.transport?.type === "stdio",
  );

const withAgents = (binding: readonly string[], agents: readonly string[], on: boolean) =>
  on ? [...new Set([...binding, ...agents])] : binding.filter((agent) => !agents.includes(agent));

export const extensionTools = {
  async list(input: Input) {
    const kind = text(input.kind);
    const view = (text(input.view) || "installed") as HubTab;
    const query = text(input.query);
    const [{ items }, chrome] = await Promise.all([
      kind === "chrome"
        ? { items: [] }
        : extensionAnswers["extensions.list"](owner(), { updates: view === "updates" }),
      (kind && kind !== "chrome") || view !== "installed" ? [] : chromeExtensions(),
    ]);
    const wanted = query.toLowerCase();
    return {
      extensions: [
        ...visibleExtensions(items, view, query)
          .filter((item) => !item.builtin && (!kind || item.kind === kind))
          .map(shown),
        ...chrome
          .filter(({ name, description }) =>
            `${name} ${description}`.toLowerCase().includes(wanted),
          )
          .map(shownChrome),
      ],
      ...(kind === "chrome" && view !== "installed"
        ? {
            note: "The owner adds Chrome extensions themselves, in the Chrome Web Store in Browser.",
          }
        : {}),
    };
  },

  async get(input: Input) {
    const chrome = await chromeExtension(text(input.extensionId));
    if (chrome)
      return {
        ...shownChrome(chrome),
        permissions: chrome.permissions,
        sites: chrome.hostPermissions,
      };
    const { hub, item } = await extensionOf(input);
    const update = updateOf(item);
    const content =
      item.kind === "skill"
        ? await readSkillContent(item.id).then(
            (view) => view.content,
            () => item.skillContent,
          )
        : undefined;
    return {
      ...shown(await listed(hub, item)),
      ...(item.locallyEdited ? { edited: true } : {}),
      ...(update ? { newerVersion: update.commitSha.slice(0, 7) } : {}),
      ...(content ? { instructions: content } : {}),
    };
  },

  async repos() {
    const { repos } = await extensionAnswers["extensions.list"](owner(), {});
    return {
      repos: repos.map(({ url, name, commit, extensions }) => ({ url, name, commit, extensions })),
    };
  },

  async scanRepo(input: Input) {
    const repo = await fetchAndScanGitHubRepo(text(input.url));
    const { url, name, commit, verdict, findings } = scannedRepo(repo);
    return {
      url,
      name,
      commit,
      check: verdict,
      findings,
      extensions: repo.extensions.map((extension) => ({
        name: extension.name,
        kind: extension.kind,
        description: extension.description,
      })),
      next:
        verdict === "blocked"
          ? "Misty blocked this repository, so it can't be added."
          : "extensions_add_repo with this url and commit adds it, once the owner agrees.",
    };
  },

  async addRepo(input: Input) {
    const url = text(input.url);
    const commit = text(input.commit);
    await needSkillChanges();
    const repo = await fetchAndScanGitHubRepo(url);
    if (repo.commitSha !== commit)
      throw new Error("The repository changed since it was checked. Check it again.");
    if (repo.security.verdict === "blocked")
      throw new Error("Misty blocked this repository, so it can't be added.");
    const name = `${repo.owner}/${repo.repo}`;
    const count = repo.extensions.length;
    await needAgreement(
      [
        `An agent wants to add ${name} from GitHub, with ${count === 1 ? "1 extension" : `${count} extensions`}. Nothing in it is installed yet.`,
        repo.security.verdict === "warning" ? `Misty's check found:\n${findingsOf(repo)}` : "",
      ]
        .filter(Boolean)
        .join("\n\n"),
      `Add ${name}?`,
    );
    await extensionAnswers["extensions.repo.save"](owner(), { url, commit });
    return { added: name, next: "extensions_list with view available shows what it has." };
  },

  async removeRepo(input: Input) {
    const url = text(input.url);
    const { repos } = await extensionAnswers["extensions.list"](owner(), {});
    if (!repos.some((repo) => repo.url === url))
      throw new Error("That repository isn't added. Look with extensions_repos.");
    await needSkillChanges();
    await extensionAnswers["extensions.repo.remove"](owner(), { url });
    return { removed: url };
  },

  async install(input: Input) {
    const extensionId = text(input.extensionId);
    if (extensionId.startsWith(CHROME))
      throw new Error("That Chrome extension is installed already.");
    const agents = agentsIn(input);
    const found = await extensionOf(input);
    const { item } = found;
    if (item.installed) {
      if (agents) await setExtensionAgents(found, agents);
      return { installed: item.name, agents: agents ?? item.enabledEngines };
    }
    if (item.kind === "skill") await needSkillChanges();
    if (item.securityVerdict === "blocked")
      throw new Error("Misty blocked its repository, so nothing from it can be installed.");
    if (item.commandSummary)
      await needAgreement(
        `An agent wants to install ${item.name} from ${item.source}. Your agents will then run this program on this computer:\n\n${item.commandSummary}`,
        `Install ${item.name}?`,
      );
    await extensionAnswers["extensions.change"](owner(), {
      id: extensionId,
      change: { installed: true },
    });
    const now = agents && (await findExtension(extensionId));
    if (now) await setExtensionAgents(now, agents);
    if (item.url && !item.connected)
      return {
        installed: false,
        name: item.name,
        ownerHasTo: `Sign in to ${item.name} in the page that opened in their browser. extensions_get says when it is done.`,
      };
    return { installed: item.name, agents: agents ?? item.enabledEngines };
  },

  async setEnabled(input: Input) {
    const on = input.enabled === true;
    const agents = agentsIn(input);
    const chrome = await chromeExtension(text(input.extensionId));
    if (chrome) {
      if (on && !chrome.enabled)
        throw new Error(
          "Only the owner turns on a Chrome extension, since they agree to what it can read. Ask them to do it in Browser, under Extensions.",
        );
      if (!on && chrome.enabled && !(await setExtensionOn(chrome.id, false)))
        throw new Error(`${chrome.name} couldn't be turned off. Try again.`);
      return { name: chrome.name, on };
    }
    const found = await extensionOf(input);
    const { hub, item } = found;
    if (!item.installed) throw new Error(`${item.name} isn't installed. Use extensions_install.`);
    const { config } = await listed(hub, item);
    if (config && !agents) {
      if (config.readonly) throw new Error(config.readonly);
      if (config.on !== on)
        await extensionAnswers["extensions.change"](owner(), {
          id: text(input.extensionId),
          change: { config: on },
        });
      return { name: item.name, on };
    }
    const next = withAgents(item.enabledEngines, agents ?? OFFERED_ENGINES, on);
    await setExtensionAgents(found, next);
    return { name: item.name, agents: next };
  },

  async update(input: Input) {
    const id = text(input.extensionId);
    if (await chromeExtension(id))
      throw new Error("Chrome extensions update by themselves. There is nothing to do.");
    await extensionAnswers["extensions.list"](owner(), { updates: true });
    const found = await extensionOf(input);
    const { hub, item } = found;
    if (!item.installed) throw new Error(`${item.name} isn't installed. Use extensions_install.`);
    if (isManaged(found) && item.updatableFromSource) {
      if ((await needSkillChanges()) === "supervised")
        await needAgreement(
          `An agent wants to bring the skill ${item.name} to the newest version of ${item.source}.`,
          `Update ${item.name}?`,
        );
      const { status, message } = await updateSkillFromSource(item.id);
      if (status === "confirm_overwrite")
        throw new Error(
          `The owner changed ${item.name} themselves, and an update would write over that. They can decide in the Hub. ${ownerPlace("extensions")}`,
        );
      extensionsChanged.run();
      return {
        name: item.name,
        updated: status === "updated",
        ...(message ? { note: message } : {}),
      };
    }
    const repo = updateOf(item);
    if (!repo) return { name: item.name, updated: false, note: "No newer version was found." };
    if (repo.security.verdict === "blocked")
      throw new Error(
        "Misty blocked the newest version of its repository. The installed one stays.",
      );
    const skills = repo.extensions.some(
      (extension) => extension.kind === "skill" && hub.installedIds.includes(extension.id),
    );
    const governance = skills ? await needSkillChanges() : "self_evolving";
    const warned = repo.security.verdict === "warning";
    if (warned || governance === "supervised" || runsProgram(repo, hub.installedIds))
      await needAgreement(
        [
          `An agent wants to bring ${repo.owner}/${repo.repo} to ${repo.commitSha.slice(0, 7)}, with everything installed from it.`,
          warned ? `Misty's check found:\n${findingsOf(repo)}` : "",
        ]
          .filter(Boolean)
          .join("\n\n"),
        `Update ${item.name}?`,
      );
    if (updateOf(item)?.commitSha !== repo.commitSha)
      throw new Error("The repository changed meanwhile. Try again.");
    await extensionAnswers["extensions.change"](owner(), { id, change: { updated: true } });
    return { name: item.name, updated: true, version: repo.commitSha.slice(0, 7) };
  },

  async remove(input: Input) {
    const id = text(input.extensionId);
    const chrome = await chromeExtension(id);
    if (chrome) {
      await removeExtension(chrome.id);
      if ((await chromeExtensions()).some((item) => item.id === chrome.id))
        throw new Error(`${chrome.name} couldn't be removed. Try again.`);
      return {
        removed: chrome.name,
        ...(chrome.running ? { note: "It stops once Misty starts again." } : {}),
      };
    }
    const found = await extensionOf(input);
    const { hub, item } = found;
    if (!item.installed) throw new Error(`${item.name} isn't installed.`);
    if (item.kind === "skill") await needSkillChanges();
    if (isManaged(found)) {
      await deleteManagedSkill(item.id);
      extensionsChanged.run();
      return { removed: item.name };
    }
    const { config, removable } = await listed(hub, item);
    if (config) throw new Error(`${item.name} is an MCP server. Take it away with mcp_remove.`);
    if (!removable)
      throw new Error(
        `${item.name} lies in an agent program's or a project's own files, so it is deleted there. extensions_set_enabled turns it off.`,
      );
    await extensionAnswers["extensions.change"](owner(), { id, change: { installed: false } });
    return { removed: item.name };
  },
};
