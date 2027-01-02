import { useCallback, useEffect, useMemo, useState } from "react";
import { notify } from "@misty-ui/desktop";
import {
  mapTaskPriority,
  mapTaskStatus,
  parseTaskImportText,
  type CsvColumnMapping,
  type ParsedTaskImportRow,
  type TaskImportFormat,
} from "@misty/core/tasks/teamTransfer";
import { agentAccountId } from "@features/agents/runEvents";
import { repositoryForgeAPI } from "@features/agents/projectRepository";
import {
  closeMigrationModal,
  markMigrationBatchUndone,
  recordMigrationBatch,
  registerMigrationUndoHandler,
  useMigrationModalStore,
} from "@features/account/migrations";
import { useProjectRepositoryStore } from "@features/spaces";
import { invoke } from "@api/native/invoke";
import { errorText } from "@shared/lib/format";
import { hasTauriInternals } from "@shared/platform/tauri";
import { tasksAPI } from "./tasksApi";
import type { TasksPageState } from "./useTasksPageState";

export type TasksMigrationSourceId =
  | "linear"
  | "jira"
  | "github"
  | "gitlab"
  | "trello"
  | "csv-json";

interface TrackerSearchRow {
  id: string;
  key: string;
  title: string;
  description?: string | null;
  state: string;
  priority?: string | null;
  url: string;
}

export function useTasksMigration(s: TasksPageState) {
  const openSurface = useMigrationModalStore((state) => state.openSurface);
  const initialSourceId = useMigrationModalStore((state) => state.initialSourceId);
  const open = openSurface === "tasks";

  const spaceId = s.space.id;
  const labels = useMemo(
    () => s.data.labels.filter((l) => l.space_id === spaceId),
    [s.data.labels, spaceId],
  );
  const repoPaths = useProjectRepositoryStore((st) => st.byProjectId);

  const [source, setSource] = useState<TasksMigrationSourceId | null>(null);
  const [teamId, setTeamId] = useState<string>(s.team?.id ?? s.teams[0]?.id ?? "");
  const [rows, setRows] = useState<ParsedTaskImportRow[]>([]);
  const [selectedIdx, setSelectedIdx] = useState<Set<number>>(() => new Set());
  const [detectedFormat, setDetectedFormat] = useState<TaskImportFormat | null>(null);
  const [rawText, setRawText] = useState<string>("");
  const [csvHeaders, setCsvHeaders] = useState<string[]>([]);
  const [csvMapping, setCsvMapping] = useState<CsvColumnMapping | undefined>(undefined);
  const [loading, setLoading] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [lastBatchId, setLastBatchId] = useState<string | null>(null);
  const [importedCount, setImportedCount] = useState<number>(0);

  // Transient credential fields (cleared immediately after connect, never logged or persisted in JS).
  const [apiToken, setApiToken] = useState("");
  const [jiraSiteUrl, setJiraSiteUrl] = useState("");
  const [jiraEmail, setJiraEmail] = useState("");
  const [searchQuery, setSearchQuery] = useState("");
  const [selectedRepoPath, setSelectedRepoPath] = useState("");

  useEffect(() => {
    return registerMigrationUndoHandler("tasks", async (batch) => {
      const targetSpace = batch.spaceId || spaceId;
      await tasksAPI.undoTaskImportBatch(targetSpace, batch.id);
      s.data.retry();
    });
  }, [s.data, spaceId]);

  useEffect(() => {
    if (!open) {
      setSource(null);
      setRows([]);
      setSelectedIdx(new Set());
      setDetectedFormat(null);
      setRawText("");
      setCsvHeaders([]);
      setCsvMapping(undefined);
      setError(null);
      setLastBatchId(null);
      setImportedCount(0);
      setApiToken("");
      setJiraSiteUrl("");
      setJiraEmail("");
      setSearchQuery("");
      return;
    }
    setTeamId((prev) => prev || s.team?.id || s.teams[0]?.id || "");
    const firstRepo = Object.values(repoPaths).find((p): p is string => Boolean(p)) ?? "";
    setSelectedRepoPath((prev) => prev || firstRepo);
    if (
      initialSourceId === "linear" ||
      initialSourceId === "jira" ||
      initialSourceId === "github" ||
      initialSourceId === "gitlab" ||
      initialSourceId === "trello" ||
      initialSourceId === "csv-json"
    ) {
      setSource(initialSourceId);
    }
  }, [initialSourceId, open, repoPaths, s.team?.id, s.teams]);

  const applyParsedRows = useCallback((nextRows: ParsedTaskImportRow[]) => {
    setRows(nextRows);
    setSelectedIdx(new Set(nextRows.map((_, i) => i)));
  }, []);

  const loadFileText = useCallback(
    (text: string, override?: CsvColumnMapping) => {
      setError(null);
      setRawText(text);
      try {
        const preview = parseTaskImportText(text, labels, override);
        setDetectedFormat(preview.format);
        setCsvHeaders(preview.headers);
        setCsvMapping(preview.mapping);
        applyParsedRows(preview.tasks);
      } catch (reason) {
        setError(errorText(reason));
        setRows([]);
        setSelectedIdx(new Set());
      }
    },
    [applyParsedRows, labels],
  );

  const updateCsvMapping = useCallback(
    (patch: Partial<CsvColumnMapping>) => {
      if (!rawText || !csvMapping) return;
      const next: CsvColumnMapping = { ...csvMapping, ...patch };
      loadFileText(rawText, next);
    },
    [csvMapping, loadFileText, rawText],
  );

  const fetchTrackerIssues = useCallback(
    async (provider: "linear" | "jira") => {
      if (!hasTauriInternals()) {
        setError("Live tracker import requires Misty Desktop.");
        return;
      }
      setLoading(true);
      setError(null);
      const scope = `space:${spaceId}`;
      try {
        if (apiToken.trim()) {
          await invoke("repo_issue_tracker_connect", {
            scope,
            request: {
              provider,
              action: "set_token",
              accessToken: apiToken.trim(),
              email: provider === "jira" ? jiraEmail.trim() || null : null,
              siteUrl: provider === "jira" ? jiraSiteUrl.trim() || null : null,
            },
          });
          setApiToken("");
        }
        const statuses = await invoke<
          { provider: string; connected: boolean; connectionId?: string }[]
        >("repo_issue_tracker_status", { scope });
        const conn = statuses.find(
          (st) => st.provider === provider && st.connected && st.connectionId,
        );
        if (!conn?.connectionId) {
          setError(
            `Enter a ${provider === "linear" ? "Linear personal API token" : "Jira site, email, and API token"} to fetch issues.`,
          );
          return;
        }
        const found = await invoke<TrackerSearchRow[]>("repo_issue_tracker_search", {
          scope,
          provider,
          connectionId: conn.connectionId,
          query: searchQuery.trim() || "",
          limit: 100,
        });
        const mapped: ParsedTaskImportRow[] = found.map((issue) => ({
          title: issue.title.slice(0, 240),
          description:
            [issue.description?.trim(), issue.url ? `Source: ${issue.url}` : ""]
              .filter(Boolean)
              .join("\n\n") || undefined,
          status: mapTaskStatus(issue.state),
          priority: mapTaskPriority(issue.priority),
          sourceKey: issue.key,
        }));
        applyParsedRows(mapped);
      } catch (reason) {
        setError(errorText(reason));
      } finally {
        setLoading(false);
      }
    },
    [apiToken, applyParsedRows, jiraEmail, jiraSiteUrl, searchQuery, spaceId],
  );

  const fetchForgeIssues = useCallback(async () => {
    const repo = selectedRepoPath.trim();
    if (!repo) {
      setError("Pick a local repository linked to a team to fetch issues via gh/glab.");
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const account = agentAccountId() || "";
      const page = await repositoryForgeAPI.trackerList(account, repo, null, "issues", "open");
      const q = searchQuery.trim().toLowerCase();
      const filtered = (page.items ?? []).filter(
        (item) => !q || item.title.toLowerCase().includes(q) || `#${item.number}`.includes(q),
      );
      const mapped: ParsedTaskImportRow[] = filtered.map((item) => ({
        title: item.title.slice(0, 240),
        description: item.url ? `Source: ${item.url}` : undefined,
        status: mapTaskStatus(item.state),
        priority: "none",
        sourceKey: `#${item.number}`,
      }));
      applyParsedRows(mapped);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  }, [applyParsedRows, searchQuery, selectedRepoPath]);

  const handleImport = useCallback(async () => {
    if (!teamId || selectedIdx.size === 0 || !source) return;
    setImporting(true);
    setError(null);
    const chosen = rows.filter((_, i) => selectedIdx.has(i));
    const batchId = `tasks_${crypto.randomUUID()}`;
    try {
      const res = await tasksAPI.importTasksBatch(spaceId, {
        import_batch_id: batchId,
        team_id: teamId,
        source,
        tasks: chosen.map(
          ({ title, description, status, priority, start_on, due_on, label_ids }) => ({
            title,
            description,
            status,
            priority,
            start_on,
            due_on,
            label_ids,
          }),
        ),
      });
      setLastBatchId(res.batch_id);
      setImportedCount(res.imported_count);
      const teamName = s.teams.find((t) => t.id === teamId)?.name ?? "Team";
      recordMigrationBatch({
        id: res.batch_id,
        surface: "tasks",
        source,
        label: `${res.imported_count} task${res.imported_count === 1 ? "" : "s"} into ${teamName}`,
        itemCount: res.imported_count,
        spaceId,
      });
      s.data.retry();
      notify({
        message: `Imported ${res.imported_count} task${res.imported_count === 1 ? "" : "s"} into ${teamName}.`,
      });
    } catch (reason) {
      const msg = errorText(reason);
      setError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setImporting(false);
    }
  }, [rows, s.data, s.teams, selectedIdx, source, spaceId, teamId]);

  const handleUndo = useCallback(async () => {
    if (!lastBatchId) return;
    setImporting(true);
    try {
      await tasksAPI.undoTaskImportBatch(spaceId, lastBatchId);
      markMigrationBatchUndone(lastBatchId);
      setLastBatchId(null);
      setImportedCount(0);
      s.data.retry();
      notify({ message: "Task import undone." });
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    } finally {
      setImporting(false);
    }
  }, [lastBatchId, s.data, spaceId]);

  const linkedRepos = useMemo(() => {
    const out: { value: string; label: string }[] = [];
    for (const team of s.teams) {
      const path = repoPaths[team.id];
      if (path) out.push({ value: path, label: `${team.name} (${path.split(/[\\/]/).at(-1)})` });
    }
    return out;
  }, [repoPaths, s.teams]);

  return {
    open,
    source,
    setSource,
    teamId,
    setTeamId,
    rows,
    selectedIdx,
    setSelectedIdx,
    detectedFormat,
    csvHeaders,
    csvMapping,
    loading,
    importing,
    error,
    lastBatchId,
    importedCount,
    apiToken,
    setApiToken,
    jiraSiteUrl,
    setJiraSiteUrl,
    jiraEmail,
    setJiraEmail,
    searchQuery,
    setSearchQuery,
    selectedRepoPath,
    setSelectedRepoPath,
    linkedRepos,
    loadFileText,
    updateCsvMapping,
    fetchTrackerIssues,
    fetchForgeIssues,
    handleImport,
    handleUndo,
    close: closeMigrationModal,
  };
}
