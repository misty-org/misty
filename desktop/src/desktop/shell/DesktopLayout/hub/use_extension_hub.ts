import { useCallback, useEffect, useMemo, useState } from "react";
import { notify } from "@misty/ui";
import { useCachedResource } from "@/api/cache/cached_resource";
import { agentAccountId, directAppsAPI, listenDirectApps } from "@/features/agents";
import { catalogRows, skillsAndProjectAPI } from "@/features/agents/skill_library";
import { OFFERED_ENGINES } from "@/features/engine-config/channels";
import { useMcpInventory } from "@/features/engine-config/mcp_inventory";
import {
  fetchAndScanGitHubRepo,
  loadExtensionHubState,
  removeExtensionRepo,
  saveExtensionInstall,
  saveExtensionRepo,
  type AddedExtensionRepo,
  type ExtensionBinding,
} from "@/features/extensions/github_repos";
import { desktopBotsPersistence } from "@/features/sessions/desktop_persistence";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  extensionItems,
  type BotOption,
  type ExtensionItemActions,
  type HubConnection,
} from "./extension_items";

function reportError(cause: unknown) {
  notify({ message: cause instanceof Error ? cause.message : String(cause), tone: "error" });
}

function without<T>(record: Record<string, T>, key: string): Record<string, T> {
  const { [key]: _removed, ...rest } = record;
  return rest;
}

const withItem = (list: readonly string[], item: string, present: boolean) =>
  present ? [...new Set([...list, item])] : list.filter((other) => other !== item);

const defaultBinding = (): ExtensionBinding => ({ engines: [...OFFERED_ENGINES], bots: [] });

function useBots(): BotOption[] {
  const [bots, setBots] = useState<BotOption[]>([]);
  useEffect(() => {
    const account = agentAccountId();
    if (!account) return;
    let active = true;
    void desktopBotsPersistence
      .list(account)
      .then((list) => {
        if (active) setBots(list.map((bot) => ({ id: bot.botId, name: bot.name })));
      })
      .catch(() => {
        // Graceful fallback when bots table is unavailable.
      });
    return () => {
      active = false;
    };
  }, []);
  return bots;
}

function useLocalSkills() {
  const [skills, setSkills] = useState<ReturnType<typeof catalogRows>>([]);
  useEffect(() => {
    let active = true;
    void Promise.allSettled(
      OFFERED_ENGINES.map(async (engine) => ({
        engine,
        skills: await skillsAndProjectAPI.discoverEngineSkills(engine, ""),
      })),
    ).then((results) => {
      if (!active) return;
      setSkills(
        catalogRows(
          results.flatMap((result) => (result.status === "fulfilled" ? [result.value] : [])),
        ),
      );
    });
    return () => {
      active = false;
    };
  }, []);
  return skills;
}

function useDirectConnections() {
  const { data, reload } = useCachedResource(
    "direct-apps/connections",
    () => directAppsAPI.list(),
    { persist: "device" },
  );
  useEffect(() => {
    const stop = listenDirectApps((outcome) => {
      if (!outcome.ok) {
        notify({ message: outcome.message ?? "The sign-in didn’t finish.", tone: "error" });
      }
      void reload();
    });
    return () => {
      void stop.then((unlisten) => unlisten());
    };
  }, [reload]);
  return { connections: data, reload };
}

/** Everything the Hub lists and what its rows can do: this computer's servers and skills, the
 * official directory, and the extensions of the GitHub repos the person added. */
export function useExtensionHub() {
  const [busyId, setBusyId] = useState<string | null>(null);
  const [repos, setRepos] = useState<AddedExtensionRepo[]>([]);
  const [pendingUpdates, setPendingUpdates] = useState<Record<string, AddedExtensionRepo>>({});
  const [installedIds, setInstalledIds] = useState<string[]>([]);
  const [bindings, setBindings] = useState<Record<string, ExtensionBinding>>({});
  const bots = useBots();
  const localSkills = useLocalSkills();
  const { inventory, reload: reloadInventory } = useMcpInventory(null);
  const { connections, reload: reloadConnections } = useDirectConnections();

  useEffect(() => {
    let active = true;
    void loadExtensionHubState()
      .then((loaded) => {
        if (!active) return;
        setRepos(loaded.repos);
        setInstalledIds(loaded.installedIds);
        setBindings(loaded.bindings);
      })
      .catch(() => {
        // Non-native/signed-out contexts start empty.
      });
    return () => {
      active = false;
    };
  }, []);

  const saveRepo = useCallback((repo: AddedExtensionRepo) => {
    setRepos((prev) => [repo, ...prev.filter((other) => other.repoUrl !== repo.repoUrl)]);
    setPendingUpdates((prev) => without(prev, repo.repoUrl));
    void saveExtensionRepo(repo).catch(reportError);
  }, []);

  const removeRepo = useCallback((repoUrl: string) => {
    setRepos((prev) => prev.filter((repo) => repo.repoUrl !== repoUrl));
    setPendingUpdates((prev) => without(prev, repoUrl));
    void removeExtensionRepo(repoUrl).catch(reportError);
  }, []);

  const refresh = async () => {
    void reloadInventory();
    void reloadConnections();
    if (repos.length === 0) return;
    const found: Record<string, AddedExtensionRepo> = {};
    await Promise.all(
      repos.map(async (repo) => {
        try {
          const latest = await fetchAndScanGitHubRepo(repo.repoUrl);
          if (latest.commitSha !== repo.commitSha) found[repo.repoUrl] = latest;
        } catch {
          // Leave existing pinned repo intact on network failure.
        }
      }),
    );
    setPendingUpdates(found);
    const count = Object.keys(found).length;
    notify({
      message:
        count > 0
          ? `${count} extension repo update${count === 1 ? "" : "s"} available.`
          : "All extension repos are up to date.",
    });
  };

  const setInstalled = useCallback(
    (id: string, installed: boolean) => {
      setInstalledIds((prev) => withItem(prev, id, installed));
      void saveExtensionInstall({
        extensionId: id,
        installed,
        ...(bindings[id] ?? defaultBinding()),
      }).catch(reportError);
    },
    [bindings],
  );

  const setBinding = (id: string, binding: ExtensionBinding) => {
    setBindings((prev) => ({ ...prev, [id]: binding }));
    void saveExtensionInstall({
      extensionId: id,
      installed: installedIds.includes(id),
      ...binding,
    }).catch(reportError);
  };

  const toggleEngine = (id: string, engineId: string, enabled: boolean) => {
    const current = bindings[id] ?? defaultBinding();
    setBinding(id, { ...current, engines: withItem(current.engines, engineId, enabled) });
  };

  const toggleBot = (id: string, botId: string, enabled: boolean) => {
    const current = bindings[id] ?? defaultBinding();
    setBinding(id, { ...current, bots: withItem(current.bots, botId, enabled) });
  };

  const actions = useMemo<ExtensionItemActions>(() => {
    const connect = async (id: string, url: string, name: string, onOpened?: () => void) => {
      setBusyId(id);
      try {
        const signIn = await directAppsAPI.connect(url, name);
        await openExternalLink(signIn.url);
        onOpened?.();
      } catch (cause) {
        reportError(cause);
      } finally {
        setBusyId(null);
      }
    };
    return {
      connectApp: (id, url, name) => connect(id, url, name),
      disconnectApp: async (connection: HubConnection) => {
        await directAppsAPI.disconnect(connection.id);
        await reloadConnections();
        notify({ message: `Disconnected ${connection.name}.` });
      },
      installFromRepo: async (repo, extension, remoteUrl) => {
        if (repo.security.verdict === "blocked") {
          notify({
            message: "Blocked by security scan. Open extension repos to inspect findings.",
            tone: "error",
          });
          return;
        }
        if (remoteUrl) {
          await connect(extension.id, remoteUrl, extension.name, () =>
            setInstalled(extension.id, true),
          );
          return;
        }
        setInstalled(extension.id, true);
        notify({ message: `Installed ${extension.name}.` });
      },
      uninstall: (id, name) => {
        setInstalled(id, false);
        notify({ message: `Uninstalled ${name}.` });
      },
      updateRepo: (repoUrl) => {
        const next = pendingUpdates[repoUrl];
        if (!next) return;
        if (next.security.verdict === "blocked") {
          notify({
            message: "Update blocked by security scan. Open extension repos to review findings.",
            tone: "error",
          });
          return;
        }
        saveRepo(next);
        notify({
          message: `Updated ${next.owner}/${next.repo} to ${next.commitSha.slice(0, 7)}.`,
        });
      },
    };
  }, [pendingUpdates, reloadConnections, saveRepo, setInstalled]);

  const items = useMemo(
    () =>
      extensionItems(
        {
          localServers: (inventory?.engines ?? []).flatMap((engine) => engine.config.entries),
          localSkills,
          connections: connections ?? [],
          repos,
          pendingUpdates,
          installedIds,
          bindings,
        },
        actions,
      ),
    [inventory, localSkills, connections, repos, pendingUpdates, installedIds, bindings, actions],
  );

  return { items, bots, repos, busyId, refresh, saveRepo, removeRepo, toggleEngine, toggleBot };
}
