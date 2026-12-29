import { useCallback, useEffect, useState } from "react";
import { RotateCcw, Trash2 } from "lucide-react";
import {
  Button,
  EmptyState,
  ErrorState,
  ListRow,
  MenuItem,
  PaneLoading,
  RowActions,
} from "@misty/ui";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { onArtifactChange } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { useLibrary } from "./LibraryProvider";
import { kindName, titleOf } from "./library_shelf";

const keptFor = 30 * 86_400_000;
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
  if (!items.length) return <EmptyState title="Trash is empty" />;
  return (
    <div className="misty-scrollbar h-full overflow-y-auto px-(--ui-page-inset) py-3">
      {items.map((item) => {
        const book = shelf.bookOf(item);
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
  );
}
