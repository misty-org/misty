import { ProjectTrackerPicker } from "./ProjectTrackerPicker";
import type { SpaceProject } from "./task_types";
import { includeTrackerSelection, type LocalTrackerTarget as TrackerTarget } from "./tracker_pages";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { EmptyState, SplitHandle, SplitPane, SplitPanes, TabStrip, notify } from "@misty/ui";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { repositoryForgeAPI, type ForgeIssue } from "@/features/agents/project_repository";
import { IssueStateIcon, forgeKindFromUrl, forgeLabelName, formatForgeError } from "./ForgeVisuals";
import { IssueList, type IssueStateFilter } from "./IssueList";
import { TrackerThreadLinks } from "@/features/agents/tracker_links";
import { IssueOverview } from "./IssueOverview";
import { IssueDialog } from "./IssueDialog";
import { trackerFieldLookup } from "./tracker_field_lookup";
import { forgeUrl } from "./ProjectRepositorySurface";

interface IssueProps {
  spaceId?: string;
  checkout: string;
  initialItem?: TrackerTarget;
  projectTable?: React.ReactNode;
  trackerProject?: SpaceProject;
  repoLabel: string;
  webUrl: string | null;
  onStartWorkspace?(issue: ForgeIssue): void;
  onCreateTask?(issue: ForgeIssue): Promise<void>;
}

export function ProjectIssuesView(props: IssueProps) {
  // The same issue number can belong to unrelated repositories. Never carry
  // drafts, loaded rows or mutation targets across a checkout change.
  return (
    <RepositoryIssues
      key={JSON.stringify([props.spaceId, props.checkout, props.webUrl])}
      {...props}
    />
  );
}

function RepositoryIssues({
  spaceId,
  checkout,
  initialItem,
  trackerProject,
  projectTable,
  repoLabel,
  webUrl,
  onCreateTask,
  onStartWorkspace,
}: IssueProps) {
  const forge = forgeKindFromUrl(webUrl);
  const issuesUrl = webUrl && forgeUrl(webUrl, "issues");
  const [stateFilter, setStateFilter] = useState<IssueStateFilter>(
    initialItem?.filter === "merged" ? "open" : (initialItem?.filter ?? "open"),
  );
  const [issues, setIssues] = useState<ForgeIssue[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [openTabs, setOpenTabs] = useState<number[]>(initialItem ? [initialItem.number] : []);
  const pendingItem = useRef(initialItem);
  const revealSelection = useRef(false);
  const [activeNumber, setActiveNumber] = useState<number | null>(initialItem?.number ?? null);
  const [drafts, setDrafts] = useState<Record<number, string>>({});
  const [commenting, setCommenting] = useState<number | null>(null);
  const [updatingState, setUpdatingState] = useState(false);
  const [creatingIssue, setCreatingIssue] = useState(false);
  const request = useRef<symbol | null>(null);
  const load = useCallback(async () => {
    const token = Symbol();
    request.current = token;
    setLoading(true);
    setError(null);
    try {
      let list = await repositoryForgeAPI.issues(checkout, stateFilter);
      if (request.current !== token) return;
      // Equal numbers across repositories must never open a different review.
      const target = pendingItem.current;
      if (target && target.filter === stateFilter) {
        const selected = await includeTrackerSelection(
          list,
          target,
          checkout,
          repositoryForgeAPI.trackerIssue,
        );
        if (request.current !== token) return;
        if (!selected) {
          setError("This item is no longer in the project list. Go back and refresh all projects.");
          return;
        }
        list = selected;
        if (revealSelection.current) {
          revealSelection.current = false;
          setActiveNumber(target.number);
          setOpenTabs((tabs) => (tabs.includes(target.number) ? tabs : [...tabs, target.number]));
        }
      }
      // Older selections need the same verified read on refresh. A filter
      // change abandons the selection instead of pinning it across states.
      if (!target?.tracker || target.filter !== stateFilter) {
        pendingItem.current = undefined;
        revealSelection.current = false;
      }
      setIssues(list);
      setActiveNumber((current) =>
        list.some((item) => item.number === current) ? current : (list[0]?.number ?? null),
      );
    } catch (cause) {
      if (request.current === token) setError(formatForgeError(cause, "Couldn't load issues."));
    } finally {
      if (request.current === token) setLoading(false);
    }
  }, [checkout, stateFilter]);
  // Refresh the filter that is visible when the mutation settles. A late
  // response must not replace a more recent search or a new checkout.
  const refresh = useRef<typeof load | null>(null);
  useLayoutEffect(() => {
    refresh.current = load;
    return () => {
      refresh.current = null;
      request.current = null;
    };
  }, [load]);
  useEffect(() => {
    void load();
  }, [load]);

  const active = issues.find((issue) => issue.number === activeNumber);
  useEffect(() => {
    if (!active) return;
    setOpenTabs((tabs) => (tabs.includes(active.number) ? tabs : [...tabs, active.number]));
  }, [active]);
  const visibleTabs = openTabs.flatMap((id) => issues.filter((issue) => issue.number === id));
  const closeTab = (number: number) => {
    if (visibleTabs.length < 2) return;
    setOpenTabs((tabs) => tabs.filter((id) => id !== number));
    if (active?.number === number) {
      const index = visibleTabs.findIndex((issue) => issue.number === number);
      setActiveNumber((visibleTabs[index + 1] ?? visibleTabs[index - 1])?.number ?? null);
    }
  };
  const labels = useMemo(() => {
    const map = new Map<string, string | undefined>();
    for (const issue of issues) {
      for (const label of issue.labels)
        if (!map.get(label)) map.set(label, issue.labelColors?.[label]);
    }
    return map;
  }, [issues]);
  const comment = active ? (drafts[active.number] ?? "") : "";
  const setComment = (value: string) => {
    if (active) setDrafts((previous) => ({ ...previous, [active.number]: value }));
  };
  const submitComment = async () => {
    if (!active || !comment.trim() || commenting !== null) return;
    setCommenting(active.number);
    try {
      await repositoryForgeAPI.commentIssue(checkout, active.number, comment.trim());
      setComment("");
      notify({ message: "Comment posted to #" + active.number + "." });
      void refresh.current?.();
    } catch (cause) {
      notify({ message: formatForgeError(cause, "Couldn't post comment."), tone: "error" });
    } finally {
      setCommenting(null);
    }
  };
  const changeState = async (next: "open" | "closed") => {
    if (!active || updatingState || active.state.toLowerCase() === next) return;
    setUpdatingState(true);
    try {
      await repositoryForgeAPI.setIssueState(checkout, active.number, next);
      if (pendingItem.current?.number === active.number && pendingItem.current.filter !== "all")
        pendingItem.current = undefined;
      notify({ message: (next === "closed" ? "Closed #" : "Reopened #") + active.number + "." });
      void refresh.current?.();
    } catch (cause) {
      notify({ message: formatForgeError(cause, "Couldn't update issue state."), tone: "error" });
    } finally {
      setUpdatingState(false);
    }
  };
  return (
    <section
      aria-label="Issues"
      className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
    >
      <SplitPanes direction="horizontal" className="min-h-0 flex-1 overflow-hidden">
        <SplitPane
          defaultSize={36}
          minSize={24}
          maxSize={52}
          className="flex min-h-0 min-w-0 flex-col overflow-hidden"
        >
          <IssueList
            issues={issues}
            forge={forge}
            repoLabel={repoLabel}
            loading={loading}
            error={error}
            stateFilter={stateFilter}
            setStateFilter={setStateFilter}
            activeNumber={active?.number}
            selectIssue={setActiveNumber}
            load={load}
            onCreate={() => setCreatingIssue(true)}
          />
          {projectTable}
          {trackerProject && issues.length >= 50 && (
            <ProjectTrackerPicker
              project={trackerProject}
              source="issues"
              filter={stateFilter}
              disabled={loading}
              onPick={(item) => {
                if (item.filter === "merged") return;
                pendingItem.current = item;
                revealSelection.current = true;
                if (item.filter !== stateFilter) setStateFilter(item.filter);
                else void load();
              }}
            />
          )}
        </SplitPane>
        <SplitHandle direction="horizontal" seam label="Resize issues list" />
        <SplitPane defaultSize={64} className="flex min-h-0 min-w-0 flex-col overflow-hidden">
          {active ? (
            <div className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden">
              <TabStrip
                compact
                label="Open issues"
                active={String(active.number)}
                tabs={visibleTabs.map((issue) => ({
                  id: String(issue.number),
                  label: "#" + issue.number,
                  full: "#" + issue.number + " " + issue.title,
                  icon: <IssueStateIcon state={issue.state} />,
                  closeLabel: visibleTabs.length > 1 ? "Close #" + issue.number : undefined,
                }))}
                onSelect={(id) => setActiveNumber(Number(id))}
                onClose={(id) => closeTab(Number(id))}
              />
              <IssueOverview
                issue={active}
                privateLinks={
                  !loading &&
                  !error && (
                    <TrackerThreadLinks
                      spaceId={spaceId}
                      projectId={trackerProject?.id ?? initialItem?.projectId}
                      kind="issue"
                      item={active}
                    />
                  )
                }
                fields={trackerFieldLookup(
                  "issue",
                  active,
                  checkout,
                  webUrl,
                  spaceId,
                  loading || !!error || updatingState || commenting !== null,
                  () => {
                    const selected = pendingItem.current;
                    if (selected?.number === active.number && selected.filter !== "all")
                      pendingItem.current = undefined;
                  },
                )}
                forge={forge}
                repoLabel={repoLabel}
                onCreateTask={onCreateTask ? () => void onCreateTask(active) : undefined}
                onStartWorkspace={onStartWorkspace ? () => onStartWorkspace(active) : undefined}
                load={load}
                updatingState={updatingState || loading || !!error}
                setIssueState={changeState}
                commenting={commenting !== null}
                comment={comment}
                setComment={setComment}
                submitComment={submitComment}
              />
            </div>
          ) : (
            <EmptyState
              title="Select an issue"
              line={
                "Choose an issue from " +
                (repoLabel || "this repository") +
                " to view its description, labels, and comments."
              }
              action={
                issuesUrl
                  ? {
                      label: "Open on " + forgeLabelName(forge),
                      onClick: () => void openExternalLink(issuesUrl),
                    }
                  : undefined
              }
            />
          )}
        </SplitPane>
      </SplitPanes>
      <IssueDialog
        webUrl={webUrl}
        spaceId={spaceId}
        open={creatingIssue}
        checkout={checkout}
        repoLabel={repoLabel}
        labels={labels}
        onClose={() => setCreatingIssue(false)}
        onCreated={() => void refresh.current?.()}
      />
    </section>
  );
}
