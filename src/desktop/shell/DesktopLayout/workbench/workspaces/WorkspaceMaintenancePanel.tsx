// Orca workspace-cleanup-local-evidence and workspace-cleanup-scan-freshness.
// Copyright (c) 2026 Lovecast Inc., MIT. Evidence stays in the open dialog.
import { useEffect, useLayoutEffect, useReducer, useRef, useState } from "react";
import {
  WorkspaceMaintenance,
  type MaintenanceEntry,
  type MaintenanceGit,
  type MaintenanceRunRow,
  type MaintenanceSelectionItem,
  type StaleWorktreeItem,
  type WorkspaceProject,
} from "@misty/ui";
import { hasPendingChatEditsIn, useDirtyChatPaths } from "@/features/agents/project_repository";
import { openSettings } from "@/features/settings";
import { useProjectRepositoryStore } from "@/features/spaces";
import { invoke } from "@/native/invoke";
import type { LocalWorkspaceEntry } from "./catalog";
import { useWorkspaceDrafts } from "./files/workspace_drafts";
import { useWorkspaceFolders } from "./workspace_folder";
import {
  executeMaintenanceCleanup,
  readMaintenanceCheckout,
  readMaintenanceSessions,
  readWorkspacePorts,
  rootsOverlap,
  type CleanupController,
  type MaintenanceEvidence,
  type MaintenanceSession,
} from "./workspace_maintenance_run";
import { onSessionsChanged, sessionIds, sessionKey } from "./workspace_sessions";

interface Props {
  account: string;
  scope: string;
  entries: readonly LocalWorkspaceEntry[];
  projects: readonly WorkspaceProject[];
  active?: string;
  pinned: readonly string[];
  onOpen(id: string): void;
  onBoard(): void;
  onInspector(): void;
  onClose(): void;
}

interface Snapshot {
  key: string;
  now: number;
  checkouts: Map<string, MaintenanceEvidence>;
  sessions?: MaintenanceSession[] | null;
  ports?: Map<string, number> | null;
}

function useMaintenance(account: string, scope: string, bindings: Map<string, string | undefined>) {
  const [revision, refresh] = useReducer((n: number) => n + 1, 0);
  const [snapshot, setSnapshot] = useState<Snapshot>();
  // A new map is built from the current memberships each render. Bind
  // results to its contents, not to an unstable array or project object.
  const serialized = JSON.stringify([...bindings]);
  const key = JSON.stringify([account, scope, serialized, revision]);
  useLayoutEffect(() => {
    let current = true;
    const pairs = JSON.parse(serialized) as [string, string | null][];
    const targets = [
      ...new Set(pairs.map(([, root]) => root).filter((root): root is string => !!root)),
    ];
    const checkouts = new Map<string, MaintenanceEvidence>();
    const now = Date.now();
    let sessions: MaintenanceSession[] | null | undefined;
    let ports: Map<string, number> | null | undefined;
    const publish = () => {
      if (current) setSnapshot({ key, now, checkouts: new Map(checkouts), sessions, ports });
    };
    // Adapt Orca's scan-primitives worker limit and Git read deadline.
    // A timed-out scan cannot launch more probes or publish late results.
    const deadline = window.setTimeout(() => {
      for (const root of targets) if (!checkouts.has(root)) checkouts.set(root, "unknown");
      sessions ??= null;
      if (ports === undefined) ports = null;
      publish();
      current = false;
    }, 8_000);
    let nextIndex = 0;
    const worker = async () => {
      while (current && nextIndex < targets.length) {
        const root = targets[nextIndex++]!;
        const evidence = await readMaintenanceCheckout(account, root);
        if (!current) return;
        checkouts.set(root, evidence);
        publish();
      }
    };
    // Cap concurrency and never submit a queued probe after close, a
    // checkout rebind or an account, profile, window or Space change.
    const inventory = readMaintenanceSessions(scope)
      .then(
        async (rows) => {
          sessions = rows;
          ports = await readWorkspacePorts(scope, rows);
        },
        () => {
          sessions = null;
          ports = null;
        },
      )
      .then(publish);
    void Promise.all([inventory, worker(), worker()]).then(() => window.clearTimeout(deadline));
    const clear = onSessionsChanged(new Set(pairs.map(([id]) => sessionKey(scope, id))), refresh);
    window.addEventListener("focus", refresh);
    return () => {
      current = false;
      window.clearTimeout(deadline);
      clear();
      window.removeEventListener("focus", refresh);
    };
  }, [key, serialized, account, scope]);
  return { data: snapshot?.key === key ? snapshot : undefined, refresh };
}

export function WorkspaceMaintenancePanel(props: Props) {
  const { entries, account, scope } = props;
  const folders = useWorkspaceFolders(scope);
  const byProject = useProjectRepositoryStore((state) => state.byProjectId);
  const projects = new Map(props.projects.map((p) => [p.id, p.name]));
  const drafts = useWorkspaceDrafts((state) => state.drafts);
  useDirtyChatPaths();

  const [runRows, setRunRows] = useState<readonly MaintenanceRunRow[]>();
  const [running, setRunning] = useState(false);
  const controllerRef = useRef<CleanupController | null>(null);

  const cancelActive = () => {
    const ctrl = controllerRef.current;
    if (!ctrl) return;
    ctrl.cancelled = true;
    const requestId = ctrl.activeRequestId;
    if (requestId) {
      void invoke("project_cancel_workspace_cleanup", { requestId }).catch(() => {});
    }
  };

  useEffect(() => {
    return () => {
      cancelActive();
    };
  }, [account, scope]);

  const bindings = new Map(
    entries.map((entry) => {
      const id = entry.projectId;
      const fallback =
        id && projects.has(id) && Object.hasOwn(byProject, id) ? byProject[id] : undefined;
      const root = folders && Object.hasOwn(folders, entry.id) ? folders[entry.id] : fallback;
      return [entry.id, root] as const;
    }),
  );
  const { data, refresh } = useMaintenance(account, scope, bindings);
  const rootPairs = [...bindings.entries()].filter(
    (pair): pair is [string, string] => typeof pair[1] === "string" && pair[1].length > 0,
  );
  const parentIds = new Set(entries.map((e) => e.parentId).filter(Boolean));

  const staleMap = new Map<string, StaleWorktreeItem>();
  const expectedGit = new Map<string, MaintenanceGit>();
  for (const entry of entries) {
    const root = bindings.get(entry.id);
    if (!root) continue;
    const ev = data?.checkouts.get(root);
    if (typeof ev !== "object") continue;
    expectedGit.set(root, ev);
    if (!ev.staleWorktrees?.length) continue;
    const projectName = entry.projectId ? projects.get(entry.projectId) : undefined;
    for (const wt of ev.staleWorktrees) {
      const id = root + "\0" + wt.name;
      if (!staleMap.has(id)) {
        staleMap.set(id, {
          id,
          name: wt.name,
          repoRoot: root,
          path: wt.path,
          project: projectName,
        });
      }
    }
  }
  const staleWorktrees = [...staleMap.values()];

  const rows = entries.map((entry): MaintenanceEntry => {
    const root = bindings.get(entry.id);
    const git = root ? (data?.checkouts.get(root) ?? "pending") : "unlinked";
    const verified = root && (git === "folder" || typeof git === "object") ? root : undefined;
    const pending = new Set<string>();
    for (const { owner, relative } of drafts.values()) {
      if (owner.scope !== scope || owner.account !== account) continue;
      if (owner.workspaceId === entry.id || (verified && rootsOverlap(owner.root, verified)))
        pending.add(JSON.stringify([owner.root, relative]));
    }
    const ids = sessionIds(sessionKey(scope, entry.id));
    const sessions = data?.sessions?.filter(
      (s) => (!!verified && rootsOverlap(s.folder, verified)) || (!s.herdr && ids.includes(s.id)),
    );
    let ports: number | "pending" | "unknown" = "pending";
    if (data?.ports === null) {
      ports = "unknown";
    } else if (data?.ports instanceof Map && sessions) {
      let total = 0;
      for (const s of sessions) total += data.ports.get(s.id) ?? 0;
      ports = total;
    } else if (data?.sessions === null) {
      ports = "unknown";
    }
    const shared =
      !!verified &&
      rootPairs.some(([id, other]) => id !== entry.id && rootsOverlap(verified, other));
    return {
      entry,
      git,
      active: entry.id === props.active,
      pinned: props.pinned.includes("local:" + entry.id),
      project: entry.projectId ? projects.get(entry.projectId) : undefined,
      shared,
      hasChildren: parentIds.has(entry.id),
      drafts: pending.size,
      chatDraft: !!verified && hasPendingChatEditsIn(verified),
      ports,
      sessions: sessions
        ? {
            clients: sessions.filter((s) => s.herdr).length,
            agents: sessions.filter((s) => !s.herdr && s.agent).length,
            shells: sessions.filter((s) => !s.herdr && !s.agent).length,
          }
        : data?.sessions === null
          ? "unknown"
          : "pending",
    };
  });

  const handleRun = (items: readonly MaintenanceSelectionItem[]) => {
    if (running || items.length === 0) return;
    const controller: CleanupController = { cancelled: false };
    controllerRef.current = controller;
    setRunning(true);
    void executeMaintenanceCleanup({
      account,
      scope,
      items,
      entries,
      projects: props.projects,
      staleWorktrees,
      active: props.active,
      pinned: props.pinned,
      expectedGit,
      controller,
      onProgress: (next) => setRunRows(next),
    }).finally(() => {
      if (controllerRef.current === controller) controllerRef.current = null;
      setRunning(false);
      refresh();
    });
  };

  return (
    <WorkspaceMaintenance
      rows={rows}
      staleWorktrees={staleWorktrees}
      now={data?.now ?? Date.now()}
      busy={rows.some(
        (row) => row.git === "pending" || row.sessions === "pending" || row.ports === "pending",
      )}
      run={runRows}
      running={running}
      onRefresh={refresh}
      onRun={handleRun}
      onCancel={cancelActive}
      onClearRun={() => setRunRows(undefined)}
      onOpen={(id) => {
        if (entries.some((row) => row.id === id && !row.archived)) props.onOpen(id);
      }}
      onBoard={props.onBoard}
      onInspector={
        rows.some(
          (row) =>
            typeof row.sessions === "object" && row.sessions.agents + row.sessions.shells > 0,
        )
          ? props.onInspector
          : undefined
      }
      onStorage={
        folders && entries.some((entry) => Object.hasOwn(folders, entry.id))
          ? () => {
              props.onClose();
              openSettings("maintenance", "Workspace storage");
            }
          : undefined
      }
      onClose={props.onClose}
    />
  );
}
