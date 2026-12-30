import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { create } from "zustand";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  notify,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { agentAccountId } from "@/features/agents/run_events";
import { setBrowserWebviewsSuspended } from "@/features/app-windows";
import { invoke } from "@/native/invoke";
import {
  cliSessionKey,
  discoverCliSessions,
  groupDiscoveredSessions,
  importSetup,
  listImports,
  projectOf,
  type DiscoveredCliSession,
  type ImportSummary,
  type ImportedSessionResult,
  type SetupResult,
} from "@/native/session_import";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { buildThreadPath } from "./build_threads";
import {
  EarlierImports,
  ImportSetupConfirm,
  ImportSetupList,
  ImportSetupResults,
} from "./list/ImportSetup";
import { undoWholeImport } from "./list/undo_import";
import {
  normalizeRepositoryPath,
  repositoryNameFromPath,
  useRepositoryRegistry,
} from "./repository_registry";
import { KEEP_ORIGINAL_TARGET, SessionImportConfirmStep } from "./SessionImportConfirmStep";
import { SessionImportResultStep } from "./SessionImportResultStep";
import {
  SessionImportSelectStep,
  type EngineFilter,
  type ImportView,
} from "./SessionImportSelectStep";
import { failureText } from "./worktrees";
import { useSetupImport } from "./use_setup_import";
import { importSessionBatches } from "./import_session_batches";

type WizardStep = "select" | "confirm" | "importing" | "complete";

interface SessionImportDialogStore {
  open: boolean;
  setOpen(open: boolean): void;
}

export const useSessionImportDialogStore = create<SessionImportDialogStore>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

export function openSessionImportDialog(): void {
  useSessionImportDialogStore.getState().setOpen(true);
}

export function closeSessionImportDialog(): void {
  useSessionImportDialogStore.getState().setOpen(false);
}

function matchesSessionQuery(session: DiscoveredCliSession, rawQuery: string): boolean {
  const trimmed = rawQuery.trim().toLowerCase();
  if (!trimmed) return true;
  const terms = trimmed.split(/\s+/).filter(Boolean);
  const haystack =
    `${session.title} ${session.firstPrompt} ${session.folderName} ${session.folder} ${session.engine}`.toLowerCase();
  return terms.every((term) => haystack.includes(term));
}

export function SessionImportDialog() {
  const open = useSessionImportDialogStore((state) => state.open);
  const setOpen = useSessionImportDialogStore((state) => state.setOpen);
  const { user } = useAuth();
  const { account, profile, windowId } = useNavigationOwner();
  const accountId = user?.id || account || agentAccountId() || "";
  const scope = globalScopeKey(account || accountId, profile, windowId);
  const repositories = useRepositoryRegistry(scope);

  const [step, setStep] = useState<WizardStep>("select");
  const [loading, setLoading] = useState(false);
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
  const [view, setView] = useState<ImportView>("chats");
  const [setupResults, setSetupResults] = useState<SetupResult[]>([]);
  const [imports, setImports] = useState<ImportSummary[]>([]);
  const [importId, setImportId] = useState<string | null>(null);
  const [undoing, setUndoing] = useState<string | null>(null);
  const {
    setup,
    setupLoading,
    setupError,
    setupKeys,
    selectedSetup,
    setupTargetName,
    setSetupTarget,
    toggleSetup,
    clearSetup,
    lookAgain,
  } = useSetupImport(open, accountId);
  /** Folders given access in this dialog. Undoing the import takes that back too. */
  const allowedHere = useRef(new Set<string>());

  useEffect(() => {
    setBrowserWebviewsSuspended(open, "session-import-dialog");
    return () => setBrowserWebviewsSuspended(false, "session-import-dialog");
  }, [open]);

  const runDiscover = useCallback(async () => {
    setLoading(true);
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
      setLoading(false);
    }
  }, [accountId]);

  const readImports = useCallback(async () => {
    setImports(await listImports(accountId || undefined).catch(() => []));
  }, [accountId]);

  useEffect(() => {
    if (!open) {
      setView("chats");
      clearSetup();
      setSetupResults([]);
      setImportId(null);
      allowedHere.current.clear();
      setStep("select");
      setQuery("");
      setEngineFilter("all");
      setSelectedKeys(new Set());
      setFolderOverrides({});
      setImportResults([]);
      setImportProgress({ done: 0, total: 0 });
      return;
    }
    void runDiscover();
    void readImports();
  }, [clearSetup, open, readImports, runDiscover]);

  const undo = async (id: string) => {
    setUndoing(id);
    const done = await undoWholeImport(scope, accountId, id);
    setUndoing(null);
    if (!done) return;
    if (step === "complete") {
      setOpen(false);
      return;
    }
    void readImports();
    void runDiscover();
    lookAgain();
  };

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
    () => visibleSessions.filter((session) => !session.alreadyImported),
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

  const remapOptions = useMemo(() => {
    const localRepos = repositories
      .filter((repo) => repo.executionHostId === "local" && !repo.hidden)
      .map((repo) => ({ value: repo.path, label: repo.name }));
    return [{ value: KEEP_ORIGINAL_TARGET, label: "Keep original path" }, ...localRepos];
  }, [repositories]);

  const allVisibleSelected =
    visibleImportable.length > 0 &&
    visibleImportable.every((session) => selectedKeys.has(cliSessionKey(session)));

  const toggleAllVisible = (checked: boolean) => {
    setSelectedKeys((prev) => {
      const next = new Set(prev);
      for (const session of visibleImportable) {
        const key = cliSessionKey(session);
        if (checked) next.add(key);
        else next.delete(key);
      }
      return next;
    });
  };

  const toggleSession = (session: DiscoveredCliSession) => {
    if (session.alreadyImported) return;
    const key = cliSessionKey(session);
    setSelectedKeys((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  const toggleFolderGroup = (folderSessions: readonly DiscoveredCliSession[], checked: boolean) => {
    setSelectedKeys((prev) => {
      const next = new Set(prev);
      for (const session of folderSessions) {
        if (session.alreadyImported) continue;
        const key = cliSessionKey(session);
        if (checked) next.add(key);
        else next.delete(key);
      }
      return next;
    });
  };

  const openThread = (conversationId: string) => {
    setOpen(false);
    requestOpenRoute(buildThreadPath(conversationId));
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

  const handleImport = async () => {
    if (!selectedSessions.length && !selectedSetup.length) return;
    const total = selectedSessions.length + selectedSetup.length;
    const id = crypto.randomUUID();
    setImportId(id);
    setStep("importing");
    setImportResults([]);
    setSetupResults([]);
    setImportProgress({ done: 0, total });

    await importSessionBatches({
      accountId,
      importId: id,
      scope,
      sessions: selectedSessions,
      repoByPath,
      allowed: allowedHere.current,
      targetOf: resolveEffectiveTarget,
      onProgress: (results, done) => {
        setImportResults(results);
        setImportProgress({ done, total });
      },
    });

    if (selectedSetup.length) {
      try {
        setSetupResults(
          await importSetup({
            account: accountId || undefined,
            importId: id,
            target: setup?.target,
            items: selectedSetup.map((item) => item.id),
          }),
        );
      } catch (reason) {
        const error = failureText(reason);
        setSetupResults(
          selectedSetup.map(({ id: item, kind, name }) => ({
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

    setStep("complete");
  };

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Import from other agent tools</DialogTitle>
          <DialogDescription>
            {step === "select"
              ? "Pick what to bring in from the agent tools on this computer. Keys never come along."
              : step === "confirm"
                ? "Check where everything goes. Folders that aren't in Build yet are added."
                : step === "importing"
                  ? "Saving everything on this computer, without any keys."
                  : "Import finished. You can undo all of it at once."}
          </DialogDescription>
        </DialogHeader>

        {step === "select" ? (
          <SessionImportSelectStep
            view={view}
            onViewChange={setView}
            setupCount={selectedSetup.length}
            setup={
              <ImportSetupList
                preview={setup}
                loading={setupLoading}
                error={setupError}
                selected={setupKeys}
                onToggle={toggleSetup}
                onTarget={setSetupTarget}
                onRetry={lookAgain}
              />
            }
            earlier={
              <EarlierImports imports={imports} undoing={undoing} onUndo={(id) => void undo(id)} />
            }
            engineFilter={engineFilter}
            onEngineFilterChange={setEngineFilter}
            showImported={showImported}
            onShowImportedChange={setShowImported}
            query={query}
            onQueryChange={setQuery}
            visibleImportableCount={visibleImportable.length}
            allVisibleSelected={allVisibleSelected}
            onToggleAllVisible={toggleAllVisible}
            selectedCount={selectedSessions.length}
            totalSessions={sessions.length}
            warnings={warnings}
            loading={loading}
            discoverError={discoverError}
            onRefresh={() => {
              void runDiscover();
              lookAgain();
            }}
            groups={groups}
            selectedKeys={selectedKeys}
            onToggleFolderGroup={toggleFolderGroup}
            onToggleSession={toggleSession}
            onOpenExisting={openThread}
            onCancel={() => setOpen(false)}
            onContinue={() => setStep("confirm")}
          />
        ) : step === "confirm" ? (
          <SessionImportConfirmStep
            selectedGroups={selectedGroups}
            selectedCount={selectedSessions.length}
            repoPathsInBuild={repoPathsInBuild}
            linkedFolders={linkedFolders}
            grantingFolder={grantingFolder}
            folderOverrides={folderOverrides}
            remapOptions={remapOptions}
            onGrantFolder={(folderPath) => void handleGrantFolder(folderPath)}
            onOverrideFolder={(groupKey, target) =>
              setFolderOverrides((prev) => ({ ...prev, [groupKey]: target }))
            }
            setupCount={selectedSetup.length}
            setup={<ImportSetupConfirm items={selectedSetup} targetName={setupTargetName} />}
            onBack={() => setStep("select")}
            onImport={() => void handleImport()}
          />
        ) : (
          <SessionImportResultStep
            importing={step === "importing"}
            doneCount={importProgress.done}
            totalCount={importProgress.total}
            results={importResults}
            setupCount={setupResults.filter((result) => result.ok).length}
            setup={<ImportSetupResults results={setupResults} />}
            undoing={undoing !== null}
            onUndo={
              importId &&
              (importResults.some((result) => result.ok && !result.alreadyExisted) ||
                setupResults.some((result) => result.ok))
                ? () => void undo(importId)
                : undefined
            }
            onOpenThread={openThread}
            onClose={() => setOpen(false)}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}
