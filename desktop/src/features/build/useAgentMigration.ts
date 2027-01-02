import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import { pickPaths } from "@shared/lib/filePick";
import { useAuth } from "@features/account";
import { agentAccountId } from "@features/agents/runEvents";
import { setBrowserWebviewsSuspended } from "@app/windows";
import { closeMigrationModal, useMigrationModalStore } from "@features/account/migrations";
import { invoke } from "@api/native/invoke";
import {
  cliSessionKey,
  discoverAgentProjects,
  discoverCliSessions,
  groupDiscoveredSessions,
  importSetup,
  listImports,
  projectOf,
  rememberImportFolders,
  type DiscoveredAgentProject,
  type DiscoveredCliSession,
  type ImportSummary,
  type ImportedSessionResult,
  type SetupResult,
} from "@api/native/sessionImport";
import { requestOpenRoute } from "@shared/lib/openRoute";
import { hasTauriInternals } from "@shared/platform/tauri";
import { globalScopeKey, useNavigationOwner } from "@app/shell/shellModes";
import { buildThreadPath } from "./buildThreads";
import { undoWholeImport } from "./list/undoImport";
import {
  addLocalRepository,
  normalizeRepositoryPath,
  repositoryNameFromPath,
  useRepositoryRegistry,
} from "./repositoryRegistry";
import { KEEP_ORIGINAL_TARGET } from "./SessionImportConfirmStep";
import type { EngineFilter } from "./SessionImportSelectStep";
import { failureText } from "./worktrees";
import { useSetupImport } from "./useSetupImport";
import { importSessionBatches } from "./importSessionBatches";

export type AgentMigrationSource = "projects" | "sessions" | "setup" | "earlier";
export type SessionPhase = "select" | "confirm" | "importing" | "complete";

function matchesSessionQuery(session: DiscoveredCliSession, rawQuery: string): boolean {
  const trimmed = rawQuery.trim().toLowerCase();
  if (!trimmed) return true;
  const terms = trimmed.split(/\s+/).filter(Boolean);
  const haystack =
    `${session.title} ${session.firstPrompt} ${session.folderName} ${session.folder} ${session.engine}`.toLowerCase();
  return terms.every((term) => haystack.includes(term));
}

export function useAgentMigration() {
  const openSurface = useMigrationModalStore((state) => state.openSurface);
  const initialSourceId = useMigrationModalStore((state) => state.initialSourceId);
  const open = openSurface === "agents";

  const { user } = useAuth();
  const { account, profile, windowId } = useNavigationOwner();
  const accountId = user?.id || account || agentAccountId() || "";
  const scope = globalScopeKey(account || accountId, profile, windowId);
  const repositories = useRepositoryRegistry(scope);

  const [source, setSource] = useState<AgentMigrationSource | null>(null);
  const [projects, setProjects] = useState<DiscoveredAgentProject[]>([]);
  const [projectsLoading, setProjectsLoading] = useState(false);
  const [projectsError, setProjectsError] = useState<string | null>(null);
  const [projectsWarnings, setProjectsWarnings] = useState<string[]>([]);
  const [projectQuery, setProjectQuery] = useState("");
  const [selectedProjectPaths, setSelectedProjectPaths] = useState<Set<string>>(() => new Set());
  const [importingProjects, setImportingProjects] = useState(false);
  const [lastProjectsImportId, setLastProjectsImportId] = useState<string | null>(null);

  const [sessionPhase, setSessionPhase] = useState<SessionPhase>("select");
  const [loadingSessions, setLoadingSessions] = useState(false);
  const [discoverError, setDiscoverError] = useState<string | null>(null);
  const [warnings, setWarnings] = useState<string[]>([]);
  const [sessions, setSessions] = useState<DiscoveredCliSession[]>([]);
  const [engineFilter, setEngineFilter] = useState<EngineFilter>("all");
  const [query, setQuery] = useState("");
  const [showImported, setShowImported] = useState(true);
  const [selectedKeys, setSelectedKeys] = useState<Set<string>>(() => new Set());
  const [folderOverrides, setFolderOverrides] = useState<Record<string, string>>({});
  const [grantingFolder, setGrantingFolder] = useState<string | null>(null);
  const [linkedFolders, setLinkedFolders] = useState<Set<string>>(() => new Set());
  const [importProgress, setImportProgress] = useState({ done: 0, total: 0 });
  const [importResults, setImportResults] = useState<ImportedSessionResult[]>([]);
  const [setupResults, setSetupResults] = useState<SetupResult[]>([]);
  const [imports, setImports] = useState<ImportSummary[]>([]);
  const [importId, setImportId] = useState<string | null>(null);
  const [undoing, setUndoing] = useState<string | null>(null);
  const allowedHere = useRef(new Set<string>());

  const setupState = useSetupImport(open, accountId);
  const { clearSetup } = setupState;

  useEffect(() => {
    setBrowserWebviewsSuspended(open, "session-import-dialog");
    return () => setBrowserWebviewsSuspended(false, "session-import-dialog");
  }, [open]);

  const runDiscoverProjects = useCallback(
    async (rootFolder?: string) => {
      setProjectsLoading(true);
      setProjectsError(null);
      try {
        const res = await discoverAgentProjects({ account: accountId || undefined, rootFolder });
        setProjects(res.projects);
        setProjectsWarnings(res.warnings);
      } catch (reason) {
        setProjectsError(failureText(reason));
      } finally {
        setProjectsLoading(false);
      }
    },
    [accountId],
  );

  const runDiscoverSessions = useCallback(async () => {
    setLoadingSessions(true);
    setDiscoverError(null);
    try {
      const response = await discoverCliSessions({ account: accountId || undefined });
      setSessions(response.sessions);
      setWarnings(response.warnings);
      const linked = new Set<string>();
      for (const s of response.sessions) {
        if (s.folderLinked && s.folder) linked.add(normalizeRepositoryPath(s.folder));
      }
      setLinkedFolders(linked);
    } catch (reason) {
      setDiscoverError(failureText(reason));
    } finally {
      setLoadingSessions(false);
    }
  }, [accountId]);

  const readImports = useCallback(async () => {
    setImports(await listImports(accountId || undefined).catch(() => []));
  }, [accountId]);

  useEffect(() => {
    if (!open) {
      setSource(null);
      clearSetup();
      setSetupResults([]);
      setImportId(null);
      setLastProjectsImportId(null);
      allowedHere.current.clear();
      setSessionPhase("select");
      setQuery("");
      setProjectQuery("");
      setEngineFilter("all");
      setSelectedKeys(new Set());
      setSelectedProjectPaths(new Set());
      setFolderOverrides({});
      setImportResults([]);
      setImportProgress({ done: 0, total: 0 });
      return;
    }
    if (
      initialSourceId === "projects" ||
      initialSourceId === "sessions" ||
      initialSourceId === "setup" ||
      initialSourceId === "earlier"
    ) {
      setSource(initialSourceId);
    }
    void runDiscoverProjects();
    void runDiscoverSessions();
    void readImports();
  }, [initialSourceId, open, readImports, runDiscoverProjects, runDiscoverSessions, clearSetup]);

  const repoByPath = useMemo(() => {
    const map = new Map<string, (typeof repositories)[number]>();
    for (const repo of repositories) {
      if (repo.executionHostId === "local" && !repo.hidden) {
        map.set(normalizeRepositoryPath(repo.path), repo);
      }
    }
    return map;
  }, [repositories]);

  const repoPathsInBuild = useMemo(() => new Set(repoByPath.keys()), [repoByPath]);
  const unlinkedProjectCount = useMemo(
    () => projects.filter((p) => !repoPathsInBuild.has(normalizeRepositoryPath(p.path))).length,
    [projects, repoPathsInBuild],
  );

  const visibleSessions = useMemo(
    () =>
      sessions.filter((session) => {
        if (engineFilter !== "all" && session.engine !== engineFilter) return false;
        if (!showImported && session.alreadyImported) return false;
        return matchesSessionQuery(session, query);
      }),
    [engineFilter, query, sessions, showImported],
  );
  const visibleImportable = useMemo(
    () => visibleSessions.filter((s) => !s.alreadyImported),
    [visibleSessions],
  );
  const groups = useMemo(() => groupDiscoveredSessions(visibleSessions), [visibleSessions]);
  const selectedSessions = useMemo(
    () => sessions.filter((s) => !s.alreadyImported && selectedKeys.has(cliSessionKey(s))),
    [selectedKeys, sessions],
  );
  const selectedGroups = useMemo(
    () => groupDiscoveredSessions(selectedSessions),
    [selectedSessions],
  );
  const remapOptions = useMemo(() => {
    const localRepos = repositories
      .filter((repo) => repo.executionHostId === "local" && !repo.hidden)
      .map((repo) => ({ value: repo.path, label: repo.name }));
    return [{ value: KEEP_ORIGINAL_TARGET, label: "Keep original path" }, ...localRepos];
  }, [repositories]);

  const allVisibleSelected =
    visibleImportable.length > 0 &&
    visibleImportable.every((s) => selectedKeys.has(cliSessionKey(s)));

  const handleScanFolder = async () => {
    if (!hasTauriInternals()) return;
    const picked = await pickPaths({ folders: true, multiple: false }).catch(() => []);
    const first = picked[0];
    if (typeof first === "string" && first.trim()) {
      void runDiscoverProjects(first);
    }
  };

  const handleImportProjects = async () => {
    if (selectedProjectPaths.size === 0) return;
    setImportingProjects(true);
    const batchId = crypto.randomUUID();
    const chosen = projects.filter((p) => selectedProjectPaths.has(p.path));
    const addedFolders: { path: string; allowed: boolean }[] = [];
    try {
      for (const project of chosen) {
        let granted = project.folderLinked;
        if (!granted && hasTauriInternals() && accountId) {
          const ok = await invoke<string | null>("space_folder_grant", {
            account: accountId,
            space: "personal",
            path: project.path,
          });
          granted = Boolean(ok);
        }
        addLocalRepository(scope, {
          path: project.path,
          name: project.name,
          isGit: project.isGit,
        });
        addedFolders.push({ path: project.path, allowed: granted && !project.folderLinked });
      }
      if (hasTauriInternals() && addedFolders.length > 0) {
        await rememberImportFolders(accountId || undefined, batchId, addedFolders).catch(() => {});
      }
      setLastProjectsImportId(batchId);
      setSelectedProjectPaths(new Set());
      notify({
        message: `Added ${addedFolders.length} project${addedFolders.length === 1 ? "" : "s"} to Build.`,
      });
      void readImports();
      void runDiscoverProjects();
    } catch (reason) {
      notify({ tone: "error", message: failureText(reason) });
    } finally {
      setImportingProjects(false);
    }
  };

  const handleGrantFolder = async (folderPath: string) => {
    if (!hasTauriInternals() || !accountId || !folderPath) return;
    setGrantingFolder(folderPath);
    try {
      const granted = await invoke<string | null>("space_folder_grant", {
        account: accountId,
        space: "personal",
        path: folderPath,
      });
      if (granted) {
        allowedHere.current.add(normalizeRepositoryPath(granted));
        setLinkedFolders((prev) => new Set([...prev, normalizeRepositoryPath(granted)]));
        notify({ message: `Allowed ${repositoryNameFromPath(granted)}` });
      }
    } catch (reason) {
      notify({ tone: "error", message: failureText(reason) });
    } finally {
      setGrantingFolder(null);
    }
  };

  const resolveEffectiveTarget = (session: DiscoveredCliSession): string => {
    const override = folderOverrides[projectOf(session) || "__unknown_folder__"];
    if (override && override !== KEEP_ORIGINAL_TARGET) return normalizeRepositoryPath(override);
    if (session.folder) return normalizeRepositoryPath(session.folder);
    const fallbackRepo = repositories.find((r) => r.executionHostId === "local" && !r.hidden);
    return fallbackRepo ? normalizeRepositoryPath(fallbackRepo.path) : "";
  };

  const handleImportSessionsOrSetup = async () => {
    const isSetupOnly = source === "setup";
    const itemsToImport = isSetupOnly ? [] : selectedSessions;
    const setupToImport = isSetupOnly ? setupState.selectedSetup : [];
    const total = itemsToImport.length + setupToImport.length;
    if (!total) return;
    const id = crypto.randomUUID();
    setImportId(id);
    setSessionPhase("importing");
    setImportResults([]);
    setSetupResults([]);
    setImportProgress({ done: 0, total });

    if (itemsToImport.length) {
      await importSessionBatches({
        accountId,
        importId: id,
        scope,
        sessions: itemsToImport,
        repoByPath,
        allowed: allowedHere.current,
        targetOf: resolveEffectiveTarget,
        onProgress: (results, done) => {
          setImportResults(results);
          setImportProgress({ done, total });
        },
      });
    }

    if (setupToImport.length) {
      try {
        setSetupResults(
          await importSetup({
            account: accountId || undefined,
            importId: id,
            target: setupState.setup?.target,
            items: setupToImport.map((item) => item.id),
          }),
        );
      } catch (reason) {
        const error = failureText(reason);
        setSetupResults(
          setupToImport.map(({ id: item, kind, name }) => ({
            id: item,
            kind,
            name,
            ok: false,
            error,
          })),
        );
      }
      setImportProgress({ done: total, total });
    }
    setSessionPhase("complete");
    void readImports();
  };

  const undo = async (id: string) => {
    setUndoing(id);
    const done = await undoWholeImport(scope, accountId, id);
    setUndoing(null);
    if (!done) return;
    if (id === lastProjectsImportId) setLastProjectsImportId(null);
    if (sessionPhase === "complete") setSessionPhase("select");
    void readImports();
    void runDiscoverSessions();
    void runDiscoverProjects();
    setupState.lookAgain();
  };

  const openThread = (conversationId: string) => {
    closeMigrationModal();
    requestOpenRoute(buildThreadPath(conversationId));
  };

  return {
    open,
    source,
    setSource,
    projects,
    projectsLoading,
    projectsError,
    projectsWarnings,
    projectQuery,
    setProjectQuery,
    selectedProjectPaths,
    setSelectedProjectPaths,
    importingProjects,
    lastProjectsImportId,
    unlinkedProjectCount,
    repoPathsInBuild,
    sessionPhase,
    setSessionPhase,
    loadingSessions,
    discoverError,
    warnings,
    sessions,
    engineFilter,
    setEngineFilter,
    query,
    setQuery,
    showImported,
    setShowImported,
    selectedKeys,
    setSelectedKeys,
    folderOverrides,
    setFolderOverrides,
    grantingFolder,
    linkedFolders,
    importProgress,
    importResults,
    setupResults,
    imports,
    importId,
    undoing,
    setupState,
    visibleImportable,
    groups,
    selectedSessions,
    selectedGroups,
    remapOptions,
    allVisibleSelected,
    runDiscoverProjects,
    runDiscoverSessions,
    handleScanFolder,
    handleImportProjects,
    handleGrantFolder,
    handleImportSessionsOrSetup,
    undo,
    openThread,
  };
}
