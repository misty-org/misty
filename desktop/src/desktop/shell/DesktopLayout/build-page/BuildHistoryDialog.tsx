import { useMemo, useState } from "react";
import { create } from "zustand";
import { History } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  EmptyState,
  RowGroup,
  Text,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { requestOpenRoute } from "@/shared/lib/open_route";
import {
  buildThreadPath,
  removeBuildThread,
  restoreBuildThread,
  useBuildThreadsState,
  type BuildThread,
} from "./build_threads";
import { everyChat, filterHistory, type HistoryFilter } from "./build_history_filter";
import { BuildHistoryFilterBar } from "./BuildHistoryFilterBar";
import { BuildHistoryRow } from "./BuildHistoryRow";
import { BuildHistorySelectionBar } from "./BuildHistorySelectionBar";
import { archiveChats } from "./list/ArchiveChat";
import { BulkPullRequestDialog } from "./review/BulkPullRequestDialog";
import { toggleBuildThreadLabel, toggleBuildThreadPin } from "./build_thread_actions";

const useBuildHistoryStore = create<{
  open: boolean;
  openDialog(): void;
  close(): void;
}>((set) => ({
  open: false,
  openDialog: () => set({ open: true }),
  close: () => set({ open: false }),
}));

export function openBuildHistoryDialog() {
  useBuildHistoryStore.getState().openDialog();
}

/** Every chat of Build. It is mounted for the whole window, so it finds the window's own list itself. */
export function BuildHistoryDialog({ scope: scopeProp }: { scope?: string } = {}) {
  const { account, profile, windowId } = useNavigationOwner();
  const scope = scopeProp || globalScopeKey(account, profile, windowId);
  const open = useBuildHistoryStore((state) => state.open);
  const close = useBuildHistoryStore((state) => state.close);
  const { threads } = useBuildThreadsState(scope);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  const [filter, setFilter] = useState<HistoryFilter>(everyChat);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
  const [pulls, setPulls] = useState<string[] | null>(null);

  const filtered = useMemo(() => filterHistory(threads, filter), [filter, threads]);
  const selectedThreads = useMemo(
    () => filtered.filter((t) => selectedIds.has(t.id)),
    [filtered, selectedIds],
  );

  const toggleSelect = (id: string) =>
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const bulkArchive = () => {
    for (const t of selectedThreads) if (t.archived) restoreBuildThread(scope, t.id);
    archiveChats(
      scope,
      selectedThreads.filter((t) => !t.archived),
    );
    setSelectedIds(new Set());
  };

  const bulkPin = () => {
    for (const t of selectedThreads) toggleBuildThreadPin(scope, t.id);
    setSelectedIds(new Set());
  };

  const bulkDelete = async () => {
    const count = selectedThreads.length;
    if (!count) return;
    const ok = await confirm({
      title: `Delete ${count} thread${count === 1 ? "" : "s"}?`,
      what: "Selected Build threads will be removed from your history list.",
      onConfirm: async () => {
        for (const t of selectedThreads) removeBuildThread(scope, t.id);
      },
    });
    if (ok) {
      setSelectedIds(new Set());
      notify({ message: `Deleted ${count} thread${count === 1 ? "" : "s"}.` });
    }
  };

  const openThread = (thread: BuildThread) => {
    if (thread.archived) restoreBuildThread(scope, thread.id);
    requestOpenRoute(buildThreadPath(thread.id));
    close();
  };

  return (
    <>
      <Dialog open={open} onOpenChange={(next) => !next && close()}>
        <DialogContent className="max-w-4xl">
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2">
              <History />
              Build history ({filtered.length})
            </DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-3">
            <BuildHistoryFilterBar
              threads={threads}
              filter={filter}
              onChange={(change) => setFilter((current) => ({ ...current, ...change }))}
            />

            {selectedThreads.length > 0 ? (
              <BuildHistorySelectionBar
                count={selectedThreads.length}
                onTogglePin={bulkPin}
                onLabel={(label) => {
                  for (const t of selectedThreads) toggleBuildThreadLabel(scope, t.id, label);
                  setSelectedIds(new Set());
                }}
                onPullRequests={() => setPulls(selectedThreads.map((t) => t.id))}
                onToggleArchive={bulkArchive}
                onDelete={() => void bulkDelete()}
                onClear={() => setSelectedIds(new Set())}
              />
            ) : (
              <div className="flex items-center justify-between px-1">
                <Text size="caption" tone="muted">
                  Showing {filtered.length} of {threads.length} threads
                </Text>
                {filtered.length > 0 ? (
                  <Button
                    size="sm"
                    variant="quiet"
                    onClick={() => setSelectedIds(new Set(filtered.map((t) => t.id)))}
                  >
                    Select all
                  </Button>
                ) : null}
              </div>
            )}

            {filtered.length === 0 ? (
              <EmptyState
                inline
                title="No threads match"
                line="Adjust your filters or search query."
              />
            ) : (
              <div className="misty-scrollbar max-h-[56vh] overflow-y-auto">
                <RowGroup>
                  {filtered.map((thread) => (
                    <BuildHistoryRow
                      key={thread.id}
                      thread={thread}
                      checked={selectedIds.has(thread.id)}
                      onToggle={() => toggleSelect(thread.id)}
                      onOpen={() => openThread(thread)}
                      onTogglePin={() => toggleBuildThreadPin(scope, thread.id)}
                      onToggleArchive={() =>
                        thread.archived
                          ? restoreBuildThread(scope, thread.id)
                          : archiveChats(scope, [thread])
                      }
                    />
                  ))}
                </RowGroup>
              </div>
            )}
          </DialogBody>
        </DialogContent>
      </Dialog>
      {pulls ? <BulkPullRequestDialog threadIds={pulls} onClose={() => setPulls(null)} /> : null}
      {confirmDialog}
    </>
  );
}
