import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import { useCachedResource } from "@api/cache/cachedResource";
import { agentAccountId } from "@features/agents";
import { directAppsAPI, listenDirectApps } from "@api/directApps";
import type { catalogRows } from "@features/agents/skillLibrary";
import { OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import { useMcpInventory } from "@features/agents/engine-config/mcpInventory";
import {
  fetchAndScanGitHubRepo,
  loadExtensionHubState,
  removeExtensionRepo,
  saveExtensionInstall,
  saveExtensionRepo,
  type AddedExtensionRepo,
  type ExtensionBinding,
  type ExtensionHubState,
} from "@features/settings/extensions/githubRepos";
import { useBotsStore } from "@features/agents/sessions";
import { desktopBotsPersistence } from "@features/agents/sessions/desktopPersistence";
import { openExternalLink } from "@shared/platform/openExternalLink";
import { changeBot } from "@features/bots/botCards";
import {
  extensionItems,
  type BotOption,
  type ExtensionHub,
  type ExtensionItemActions,
  type HubConnection,
} from "./extensionItems";
import { reportError } from "./hubDevice";
import {
  changedBinding,
  extensionsChanged,
  findRepoUpdates,
  listedRepo,
  readLocalSkills,
  scannedRepo,
} from "./hubSources";
import {
  BOT_SCOPE_ALL,
  deleteManagedSkill as deleteManagedSkillCmd,
  importLocalSkills as importLocalSkillsCmd,
  importNpxSkills as importNpxSkillsCmd,
  readProjectSkills,
  readSkillContent as readSkillContentCmd,
  saveCustomSkill,
  toggleBotInSkillScope,
  updateSkillFromSource,
  type ManagedSkillRecord,
  type ProjectSkillItem,
} from "./skillManagement";

type LoadedHubState = ExtensionHubState & {
  managedSkills?: ManagedSkillRecord[];
};

function without<T>(record: Record<string, T>, key: string): Record<string, T> {
  const { [key]: _removed, ...rest } = record;
  return rest;
}

const defaultBinding = (): ExtensionBinding => ({ engines: [...OFFERED_ENGINES], bots: [] });

function useBots(): {
  bots: BotOption[];
  botAllowedMcpByBot?: Record<string, readonly string[]>;
} {
  const botsById = useBotsStore((state) => state.botsById);
  const hydrated = useBotsStore((state) => state.hydrated);
  const [fallbackBots, setFallbackBots] = useState<BotOption[]>([]);

  useEffect(() => {
    const account = agentAccountId();
    if (!account) return;
    if (!hydrated) {
      void useBotsStore.getState().hydrate(account);
    }
    let active = true;
    void desktopBotsPersistence
      .list(account)
      .then((list) => {
        if (active) setFallbackBots(list.map((bot) => ({ id: bot.botId, name: bot.name })));
      })
      .catch(() => {
        // Graceful fallback when bots table is unavailable.
      });
    return () => {
      active = false;
    };
  }, [hydrated]);

  return useMemo(() => {
    const storeBots = Object.values(botsById)
      .filter((bot) => !bot.archived)
      .sort((a, b) => b.updatedAt - a.updatedAt);
    if (storeBots.length > 0) {
      const botAllowedMcpByBot: Record<string, readonly string[]> = {};
      for (const bot of storeBots) {
        botAllowedMcpByBot[bot.botId] = bot.card.allowed_mcp_servers ?? [];
      }
      return {
        bots: storeBots.map((bot) => ({ id: bot.botId, name: bot.name })),
        botAllowedMcpByBot,
      };
    }
    return { bots: fallbackBots, botAllowedMcpByBot: undefined };
  }, [botsById, fallbackBots]);
}

function useLocalAndProjectSkills() {
  const [localSkills, setLocalSkills] = useState<ReturnType<typeof catalogRows>>([]);
  const [projectSkills, setProjectSkills] = useState<ProjectSkillItem[]>([]);
  const reload = useCallback(async () => {
    const account = agentAccountId() ?? "";
    const [foundLocal, foundProject] = await Promise.all([
      readLocalSkills().catch(() => [] as ReturnType<typeof catalogRows>),
      readProjectSkills(account).catch(() => [] as ProjectSkillItem[]),
    ]);
    setLocalSkills(foundLocal);
    setProjectSkills(foundProject);
  }, []);

  useEffect(() => {
    let active = true;
    const account = agentAccountId() ?? "";
    void Promise.all([
      readLocalSkills().catch(() => [] as ReturnType<typeof catalogRows>),
      readProjectSkills(account).catch(() => [] as ProjectSkillItem[]),
    ]).then(([foundLocal, foundProject]) => {
      if (!active) return;
      setLocalSkills(foundLocal);
      setProjectSkills(foundProject);
    });
    return () => {
      active = false;
    };
  }, []);

  return { localSkills, projectSkills, reloadSkills: reload };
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
export function useExtensionHub(): ExtensionHub {
  const [busyId, setBusyId] = useState<string | null>(null);
  const [repos, setRepos] = useState<AddedExtensionRepo[]>([]);
  const [pendingUpdates, setPendingUpdates] = useState<Record<string, AddedExtensionRepo>>({});
  const [installedIds, setInstalledIds] = useState<string[]>([]);
  const [bindings, setBindings] = useState<Record<string, ExtensionBinding>>({});
  const [managedSkills, setManagedSkills] = useState<ManagedSkillRecord[]>([]);
  const selfNotifyingRef = useRef(false);
  const { bots, botAllowedMcpByBot } = useBots();
  const { localSkills, projectSkills, reloadSkills } = useLocalAndProjectSkills();
  const { inventory, reload: reloadInventory } = useMcpInventory(null);
  const { connections, reload: reloadConnections } = useDirectConnections();

  const notifyPeers = useCallback(() => {
    selfNotifyingRef.current = true;
    try {
      extensionsChanged.run();
    } finally {
      selfNotifyingRef.current = false;
    }
  }, []);

  const readHubState = useCallback(
    () =>
      loadExtensionHubState()
        .then((loaded) => {
          const full = loaded as LoadedHubState;
          setRepos(full.repos);
          setInstalledIds(full.installedIds);
          setBindings(full.bindings);
          setManagedSkills(full.managedSkills ?? []);
        })
        .catch(() => {
          // Non-native/signed-out contexts start empty.
        }),
    [],
  );

  useEffect(() => {
    let active = true;
    const read = () =>
      void loadExtensionHubState()
        .then((loaded) => {
          if (!active) return;
          const full = loaded as LoadedHubState;
          setRepos(full.repos);
          setInstalledIds(full.installedIds);
          setBindings(full.bindings);
          setManagedSkills(full.managedSkills ?? []);
        })
        .catch(() => {
          // Non-native/signed-out contexts start empty.
        });
    read();
    const stop = extensionsChanged.listen(() => {
      if (selfNotifyingRef.current) return;
      read();
      void reloadSkills();
      void reloadInventory();
      void reloadConnections();
    });
    return () => {
      active = false;
      stop();
    };
  }, [reloadConnections, reloadInventory, reloadSkills]);

  const saveRepo = useCallback(
    (repo: AddedExtensionRepo) => {
      setRepos((prev) => [repo, ...prev.filter((other) => other.repoUrl !== repo.repoUrl)]);
      setPendingUpdates((prev) => without(prev, repo.repoUrl));
      void saveExtensionRepo(repo)
        .then(() => notifyPeers())
        .catch(reportError);
    },
    [notifyPeers],
  );

  const removeRepo = useCallback(
    (repoUrl: string) => {
      setRepos((prev) => prev.filter((repo) => repo.repoUrl !== repoUrl));
      setPendingUpdates((prev) => without(prev, repoUrl));
      void removeExtensionRepo(repoUrl)
        .then(() => notifyPeers())
        .catch(reportError);
    },
    [notifyPeers],
  );

  const scanned = useRef(new Map<string, AddedExtensionRepo>());
  const scanRepo = useCallback(async (url: string) => {
    const repo = await fetchAndScanGitHubRepo(url);
    scanned.current.set(repo.repoUrl, repo);
    return scannedRepo(repo);
  }, []);
  const addRepo = useCallback(
    async ({ url }: { url: string }) => {
      const repo = scanned.current.get(url);
      if (repo) saveRepo(repo);
    },
    [saveRepo],
  );

  const refresh = async () => {
    void readHubState();
    void reloadSkills();
    void reloadInventory();
    void reloadConnections();
    if (repos.length === 0) return;
    const found = await findRepoUpdates(repos);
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
      setInstalledIds((prev) =>
        installed ? [...new Set([...prev, id])] : prev.filter((other) => other !== id),
      );
      void saveExtensionInstall({
        extensionId: id,
        installed,
        ...(bindings[id] ?? defaultBinding()),
      })
        .then(() => notifyPeers())
        .catch(reportError);
    },
    [bindings, notifyPeers],
  );

  const setBinding = useCallback(
    (id: string, binding: ExtensionBinding, forceInstalled = false) => {
      setBindings((prev) => ({ ...prev, [id]: binding }));
      void saveExtensionInstall({
        extensionId: id,
        installed: forceInstalled || installedIds.includes(id),
        ...binding,
      })
        .then(() => notifyPeers())
        .catch(reportError);
    },
    [installedIds, notifyPeers],
  );

  const reloadAllManaged = useCallback(async () => {
    await Promise.all([readHubState(), reloadSkills()]);
    notifyPeers();
  }, [notifyPeers, readHubState, reloadSkills]);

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
        notifyPeers();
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
      deleteManagedSkill: async (skillId, name) => {
        setBusyId(skillId);
        try {
          await deleteManagedSkillCmd(skillId);
          await reloadAllManaged();
          notify({ message: `Deleted ${name}.` });
        } catch (cause) {
          reportError(cause);
        } finally {
          setBusyId((prev) => (prev === skillId ? null : prev));
        }
      },
      editSkill: async (skillId, input) => {
        setBusyId(skillId);
        try {
          const saved = await saveCustomSkill({
            skillId,
            name: input.name,
            description: input.description,
            instructions: input.instructions,
            overwrite: true,
          });
          await reloadAllManaged();
          notify({ message: `Saved ${saved.name}.` });
        } finally {
          setBusyId((prev) => (prev === skillId ? null : prev));
        }
      },
      updateManagedSkill: async (skillId, force = false) => {
        setBusyId(skillId);
        try {
          const result = await updateSkillFromSource(skillId, force);
          if (result.status === "updated") {
            await reloadAllManaged();
            notify({ message: result.message || "Updated skill from source." });
          } else if (result.status === "up_to_date") {
            notify({ message: result.message || "Skill is already up to date." });
          }
          return result;
        } catch (cause) {
          reportError(cause);
        } finally {
          setBusyId((prev) => (prev === skillId ? null : prev));
        }
      },
    };
  }, [notifyPeers, pendingUpdates, reloadAllManaged, reloadConnections, saveRepo, setInstalled]);

  const items = useMemo(
    () =>
      extensionItems(
        {
          localServers: (inventory?.engines ?? []).flatMap((engine) => engine.config.entries),
          localSkills,
          managedSkills,
          projectSkills,
          connections: connections ?? [],
          repos,
          pendingUpdates,
          installedIds,
          bindings,
          botAllowedMcpByBot,
        },
        actions,
      ),
    [
      inventory,
      localSkills,
      managedSkills,
      projectSkills,
      connections,
      repos,
      pendingUpdates,
      installedIds,
      bindings,
      botAllowedMcpByBot,
      actions,
    ],
  );

  // A switch starts from what the row shows, which for a CLI's own server is only that CLI.
  const change = (id: string, what: Parameters<typeof changedBinding>[1]) => {
    const item = items.find((other) => other.id === id);
    const shown = item && { engines: item.enabledEngines, bots: item.enabledBots };
    setBinding(id, changedBinding(shown ?? bindings[id] ?? defaultBinding(), what));
  };
  const toggleEngine = (id: string, engine: string, on: boolean) => change(id, { engine, on });

  const setSkillBots = useCallback(
    (id: string, nextBots: string[]) => {
      const item = items.find((other) => other.id === id);
      const engines = bindings[id]?.engines ?? item?.enabledEngines ?? [...OFFERED_ENGINES];
      setBinding(id, { engines, bots: nextBots }, Boolean(item?.installed));
    },
    [bindings, items, setBinding],
  );

  const toggleBot = (id: string, botId: string, on: boolean) => {
    const item = items.find((other) => other.id === id);
    if (item?.kind === "mcp") {
      const bot = useBotsStore.getState().botsById[botId];
      if (!bot) {
        reportError("Open Bots once to load this Bot’s signed card before changing MCP access.");
        return;
      }
      const currentAllowed = bot.card.allowed_mcp_servers ?? [];
      const nextAllowed = on
        ? [...new Set([...currentAllowed, id])]
        : currentAllowed.filter((entry) => entry !== id);
      const nextCardValue = nextAllowed.length > 0 ? nextAllowed : undefined;
      setBusyId(id);
      void changeBot(
        botId,
        { card: { allowed_mcp_servers: nextCardValue } },
        on ? `Allow ${bot.name} to use ${item.name}` : `Remove ${item.name} from ${bot.name}`,
      )
        .then(async () => {
          const currentBinding = bindings[id] ?? {
            engines: item.enabledEngines,
            bots: item.enabledBots,
          };
          const cleanBots = currentBinding.bots.filter((entry) => entry !== BOT_SCOPE_ALL);
          const nextBinding = changedBinding(
            { ...currentBinding, bots: cleanBots },
            { bot: botId, on },
          );
          setBindings((prev) => ({ ...prev, [id]: nextBinding }));
          await saveExtensionInstall({
            extensionId: id,
            installed: installedIds.includes(id) || item.installed,
            ...nextBinding,
          });
          notifyPeers();
          notify({
            message: on
              ? `${bot.name} can now use ${item.name}.`
              : `Removed ${item.name} from ${bot.name}.`,
          });
        })
        .catch(reportError)
        .finally(() => setBusyId((prev) => (prev === id ? null : prev)));
      return;
    }

    if (item?.kind === "skill") {
      const currentBots = bindings[id]?.bots ?? item.enabledBots;
      const nextBots = toggleBotInSkillScope(
        currentBots,
        botId,
        on,
        bots.map((entry) => entry.id),
      );
      setSkillBots(id, nextBots);
      return;
    }

    change(id, { bot: botId, on });
  };

  const importLocalSkills = useCallback(
    async (params: { folderPath: string; selectedSlugs?: string[]; previewOnly?: boolean }) => {
      const result = await importLocalSkillsCmd(params);
      if (!params.previewOnly && result.imported.length > 0) {
        await reloadAllManaged();
        notify({
          message: `Imported ${result.imported.length} skill${result.imported.length === 1 ? "" : "s"}.`,
        });
      }
      return result;
    },
    [reloadAllManaged],
  );

  const importNpxSkills = useCallback(
    async (params: { source: string; selectedSlugs?: string[]; previewOnly?: boolean }) => {
      const result = await importNpxSkillsCmd(params);
      if (!params.previewOnly && result.imported.length > 0) {
        await reloadAllManaged();
        notify({
          message: `Imported ${result.imported.length} skill${result.imported.length === 1 ? "" : "s"}.`,
        });
      }
      return result;
    },
    [reloadAllManaged],
  );

  const createSkill = useCallback(
    async (input: { name: string; description: string; instructions: string }) => {
      const created = await saveCustomSkill({
        name: input.name,
        description: input.description,
        instructions: input.instructions,
        overwrite: false,
      });
      await reloadAllManaged();
      notify({ message: `Created skill ${created.name}.` });
      return created;
    },
    [reloadAllManaged],
  );

  const readSkillContent = useCallback(
    (extensionId: string) => readSkillContentCmd(extensionId),
    [],
  );

  const listedRepos = useMemo(() => repos.map(listedRepo), [repos]);
  return {
    items,
    bots,
    repos: listedRepos,
    busyId,
    refresh,
    scanRepo,
    addRepo,
    removeRepo,
    toggleEngine,
    toggleBot,
    setSkillBots,
    importLocalSkills,
    importNpxSkills,
    createSkill,
    readSkillContent,
  };
}
