import type {
  ListedExtensionRepo,
  ScannedExtensionRepo,
} from "@misty/agent-kit/extensions/extensionRequests";
import { directAppsAPI } from "@api/directApps";
import { catalogRows, skillsAndProjectAPI } from "@features/agents/skillLibrary";
import { OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import {
  fetchAndScanGitHubRepo,
  type AddedExtensionRepo,
  type ExtensionBinding,
} from "@features/settings/extensions/githubRepos";

/** The skills the agents find on this computer. An agent that can't be asked is left out. */
export async function readLocalSkills() {
  const results = await Promise.allSettled(
    OFFERED_ENGINES.map(async (engine) => ({
      engine,
      skills: await skillsAndProjectAPI.discoverEngineSkills(engine, ""),
    })),
  );
  return catalogRows(
    results.flatMap((result) => (result.status === "fulfilled" ? [result.value] : [])),
  );
}

/** The added repositories that have a newer version. One that can't be reached stays as it is. */
export async function findRepoUpdates(repos: readonly AddedExtensionRepo[]) {
  const found: Record<string, AddedExtensionRepo> = {};
  await Promise.all(
    repos.map(async (repo) => {
      const latest = await fetchAndScanGitHubRepo(repo.repoUrl).catch(() => null);
      if (latest && latest.commitSha !== repo.commitSha) found[repo.repoUrl] = latest;
    }),
  );
  return found;
}

export const listedRepo = (repo: AddedExtensionRepo): ListedExtensionRepo => ({
  url: repo.repoUrl,
  name: `${repo.owner}/${repo.repo}`,
  commit: repo.commitSha,
  extensions: repo.extensions.length,
});

/** What a scan found, as it is shown here and on the owner's other devices. */
export const scannedRepo = (repo: AddedExtensionRepo): ScannedExtensionRepo => ({
  ...listedRepo(repo),
  formats: repo.detectedFormats,
  verdict: repo.security.verdict,
  findings: repo.security.findings.slice(0, 100).map(({ message, path, severity }) => ({
    message,
    path,
    critical: severity === "critical",
  })),
});

const withItem = (list: readonly string[], item: string, present: boolean) =>
  present ? [...new Set([...list, item])] : list.filter((other) => other !== item);

/** What may use an extension after one switch was turned. */
export const changedBinding = (
  current: ExtensionBinding,
  change: { engine: string; on: boolean } | { bot: string; on: boolean },
): ExtensionBinding =>
  "engine" in change
    ? { ...current, engines: withItem(current.engines, change.engine, change.on) }
    : { ...current, bots: withItem(current.bots, change.bot, change.on) };

const pages = new Set<() => void>();

/** Another device changed an extension here, so an open Hub reads everything again. */
export const extensionsChanged = {
  run: () => pages.forEach((read) => read()),
  listen(read: () => void) {
    pages.add(read);
    return () => void pages.delete(read);
  },
};

export const signOutOfApp = (url: string | undefined) =>
  directAppsAPI.list().then(async (apps) => {
    const app = apps.find((item) => item.url === url);
    if (app) await directAppsAPI.disconnect(app.id);
    return Boolean(app);
  });
