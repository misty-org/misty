import { useEffect, useMemo, useState } from "react";
import { Copy, FilePenLine, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  IconButton,
  ListRow,
  MenuItem,
  RowGroup,
  RowTools,
  SearchField,
  Text,
  notify,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { useAuth } from "@/features/account";
import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import { agentAccountId } from "@/features/agents/runEvents";
import { setBrowserWebviewsSuspended } from "@/features/app-windows";
import { fieldScore } from "@/features/search";
import {
  openDraftTarget,
  refreshDraftsNow,
  resolveDraftDeviceName,
  resolveDraftMetadata,
  useDraftsDialogStore,
} from "./draftsSync";
import {
  deleteDraftByKey,
  restoreDraftEntry,
  useAccountDrafts,
  type StoredDraftEntry,
} from "./workspaces/useSessionDraft";

interface PresentedDraft {
  entry: StoredDraftEntry;
  title: string;
  folderLabel: string;
  snippet: string;
  fromOtherDevice: boolean;
  deviceLabel: string;
}

function formatSnippet(text: string): string {
  const collapsed = text.replace(/\s+/g, " ").trim();
  return collapsed.length > 220 ? collapsed.slice(0, 220) : collapsed;
}

function matchesQuery(item: PresentedDraft, rawQuery: string): number {
  const q = rawQuery.trim();
  if (!q) return 1;
  const fuzzy = fieldScore(q, item.title, item.folderLabel, item.deviceLabel, item.entry.text);
  if (fuzzy > 0) return fuzzy;
  const terms = q.toLowerCase().split(/\s+/).filter(Boolean);
  const haystack =
    `${item.title} ${item.folderLabel} ${item.deviceLabel} ${item.entry.text}`.toLowerCase();
  return terms.every((term) => haystack.includes(term)) ? 1 : 0;
}

/** Searchable list of every unsent composer draft kept locally or synced from another device. */
export function DraftsDialog() {
  const open = useDraftsDialogStore((state) => state.open);
  const setOpen = useDraftsDialogStore((state) => state.setOpen);

  useEffect(() => {
    setBrowserWebviewsSuspended(open, "drafts-dialog");
    return () => setBrowserWebviewsSuspended(false, "drafts-dialog");
  }, [open]);

  if (!open) return null;
  return <OpenDraftsDialog setOpen={setOpen} />;
}

function OpenDraftsDialog({ setOpen }: { setOpen: (open: boolean) => void }) {
  const { user } = useAuth();
  const currentDeviceId = useCurrentDeviceId();
  const accountId = user?.id || agentAccountId() || "local";
  const drafts = useAccountDrafts(accountId);
  const [query, setQuery] = useState("");
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  useEffect(() => {
    refreshDraftsNow();
  }, []);

  const presented = useMemo<PresentedDraft[]>(() => {
    return drafts.map((entry) => {
      const liveMeta = resolveDraftMetadata({
        accountId,
        scope: entry.scope,
        workspaceId: entry.workspaceId,
        target: entry.target,
        targetKind: entry.targetKind,
        targetId: entry.targetId,
      });
      const title =
        liveMeta.title && liveMeta.title !== "Thread" && liveMeta.title !== "Workspace"
          ? liveMeta.title
          : entry.title || liveMeta.title || "Unsent draft";
      const folderLabel =
        liveMeta.folderLabel && liveMeta.folderLabel !== "Build"
          ? liveMeta.folderLabel
          : entry.folderLabel || liveMeta.folderLabel || "";
      const fromOtherDevice = Boolean(
        entry.fromRemote ||
        (entry.deviceId && currentDeviceId && entry.deviceId !== currentDeviceId),
      );
      const deviceLabel = fromOtherDevice ? resolveDraftDeviceName(entry.deviceId) : "";
      return {
        entry,
        title,
        folderLabel,
        snippet: formatSnippet(entry.text),
        fromOtherDevice,
        deviceLabel,
      };
    });
  }, [accountId, currentDeviceId, drafts]);

  const filtered = useMemo(() => {
    const trimmed = query.trim();
    if (!trimmed) return presented;
    return presented
      .map((item) => ({ item, score: matchesQuery(item, trimmed) }))
      .filter((hit) => hit.score > 0)
      .sort(
        (a, b) =>
          b.score - a.score ||
          b.item.entry.updatedAt - a.item.entry.updatedAt ||
          a.item.entry.draftKey.localeCompare(b.item.entry.draftKey),
      )
      .map((hit) => hit.item);
  }, [presented, query]);

  const handleOpen = (item: PresentedDraft) => {
    setOpen(false);
    openDraftTarget(item.entry);
  };

  const handleCopy = async (item: PresentedDraft) => {
    try {
      await navigator.clipboard.writeText(item.entry.text);
      notify({ message: "Draft copied" });
    } catch {
      notify({ tone: "error", message: "Could not copy draft to the clipboard." });
    }
  };

  const handleDelete = async (item: PresentedDraft) => {
    await confirm({
      title: `Delete draft for "${item.title}"?`,
      what: "This removes the unsent draft on this computer and your other devices.",
      confirmLabel: "Delete",
      onConfirm: () => {
        const removed = deleteDraftByKey(accountId, item.entry.draftKey);
        if (!removed) return;
        notify({
          message: "Draft deleted",
          action: {
            label: "Undo",
            onSelect: () => restoreDraftEntry(accountId, removed),
          },
        });
      },
    });
  };

  const countLabel =
    drafts.length === 0
      ? "No unsent drafts"
      : query.trim()
        ? `${filtered.length} of ${drafts.length} drafts`
        : drafts.length === 1
          ? "1 unsent draft"
          : `${drafts.length} unsent drafts`;

  return (
    <>
      <Dialog open onOpenChange={setOpen}>
        <DialogContent size="lg" layout="scroll">
          <DialogHeader>
            <DialogTitle>Drafts</DialogTitle>
            <DialogDescription>
              Unsent messages kept across restarts and synced across your devices.
            </DialogDescription>
          </DialogHeader>
          <div className="shrink-0">
            <SearchField
              wide
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              onKeyDown={(event) => {
                if (event.key === "Enter" && filtered[0]) {
                  event.preventDefault();
                  handleOpen(filtered[0]);
                }
              }}
              placeholder="Search drafts by chat, folder, or text"
              aria-label="Search drafts"
              autoFocus
            />
          </div>
          <DialogBody className="py-1">
            {filtered.length === 0 ? (
              <EmptyState
                inline
                icon={FilePenLine}
                title={drafts.length === 0 ? "No unsent drafts" : "No matching drafts"}
              />
            ) : (
              <RowGroup>
                {filtered.map((item) => (
                  <ListRow
                    key={item.entry.draftKey}
                    label={item.title}
                    description={item.snippet}
                    badge={
                      item.folderLabel || item.fromOtherDevice ? (
                        <span className="flex items-center gap-1">
                          {item.folderLabel ? (
                            <Badge variant="outline">{item.folderLabel}</Badge>
                          ) : null}
                          {item.fromOtherDevice ? (
                            <Badge tone="blue">{item.deviceLabel}</Badge>
                          ) : null}
                        </span>
                      ) : undefined
                    }
                    state={{ kind: "time", at: item.entry.updatedAt }}
                    onOpen={() => handleOpen(item)}
                    trailing={
                      <RowTools reveal="hover">
                        <IconButton
                          label="Copy draft"
                          variant="quiet"
                          onClick={(event) => {
                            event.stopPropagation();
                            void handleCopy(item);
                          }}
                        >
                          <Copy />
                        </IconButton>
                        <IconButton
                          label="Delete draft"
                          variant="quiet"
                          onClick={(event) => {
                            event.stopPropagation();
                            void handleDelete(item);
                          }}
                        >
                          <Trash2 />
                        </IconButton>
                      </RowTools>
                    }
                    menu={
                      <>
                        <MenuItem label="Open" onSelect={() => handleOpen(item)} />
                        <MenuItem label="Copy text" onSelect={() => void handleCopy(item)} />
                        <MenuItem label="Delete" danger onSelect={() => void handleDelete(item)} />
                      </>
                    }
                  />
                ))}
              </RowGroup>
            )}
          </DialogBody>
          <DialogFooter
            start={
              <Text size="meta" tone="muted">
                {countLabel}
              </Text>
            }
          >
            <Button type="button" size="md" variant="secondary" onClick={() => setOpen(false)}>
              Done
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      {confirmDialog}
    </>
  );
}
