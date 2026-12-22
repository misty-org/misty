import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Folder, GitBranch, Plus, RefreshCw, Sparkles } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  EmptyState,
  FramedBar,
  FramedPage,
  IconButton,
  Mark,
  SearchField,
  Text,
  hasMark,
  notify,
} from "@misty/ui";
import { useCachedResource } from "@/api/cache/cached_resource";
import { directAppsAPI, listenDirectApps } from "@/features/agents";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import {
  skillsAndProjectAPI,
  type SharedSkillEntry,
  catalogRows,
} from "@/features/agents/skill_library";
import { ENGINE_NAMES, OFFERED_ENGINES, type EngineId } from "@/features/engine-config/channels";
import {
  OFFICIAL_REMOTE_MCP_DIRECTORY,
  engineLabel,
  useMcpInventory,
} from "@/features/engine-config/mcp_inventory";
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
import { globalPagePath } from "./shell_modes";
import { markForEngine, markForMcp } from "./hub/brand_helpers";
import {
  ExtensionDetailDialog,
  type BotOption,
  type UnifiedExtensionItem,
} from "./hub/ExtensionDetailDialog";
import { ExtensionReposDialog } from "./hub/ExtensionReposDialog";

export type HubTab = "installed" | "available" | "updates" | "all";

const HUB_TABS: readonly { value: HubTab; label: string }[] = [
  { value: "installed", label: "Installed" },
  { value: "available", label: "Available" },
  { value: "updates", label: "Updates" },
  { value: "all", label: "All" },
];

function hubTab(route: string): HubTab {
  const tab = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "").get("tab");
  if (tab === "available" || tab === "updates" || tab === "all") return tab;
  if (tab === "mcp") return "available";
  return "installed";
}

export function HubPage({ scope: _scope, route }: { scope: string; route: string }) {
  const navigate = useNavigate();
  const tab = hubTab(route);
  const [query, setQuery] = useState("");
  const [reposOpen, setReposOpen] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const [repos, setRepos] = useState<AddedExtensionRepo[]>([]);
  const [pendingUpdates, setPendingUpdates] = useState<Record<string, AddedExtensionRepo>>({});
  const [installedIds, setInstalledIds] = useState<string[]>([]);
  const [bindings, setBindings] = useState<Record<string, ExtensionBinding>>({});
  const [bots, setBots] = useState<BotOption[]>([]);
  const [skillCount, setSkillCount] = useState(0);
  const [localSkillItems, setLocalSkillItems] = useState<UnifiedExtensionItem[]>([]);

  const { inventory, reload: reloadInventory } = useMcpInventory(null);
  const { data: connections, reload: reloadConnections } = useCachedResource(
    "direct-apps/connections",
    () => directAppsAPI.list(),
    { persist: "device" },
  );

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
    const account = agentAccountId();
    if (account) {
      void desktopBotsPersistence
        .list(account)
        .then((list) => {
          if (!active) return;
          setBots(list.map((bot) => ({ id: bot.botId, name: bot.name })));
        })
        .catch(() => {
          // Graceful fallback when bots table is unavailable.
        });
    }
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    const stop = listenDirectApps((outcome) => {
      if (!outcome.ok) {
        notify({ message: outcome.message ?? "The sign-in didn’t finish.", tone: "error" });
      }
      void reloadConnections();
    });
    return () => {
      void stop.then((unlisten) => unlisten());
    };
  }, [reloadConnections]);

  useEffect(() => {
    let active = true;
    void Promise.allSettled(
      OFFERED_ENGINES.map(async (engine) => ({
        engine,
        skills: await skillsAndProjectAPI.discoverEngineSkills(engine, ""),
      })),
    ).then((results) => {
      if (!active) return;
      const rows = catalogRows(
        results.flatMap((result) =>
          result.status === "fulfilled"
            ? [result.value as { engine: EngineId; skills: SharedSkillEntry[] }]
            : [],
        ),
      );
      setSkillCount(rows.length);
      setLocalSkillItems(
        rows.map((skill) => {
          const id = `local-skill:${skill.id}`;
          return {
            id,
            name: skill.name,
            kind: "skill" as const,
            source: "Local CLI",
            description: skill.description || `Discovered at ${skill.skillFilePath}`,
            mark: markForEngine(skill.providers[0]?.id),
            installed: true,
            path: skill.skillFilePath,
            enabledEngines: bindings[id]?.engines ?? skill.providers.map((p) => p.id),
            enabledBots: bindings[id]?.bots ?? [],
          };
        }),
      );
    });
    return () => {
      active = false;
    };
  }, [bindings]);

  const handleSaveRepo = (repo: AddedExtensionRepo) => {
    setRepos((prev) => [repo, ...prev.filter((r) => r.repoUrl !== repo.repoUrl)]);
    setPendingUpdates((prev) => {
      const next = { ...prev };
      delete next[repo.repoUrl];
      return next;
    });
    void saveExtensionRepo(repo).catch((cause) => {
      notify({
        message: cause instanceof Error ? cause.message : String(cause),
        tone: "error",
      });
    });
  };

  const handleRemoveRepo = (repoUrl: string) => {
    setRepos((prev) => prev.filter((r) => r.repoUrl !== repoUrl));
    setPendingUpdates((prev) => {
      const next = { ...prev };
      delete next[repoUrl];
      return next;
    });
    void removeExtensionRepo(repoUrl).catch((cause) => {
      notify({
        message: cause instanceof Error ? cause.message : String(cause),
        tone: "error",
      });
    });
  };

  const handleRefreshAll = async () => {
    void reloadInventory();
    void reloadConnections();
    if (repos.length === 0) return;
    const foundUpdates: Record<string, AddedExtensionRepo> = {};
    await Promise.all(
      repos.map(async (repo) => {
        try {
          const latest = await fetchAndScanGitHubRepo(repo.repoUrl);
          if (latest.commitSha !== repo.commitSha) {
            foundUpdates[repo.repoUrl] = latest;
          }
        } catch {
          // Leave existing pinned repo intact on network failure.
        }
      }),
    );
    setPendingUpdates(foundUpdates);
    const count = Object.keys(foundUpdates).length;
    notify({
      message:
        count > 0
          ? `${count} extension repo update${count === 1 ? "" : "s"} available.`
          : "All extension repos are up to date.",
    });
  };

  const applyRepoUpdate = async (repoUrl: string) => {
    const next = pendingUpdates[repoUrl];
    if (!next) return;
    if (next.security.verdict === "blocked") {
      notify({
        message: "Update blocked by security scan. Open extension repos to review findings.",
        tone: "error",
      });
      return;
    }
    handleSaveRepo(next);
    notify({ message: `Updated ${next.owner}/${next.repo} to ${next.commitSha.slice(0, 7)}.` });
  };

  const toggleInstalled = (id: string, install: boolean) => {
    const next = install
      ? [...new Set([...installedIds, id])]
      : installedIds.filter((item) => item !== id);
    const current = bindings[id] ?? { engines: [...OFFERED_ENGINES], bots: [] };
    setInstalledIds(next);
    void saveExtensionInstall({
      extensionId: id,
      installed: install,
      engines: current.engines,
      bots: current.bots,
    }).catch((cause) => {
      notify({
        message: cause instanceof Error ? cause.message : String(cause),
        tone: "error",
      });
    });
  };

  const persistBinding = (itemId: string, nextBinding: ExtensionBinding) => {
    setBindings((prev) => ({ ...prev, [itemId]: nextBinding }));
    void saveExtensionInstall({
      extensionId: itemId,
      installed: installedIds.includes(itemId),
      engines: nextBinding.engines,
      bots: nextBinding.bots,
    }).catch((cause) => {
      notify({
        message: cause instanceof Error ? cause.message : String(cause),
        tone: "error",
      });
    });
  };

  const toggleEngineBinding = (itemId: string, engineId: string, enabled: boolean) => {
    const current = bindings[itemId] ?? { engines: [...OFFERED_ENGINES], bots: [] };
    const nextEngines = enabled
      ? [...new Set([...current.engines, engineId])]
      : current.engines.filter((e) => e !== engineId);
    persistBinding(itemId, { ...current, engines: nextEngines });
  };

  const toggleBotBinding = (itemId: string, botId: string, enabled: boolean) => {
    const current = bindings[itemId] ?? { engines: [...OFFERED_ENGINES], bots: [] };
    const nextBots = enabled
      ? [...new Set([...current.bots, botId])]
      : current.bots.filter((b) => b !== botId);
    persistBinding(itemId, { ...current, bots: nextBots });
  };

  const items = useMemo<UnifiedExtensionItem[]>(() => {
    const out: UnifiedExtensionItem[] = [];

    // 1. Built-in Local Source row
    out.push({
      id: "builtin:local-source",
      name: "Local Source",
      kind: "builtin",
      source: `Built-in · ${skillCount} local skill${skillCount === 1 ? "" : "s"}`,
      description: "Skills and MCP configs discovered automatically on this computer.",
      installed: true,
      builtin: true,
      enabledEngines: [...OFFERED_ENGINES],
      enabledBots: [],
    });

    // 2. Local CLI MCP servers
    const localMcps = (inventory?.engines ?? []).flatMap((engine) => engine.config.entries);
    for (const entry of localMcps) {
      const id = `local-mcp:${entry.id}`;
      out.push({
        id,
        name: entry.name,
        kind: "mcp",
        source: `${engineLabel[entry.engine]} · ${entry.transport ?? "mcp"}`,
        description: entry.url ?? entry.command ?? "Local MCP server",
        mark: markForEngine(entry.engine),
        installed: true,
        url: entry.url ?? undefined,
        path: entry.command ?? undefined,
        writable: entry.writable,
        enabledEngines: bindings[id]?.engines ?? [entry.engine],
        enabledBots: bindings[id]?.bots ?? [],
      });
    }

    // 3. Discovered local skills
    out.push(...localSkillItems);

    // 4. Official Remote MCP directory
    for (const entry of OFFICIAL_REMOTE_MCP_DIRECTORY) {
      const conn = (connections ?? []).find((app) => app.url === entry.url);
      const id = `remote:${entry.id}`;
      out.push({
        id,
        name: entry.name,
        kind: "mcp",
        source: `${entry.publisher} · Remote MCP`,
        description: entry.description,
        mark: markForMcp(entry.id),
        installed: Boolean(conn),
        connected: Boolean(conn),
        url: entry.url,
        enabledEngines: bindings[id]?.engines ?? [...OFFERED_ENGINES],
        enabledBots: bindings[id]?.bots ?? [],
        onPrimaryAction: async () => {
          setBusyId(id);
          try {
            const { url } = await directAppsAPI.connect(entry.url, entry.name);
            await openExternalLink(url);
          } catch (cause) {
            notify({
              message: cause instanceof Error ? cause.message : String(cause),
              tone: "error",
            });
          } finally {
            setBusyId(null);
          }
        },
        onUninstall: conn
          ? async () => {
              await directAppsAPI.disconnect(conn.id);
              await reloadConnections();
              notify({ message: `Disconnected ${conn.name}.` });
            }
          : undefined,
      });
    }

    // 5. Extensions pulled from added GitHub repos
    for (const repo of repos) {
      const pending = pendingUpdates[repo.repoUrl];
      for (const ext of repo.extensions) {
        const installed = installedIds.includes(ext.id);
        const remoteUrl =
          ext.kind === "mcp" && ext.transport.type !== "stdio" ? ext.transport.url : undefined;
        const commandSummary =
          ext.kind === "mcp" && ext.transport.type === "stdio"
            ? [ext.transport.command, ...(ext.transport.args ?? [])].join(" ")
            : undefined;
        const connected = remoteUrl
          ? (connections ?? []).some((app) => app.url === remoteUrl)
          : false;

        out.push({
          id: ext.id,
          name: ext.name,
          kind: ext.kind,
          source: `${repo.owner}/${repo.repo}`,
          description: ext.description,
          version: ext.version,
          mark: ext.kind === "mcp" ? markForMcp(ext.name) : undefined,
          installed: installed || connected,
          connected,
          securityVerdict: repo.security.verdict,
          hasUpdate: Boolean(pending && (installed || connected)),
          updateCommitSha: pending?.commitSha,
          path: ext.kind === "skill" ? ext.path : undefined,
          url: remoteUrl,
          commandSummary,
          enabledEngines: bindings[ext.id]?.engines ?? [...OFFERED_ENGINES],
          enabledBots: bindings[ext.id]?.bots ?? [],
          onPrimaryAction: async () => {
            if (repo.security.verdict === "blocked") {
              notify({
                message: "Blocked by security scan. Open extension repos to inspect findings.",
                tone: "error",
              });
              return;
            }
            if (remoteUrl) {
              setBusyId(ext.id);
              try {
                const { url } = await directAppsAPI.connect(remoteUrl, ext.name);
                await openExternalLink(url);
                toggleInstalled(ext.id, true);
              } catch (cause) {
                notify({
                  message: cause instanceof Error ? cause.message : String(cause),
                  tone: "error",
                });
              } finally {
                setBusyId(null);
              }
              return;
            }
            toggleInstalled(ext.id, true);
            notify({ message: `Installed ${ext.name}.` });
          },
          onUpdate: pending ? () => void applyRepoUpdate(repo.repoUrl) : undefined,
          onUninstall: () => {
            toggleInstalled(ext.id, false);
            notify({ message: `Uninstalled ${ext.name}.` });
          },
        });
      }
    }

    return out;
  }, [
    skillCount,
    inventory,
    localSkillItems,
    connections,
    repos,
    pendingUpdates,
    installedIds,
    bindings,
    reloadConnections,
  ]);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter((item) => {
      if (tab === "installed" && !item.installed) return false;
      if (tab === "available" && item.installed) return false;
      if (tab === "updates" && !item.hasUpdate) return false;
      if (!q) return true;
      return `${item.name} ${item.source} ${item.description} ${item.kind}`
        .toLowerCase()
        .includes(q);
    });
  }, [items, tab, query]);

  const selectedItem = selectedId ? items.find((item) => item.id === selectedId) : undefined;

  return (
    <FramedPage
      toolbar={
        <FramedBar
          aria-label="Extensions navigation"
          start={
            <div className="flex items-center gap-3">
              <Text size="meta" weight="medium" className="hidden sm:inline">
                Extensions
              </Text>
              <ChoiceGroup<HubTab>
                label="Extension views"
                track="bare"
                value={tab}
                onChange={(next) =>
                  navigate(`${globalPagePath("hub")}?tab=${next}`, { replace: true })
                }
                options={HUB_TABS}
              />
            </div>
          }
        >
          <div className="flex items-center gap-1">
            <SearchField
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              placeholder="Search"
              containerClassName="w-36 sm:w-48"
            />
            <IconButton label="Add GitHub repo" onClick={() => setReposOpen(true)}>
              <Plus />
            </IconButton>
            <IconButton label="Extension repos" onClick={() => setReposOpen(true)}>
              <GitBranch />
            </IconButton>
            <IconButton label="Refresh" onClick={() => void handleRefreshAll()}>
              <RefreshCw />
            </IconButton>
          </div>
        </FramedBar>
      }
    >
      <div className="misty-scrollbar-stable h-full min-h-0 overflow-y-auto px-4 py-2 sm:px-6">
        {visible.length === 0 ? (
          <EmptyState
            title={
              tab === "updates"
                ? "Everything is up to date"
                : tab === "available"
                  ? "No matching extensions"
                  : "No extensions installed"
            }
            line={
              tab === "updates"
                ? "All connected MCP servers and extension repos are current."
                : "Add a GitHub repo with + or try clearing your search."
            }
          />
        ) : (
          <div className="flex flex-col">
            {visible.map((item) => {
              const showMark = Boolean(item.mark && hasMark(item.mark));
              const activeEngines =
                item.installed && item.enabledEngines.length > 0 && !item.builtin
                  ? item.enabledEngines.length === OFFERED_ENGINES.length
                    ? "All engines"
                    : item.enabledEngines.map((id) => ENGINE_NAMES[id as EngineId] ?? id).join(", ")
                  : null;
              return (
                <div
                  key={item.id}
                  role="button"
                  tabIndex={0}
                  onClick={() => setSelectedId(item.id)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      setSelectedId(item.id);
                    }
                  }}
                  className="flex cursor-pointer items-center justify-between gap-4 rounded-md px-3 py-2.5 transition-colors hover:bg-white/[0.045]"
                >
                  <div className="flex min-w-0 items-center gap-3">
                    <div className="flex size-6 shrink-0 items-center justify-center">
                      {showMark ? (
                        <Mark of={item.mark!} size={20} />
                      ) : item.kind === "builtin" ? (
                        <Folder className="size-5 text-muted" />
                      ) : (
                        <Sparkles className="size-5 text-tone-violet" />
                      )}
                    </div>
                    <div className="min-w-0">
                      <div className="flex items-center gap-2 truncate text-sm font-medium text-cream">
                        <span className="truncate">{item.name}</span>
                        {item.hasUpdate ? (
                          <span
                            className="size-1.5 shrink-0 rounded-full bg-tone-amber"
                            title="Update available"
                          />
                        ) : null}
                      </div>
                      <div className="truncate text-caption text-muted">
                        {[
                          item.kind === "mcp" ? "MCP" : item.kind === "skill" ? "Skill" : null,
                          item.version ? `v${item.version}` : null,
                          item.source,
                          activeEngines,
                        ]
                          .filter(Boolean)
                          .join(" · ")}
                      </div>
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    {item.builtin ? (
                      <Text size="caption" tone="muted">
                        Built-in
                      </Text>
                    ) : item.hasUpdate && item.onUpdate ? (
                      <Button
                        size="sm"
                        variant="secondary"
                        disabled={busyId === item.id}
                        onClick={(event) => {
                          event.stopPropagation();
                          void item.onUpdate?.();
                        }}
                      >
                        Update
                      </Button>
                    ) : item.installed ? (
                      <Text size="caption" tone="muted">
                        Installed
                      </Text>
                    ) : (
                      <Button
                        size="sm"
                        variant={item.securityVerdict === "blocked" ? "quiet" : "secondary"}
                        disabled={busyId === item.id || item.securityVerdict === "blocked"}
                        onClick={(event) => {
                          event.stopPropagation();
                          void item.onPrimaryAction?.();
                        }}
                      >
                        {item.securityVerdict === "blocked"
                          ? "Blocked"
                          : item.url
                            ? "Connect"
                            : "Install"}
                      </Button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {reposOpen ? (
        <ExtensionReposDialog
          repos={repos}
          onClose={() => setReposOpen(false)}
          onSaveRepo={handleSaveRepo}
          onRemoveRepo={handleRemoveRepo}
        />
      ) : null}

      {selectedItem ? (
        <ExtensionDetailDialog
          item={selectedItem}
          bots={bots}
          busy={busyId === selectedItem.id}
          onClose={() => setSelectedId(null)}
          onToggleEngine={(engineId, enabled) =>
            toggleEngineBinding(selectedItem.id, engineId, enabled)
          }
          onToggleBot={(botId, enabled) => toggleBotBinding(selectedItem.id, botId, enabled)}
        />
      ) : null}
    </FramedPage>
  );
}
