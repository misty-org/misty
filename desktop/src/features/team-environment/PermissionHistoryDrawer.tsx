import { useCallback, useEffect, useMemo, useState } from "react";
import { RefreshCw, RotateCcw } from "lucide-react";
import {
  Badge,
  Button,
  CodeBlock,
  ConfirmDeleteDialog,
  ErrorState,
  ListRow,
  OptionSelect,
  PaneLoading,
  RowGroup,
  Sheet,
  SheetContent,
  SheetDescription,
  SheetTitle,
  Text,
  notify,
} from "@misty-ui/desktop";
import { errorText } from "@/shared/lib/format";
import {
  buildRevisionDiffPreview,
  formatHistoryEntrySnapshot,
  useTeamEnvStore,
  type SpacePermissionHistoryEntry,
  type TeamHistoryPage,
} from "./teamEnvApi";

const PAGE_LABELS: Record<TeamHistoryPage, string> = {
  plain_policy: "Approval policy",
  social: "Social",
  tasks: "Tasks",
  library: "Library",
  work: "Shared workspaces",
};

const FILTER_OPTIONS: Array<{ value: string; label: string }> = [
  { value: "", label: "All Space rules" },
  { value: "plain_policy", label: PAGE_LABELS.plain_policy },
  { value: "social", label: PAGE_LABELS.social },
  { value: "tasks", label: PAGE_LABELS.tasks },
  { value: "library", label: PAGE_LABELS.library },
  { value: "work", label: PAGE_LABELS.work },
];

const timestampFormatter = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});

function formatTimestamp(iso: string): string {
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? iso : timestampFormatter.format(date);
}

export function PermissionHistoryDrawer({
  spaceId,
  open,
  onOpenChange,
  lockedPage,
  onRestored,
}: {
  spaceId: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** When opened from a specific page or PlaceRules, locks the filter to that page. */
  lockedPage?: TeamHistoryPage;
  onRestored?: () => void;
}) {
  const [filterPage, setFilterPage] = useState<string>(lockedPage ?? "");
  const effectivePage = lockedPage ?? filterPage;
  const cacheKey = effectivePage || "all";

  const entries = useTeamEnvStore((state) => state.bySpace[spaceId]?.historyByPage[cacheKey]);
  const canEdit = useTeamEnvStore(
    (state) =>
      state.bySpace[spaceId]?.historyCanEdit ??
      state.bySpace[spaceId]?.environment?.can_edit ??
      false,
  );

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [selectedId, setSelectedId] = useState<string>("");
  const [restoreTarget, setRestoreTarget] = useState<SpacePermissionHistoryEntry | null>(null);

  const load = useCallback(async () => {
    if (!spaceId) return;
    setLoading(true);
    setError("");
    try {
      const rows = await useTeamEnvStore.getState().loadHistory(spaceId, effectivePage);
      setSelectedId((prev) => (rows.some((row) => row.id === prev) ? prev : (rows[0]?.id ?? "")));
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  }, [effectivePage, spaceId]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const list = useMemo(() => entries ?? [], [entries]);
  const selected = useMemo(
    () => list.find((item) => item.id === selectedId) ?? list[0] ?? null,
    [list, selectedId],
  );

  const latestForSelectedPage = useMemo(() => {
    if (!selected) return null;
    return list.find((item) => item.page === selected.page) ?? null;
  }, [list, selected]);

  const previousForSelectedPage = useMemo(() => {
    if (!selected) return null;
    const samePage = list.filter((item) => item.page === selected.page);
    const index = samePage.findIndex((item) => item.id === selected.id);
    return index >= 0 ? (samePage[index + 1] ?? null) : null;
  }, [list, selected]);

  const selectedSnapshot = selected ? formatHistoryEntrySnapshot(selected) : "";
  const compareBase = previousForSelectedPage
    ? formatHistoryEntrySnapshot(previousForSelectedPage)
    : "";
  const diffAgainstPrevious = selected
    ? previousForSelectedPage
      ? buildRevisionDiffPreview(compareBase, selectedSnapshot)
      : selectedSnapshot
    : "";

  const isLatestRevision =
    selected !== null && latestForSelectedPage !== null && selected.id === latestForSelectedPage.id;

  const confirmRestore = async () => {
    if (!restoreTarget) return;
    await useTeamEnvStore
      .getState()
      .restoreHistory(spaceId, restoreTarget.id, `Restored revision #${restoreTarget.revision}`);
    notify({
      message: `Restored ${PAGE_LABELS[restoreTarget.page]} to revision #${restoreTarget.revision} as a new revision.`,
    });
    setRestoreTarget(null);
    onRestored?.();
  };

  return (
    <>
      <Sheet open={open} onOpenChange={onOpenChange}>
        <SheetContent side="right" className="flex h-full min-h-0 flex-col sm:max-w-xl">
          <div className="flex flex-col gap-1 pr-8">
            <SheetTitle>Permission version history</SheetTitle>
            <SheetDescription>
              Every saved revision is immutable. Restoring an older version creates a new revision.
            </SheetDescription>
          </div>

          <div className="flex items-center justify-between gap-2">
            {lockedPage ? (
              <Badge variant="secondary">{PAGE_LABELS[lockedPage]}</Badge>
            ) : (
              <OptionSelect
                aria-label="Filter history by rule scope"
                value={filterPage}
                options={FILTER_OPTIONS}
                onValueChange={(next) => {
                  setFilterPage(next);
                  setSelectedId("");
                }}
              />
            )}
            <Button size="md" variant="quiet" disabled={loading} onClick={() => void load()}>
              <RefreshCw aria-hidden="true" />
              Refresh
            </Button>
          </div>

          <div className="misty-scrollbar flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto pr-1">
            {error ? (
              <ErrorState
                inline
                title="Version history couldn't load"
                line={error}
                action={{ label: "Try again", icon: RefreshCw, onClick: () => void load() }}
              />
            ) : loading && list.length === 0 ? (
              <PaneLoading label="Permission version history" inline />
            ) : list.length === 0 ? (
              <Text size="meta" tone="muted" wrap>
                No saved revisions yet for this scope. Revisions appear automatically whenever a
                Space admin saves changes.
              </Text>
            ) : (
              <>
                <RowGroup>
                  {list.map((entry) => {
                    const who = entry.updated_by_name || "Space admin";
                    const summaryText = entry.summary || "Saved revision";
                    return (
                      <ListRow
                        key={entry.id}
                        label={`${PAGE_LABELS[entry.page]}, Rev #${entry.revision}`}
                        description={`${summaryText} — ${who}, ${formatTimestamp(entry.created_at)}`}
                        badge={
                          latestForSelectedPage?.page === entry.page &&
                          latestForSelectedPage.id === entry.id ? (
                            <Badge tone="green">Current</Badge>
                          ) : undefined
                        }
                        selected={selected?.id === entry.id}
                        onOpen={() => setSelectedId(entry.id)}
                      />
                    );
                  })}
                </RowGroup>

                {selected ? (
                  <div className="flex flex-col gap-3">
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex min-w-0 flex-col gap-0.5">
                        <Text size="control" tone="bright">
                          {PAGE_LABELS[selected.page]}, Rev #{selected.revision}
                        </Text>
                        <Text size="caption" tone="muted">
                          Changed by {selected.updated_by_name || "Space admin"} on{" "}
                          {formatTimestamp(selected.created_at)}
                        </Text>
                      </div>
                      {canEdit && !isLatestRevision ? (
                        <Button
                          size="md"
                          variant="secondary"
                          onClick={() => setRestoreTarget(selected)}
                        >
                          <RotateCcw aria-hidden="true" />
                          Restore this version
                        </Button>
                      ) : null}
                    </div>

                    {selected.summary ? (
                      <Text size="meta" tone="muted" wrap>
                        {selected.summary}
                      </Text>
                    ) : null}

                    <CodeBlock
                      header={
                        previousForSelectedPage
                          ? `Changes since Rev #${previousForSelectedPage.revision}`
                          : "Snapshot"
                      }
                      code={diffAgainstPrevious}
                      wrap
                    />

                    {previousForSelectedPage ? (
                      <CodeBlock header="Full snapshot" code={selectedSnapshot} wrap />
                    ) : null}
                  </div>
                ) : null}
              </>
            )}
          </div>
        </SheetContent>
      </Sheet>

      <ConfirmDeleteDialog
        open={restoreTarget !== null}
        onOpenChange={(next) => {
          if (!next) setRestoreTarget(null);
        }}
        title={
          restoreTarget
            ? `Restore ${PAGE_LABELS[restoreTarget.page]} to Rev #${restoreTarget.revision}?`
            : "Restore version?"
        }
        what="This applies the selected rules for everyone in this Space as a new monotonic revision. Older revisions remain in history."
        confirmLabel="Restore"
        onConfirm={confirmRestore}
      />
    </>
  );
}
