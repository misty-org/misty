// The T3 cross-project view only reads checkouts linked by this window's
// account, profile and Space. All edits stay in the existing project views.
// Page keys and baseline isolation follow T3 Code PullRequestsPage and IssuesPage.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { type ReactNode, useEffect, useRef, useState } from "react";
import {
  TrackerInbox,
  TrackerBack,
  notify,
  Text,
  type TrackerProject,
  type TrackerProblem,
  type TrackerState,
  type TrackerScan,
} from "@misty/ui";
import { openSystemExternalLink } from "@/shared/platform/open_external_link";
import { trackerProvider } from "./project_source";
import { useAgentAccountId } from "@/features/agents";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { useProjectRepositoryStore } from "./project_repository_store";
import {
  appendTrackerPage,
  type TrackerResult,
  type LocalTrackerTarget as TrackerTarget,
} from "./tracker_pages";
import { useTrackerViews } from "./use_tracker_views";
import type { SpaceProject } from "./task_types";

interface InboxProps {
  spaceId: string;
  source: "issues" | "prs";
  projects: readonly SpaceProject[];
  refresh: number;
  onProject(id: string): void;
  // A provider-only view is opened explicitly from a project's setup screen.
  providerOnly?: boolean;
  initialFilter?: TrackerState;
  onPick?(target: TrackerTarget): void;
  renderDetail?(project: SpaceProject, item: TrackerTarget): ReactNode;
}

export function WorkbenchTrackerInbox(props: InboxProps) {
  const account = useAgentAccountId();
  const generation = useProjectRepositoryStore((s) => s.generation);
  const paths = useProjectRepositoryStore((s) => s.byProjectId);
  const { spaceId, source } = props;
  const owns = useProjectRepositoryStore((s) => s.owns(account, spaceId));
  const projects = props.projects.filter((p) => p.space_id === spaceId && !p.archived_at);
  const links = projects.map((p) => [
    p.id,
    p.repository_url,
    Object.hasOwn(paths, p.id) ? paths[p.id] : null,
  ]);
  if (!owns && account) return <Text>Open this Space to view its repositories.</Text>;
  if (!account) return <Text>Sign in to view project repositories.</Text>;
  return (
    <ScopedInbox
      key={JSON.stringify([account, generation, spaceId, source, links, props.providerOnly])}
      {...props}
      account={account}
      generation={generation}
      projects={projects}
      paths={paths}
    />
  );
}

type Action = { type: "retry" | "more" } | { type: "provider"; id: string };
type Snapshot = { request: string; results: Map<string, TrackerResult>; pending: number };
// Keep search terms and filter choices local. Follow only the provider's
// opaque state cursor for up to 200 more rows per project on each search.
const searchPages = 4;
function ScopedInbox({
  account,
  generation,
  source,
  projects,
  refresh,
  paths,
  onProject,
  providerOnly,
  initialFilter,
  onPick,
  renderDetail,
}: InboxProps & {
  account: string;
  generation: number;
  paths: Record<string, string>;
}) {
  const savedViews = useTrackerViews(source, generation);
  const [state, setState] = useState<TrackerState>(initialFilter ?? "open");
  const [external, setExternal] = useState<ReadonlySet<string>>(
    () => new Set(providerOnly ? projects.map((p) => p.id) : []),
  );
  const [action, setAction] = useState<Action>({ type: "retry" });
  const [scan, setScan] = useState<TrackerScan>({ key: "", hiddenProjects: [], active: false });
  const [revision, setRevision] = useState(0);
  const [detail, setDetail] = useState<TrackerTarget | null>(null);
  // This mounted instance is bound to one set of links, independent of renames.
  const [targets] = useState(() =>
    projects.map(({ id, repository_url }) => ({
      id,
      remote: repository_url || null,
      folder: Object.hasOwn(paths, id) ? paths[id] : null,
    })),
  );
  // Retry only missing pages. A full refresh, state change or a new owner must
  // invalidate every success, even if two providers use the same item numbers.
  const baseline = JSON.stringify([state, refresh, revision]);
  const request = JSON.stringify([baseline, scan.key]);
  const cache = useRef({
    baseline: "",
    request: "",
    base: new Map<string, TrackerResult>(),
    results: new Map<string, TrackerResult>(),
  });
  const [snapshot, setSnapshot] = useState<Snapshot>(() => ({
    request,
    results: new Map(),
    pending: targets.length,
  }));
  useEffect(() => {
    let stopped = false;
    let next = 0;
    const start = cache.current.request !== request;
    if (start) {
      const base =
        cache.current.baseline === baseline ? cache.current.base : new Map<string, TrackerResult>();
      // An older search's cursor, failure, and rows must never become another
      // search's starting point. Only the unfiltered state listing is shared.
      cache.current = { request, baseline, base, results: scan.active ? new Map(base) : base };
    }
    const { results, base } = cache.current;
    const jobs = targets.filter(({ id }) => {
      if (scan.hiddenProjects.includes(id)) return false;
      const result = results.get(id);
      if (!result) return true;
      if (start) return scan.active && !result.message && !!result.page?.next;
      if (action.type === "provider") return id === action.id;
      if (action.type === "more") return !result.message && !!result.page?.next;
      return !!result.message;
    });
    let pending = jobs.length;
    const valid = () =>
      !stopped &&
      cache.current.request === request &&
      useProjectRepositoryStore.getState().generation === generation;
    const publish = (remaining = pending) =>
      setSnapshot({ request, results: new Map(results), pending: remaining });
    const worker = async () => {
      while (valid() && next < jobs.length) {
        const { id, remote, folder } = jobs[next++]!;
        let previous = results.get(id);
        let remaining = scan.active ? searchPages : 1;
        do {
          const cursor = previous?.page?.next;
          let result: TrackerResult;
          if (!folder && !external.has(id)) result = { message: "No local checkout linked." };
          else {
            try {
              const page = await repositoryForgeAPI.trackerList(
                account,
                external.has(id) ? null : folder,
                remote,
                source,
                state,
                ...(cursor ? ([cursor] as const) : []),
              );
              if (!valid()) return;
              result = appendTrackerPage(previous, page);
            } catch (error) {
              // A failed continuation retains the existing results and cursor.
              // Never expose provider or transport errors in the combined view.
              result = {
                ...previous,
                message: external.has(id)
                  ? "Check the provider CLI and sign-in."
                  : typeof error === "string" && error.startsWith("Open this provider")
                    ? "Open this provider in its individual project."
                    : "Check the linked checkout and provider sign-in.",
              };
            }
          }
          if (!valid()) return;
          results.set(id, result);
          // Keep the first page (or invalidate it on an identity mismatch).
          // A transient failed continuation is retryable in this search alone.
          if (!cursor || !result.page) base.set(id, result);
          if (!cursor && scan.active && !previous?.page) remaining++;
          previous = result;
          if (result.message || !result.page?.next || --remaining <= 0) break;
          publish();
        } while (valid());
        pending--;
        publish();
      }
    };
    const begin = () => {
      if (!valid()) return;
      publish();
      for (let i = 0; i < Math.min(3, jobs.length); i++) void worker();
    };
    const deferred = start && scan.active && jobs.length > 0;
    // Keep explicit "Load more" available while typing. Its immediate read
    // cancels the debounce so a cursor is never consumed twice.
    publish(deferred ? 0 : pending);
    const timer = deferred ? window.setTimeout(begin, 300) : undefined;
    if (!deferred) void Promise.resolve().then(begin);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [account, baseline, external, generation, request, action, source, state, targets, scan]);
  const loaded: TrackerProject[] = [];
  const problems: TrackerProblem[] = [];
  for (const project of projects) {
    const result = snapshot.request === request ? snapshot.results.get(project.id) : undefined;
    if (!result) continue;
    const info = { projectId: project.id, project: project.name };
    if (result.message)
      problems.push({
        ...info,
        message: result.message,
        provider:
          external.has(project.id) || result.page
            ? undefined
            : (trackerProvider(project.repository_url) ?? undefined),
      });
    if (result.page) loaded.push({ ...info, ...result.page });
  }
  const current = detail && projects.find((p) => p.id === detail.projectId);
  return (
    <>
      <div className={current ? "hidden" : "flex min-h-0 min-w-0 flex-1 flex-col"}>
        <TrackerInbox
          source={source}
          savedViews={savedViews}
          filter={state}
          projects={loaded}
          projectOptions={projects.map((p) => ({ projectId: p.id, project: p.name }))}
          onScan={setScan}
          problems={problems}
          pending={snapshot.request === request ? snapshot.pending : targets.length}
          onFilter={setState}
          externalProjects={external}
          onProvider={(id) => {
            setAction({ type: "provider", id });
            setExternal((ids) => new Set([...ids, id]));
          }}
          onOpen={(target) => {
            if (external.has(target.projectId)) {
              void openSystemExternalLink(target.url).catch(() =>
                notify({ message: "Couldn’t open the item in your browser.", tone: "error" }),
              );
            } else if (renderDetail || onPick) {
              const page = loaded.find((p) => p.projectId === target.projectId);
              if (!page) return;
              const selection = {
                ...target,
                tracker: { account, remote: "https://" + page.repository },
              };
              if (onPick) onPick(selection);
              else setDetail(selection);
            }
          }}
          onProject={onProject}
          onRetry={() => setAction({ type: "retry" })}
          onLoadMore={() => setAction({ type: "more" })}
          onRefresh={() => setRevision((v) => v + 1)}
        />
      </div>
      {current && detail && (
        <>
          <TrackerBack project={current.name} onBack={() => setDetail(null)} />
          {renderDetail?.(current, detail)}
        </>
      )}
    </>
  );
}
