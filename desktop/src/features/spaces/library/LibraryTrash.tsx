import { useCallback, useEffect, useState } from "react";
import { Clock, RotateCcw, Trash2 } from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  ErrorState,
  ListRow,
  MenuCheckItem,
  MenuItem,
  MenuTrigger,
  PaneLoading,
  RowActions,
  Text,
  notify,
} from "@misty-ui/desktop";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { onArtifactChange } from "@/features/spaces/artifacts/artifactEvents";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { useSpaceCan } from "@/features/spaces/roles/useSpaceRoles";
import { useLibrary } from "./LibraryProvider";
import { kindName, titleOf } from "./libraryShelf";

const RETENTION_CHOICES = [7, 14, 30, 60, 90] as const;
const day = new Intl.DateTimeFormat([], { month: "long", day: "numeric" });

/** What is in Trash, kept current while it is shown. */
export function useTrash(spaceId: string) {
  const [items, setItems] = useState<Artifact[] | null>(null);
  const [error, setError] = useState("");
  const load = useCallback(() => {
    artifactsAPI.trash(spaceId).then(
      (found) => {
        setError("");
        const unique = [...new Map(found.map((item) => [item.id, item])).values()];
        setItems(unique.sort((a, b) => (b.trashed_at ?? "").localeCompare(a.trashed_at ?? "")));
      },
      (cause: unknown) =>
        setError(cause instanceof Error && cause.message ? cause.message : "Trash couldn't load."),
    );
  }, [spaceId]);
  useEffect(() => {
    load();
    let timer = 0;
    const stop = onArtifactChange((change) => {
      if (change.spaceId !== spaceId) return;
      window.clearTimeout(timer);
      timer = window.setTimeout(load, 250);
    });
    return () => {
      stop();
      window.clearTimeout(timer);
    };
  }, [load, spaceId]);
  return { items, error, load };
}

export function LibraryTrash() {
  const { spaceId, shelf, manages, restore, remove } = useLibrary();
  const { items, error, load } = useTrash(spaceId);
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const setTrashRetention = useSpacesStore((state) => state.setTrashRetention);
  const canManage = useSpaceCan(spaceId, "artifacts.manage");
  const retentionDays = space?.trash_retention_days ?? 30;
  const keptFor = retentionDays * 86_400_000;
  const [savingRetention, setSavingRetention] = useState(false);

  const changeRetention = async (days: number) => {
    if (days === retentionDays) return;
    setSavingRetention(true);
    try {
      await setTrashRetention(spaceId, days);
      notify({ message: `Trash retention set to ${days} days.` });
    } catch (cause) {
      notify({
        message:
          cause instanceof Error && cause.message
            ? cause.message
            : "Could not update Trash retention.",
        tone: "error",
      });
    } finally {
      setSavingRetention(false);
    }
  };

  const retentionBar = (
    <div className="flex items-center justify-between gap-2 border-b px-(--ui-page-inset) py-2">
      <Text size="meta" tone="muted">
        Items in Trash are deleted permanently after {retentionDays} days.
      </Text>
      {canManage ? (
        <DropdownMenu>
          <MenuTrigger
            icon={Clock}
            label="Trash retention"
            value={`Keep for ${retentionDays} days`}
            disabled={savingRetention}
          />
          <DropdownMenuContent align="end">
            {RETENTION_CHOICES.map((days) => (
              <MenuCheckItem
                key={days}
                label={`${days} days`}
                checked={days === retentionDays}
                closeOnSelect
                onCheckedChange={() => void changeRetention(days)}
              />
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
      ) : null}
    </div>
  );

  if (!items)
    return error ? (
      <ErrorState
        title="Trash couldn't load"
        line={error}
        action={{ label: "Try again", variant: "secondary", onClick: load }}
      />
    ) : (
      <PaneLoading label="Loading Trash" />
    );
  if (!items.length)
    return (
      <div className="flex h-full flex-col">
        {retentionBar}
        <EmptyState title="Trash is empty" />
      </div>
    );
  return (
    <div className="flex h-full min-h-0 flex-col">
      {retentionBar}
      <div className="misty-scrollbar min-h-0 flex-1 overflow-y-auto px-(--ui-page-inset) py-3">
        {items.map((item) => {
          const book = shelf.parentOf(item);
          const goes = day.format(Date.parse(item.trashed_at ?? "") + keptFor);
          return (
            <ListRow
              key={item.id}
              label={titleOf(item)}
              description={`${kindName(item)}${book ? ` in ${titleOf(book)}` : ""}. Deleted for good on ${goes}.`}
              trailing={
                manages(item) ? (
                  <span className="flex items-center gap-1">
                    <Button variant="secondary" icon={RotateCcw} onClick={() => restore(item)}>
                      Restore
                    </Button>
                    <RowActions label={`${titleOf(item)} actions`}>
                      <MenuItem
                        icon={Trash2}
                        label="Delete for good"
                        danger
                        onSelect={() => remove(item)}
                      />
                    </RowActions>
                  </span>
                ) : undefined
              }
            />
          );
        })}
      </div>
    </div>
  );
}
