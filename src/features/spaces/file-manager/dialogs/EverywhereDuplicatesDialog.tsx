import { useEffect, useState } from "react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  ListRow,
  ListRowSkeleton,
  RowGroupSection,
  RowGroupStack,
} from "@misty/ui";
import { sourcesAPI, type DuplicateSet, type Source, type SourceCopy } from "@/features/files";
import { countText, formatBytes, messageOf } from "@/features/spaces/file-manager/format";
import { nameOf, parentOf } from "@/features/spaces/file-manager/model";

const keyOf = (copy: SourceCopy) => `${copy.source}:${copy.path}`;

export function EverywhereDuplicatesDialog({
  sources,
  onClose,
}: {
  sources: Source[];
  onClose(): void;
}) {
  const [sets, setSets] = useState<DuplicateSet[] | null>(null);
  const [error, setError] = useState("");
  const [picked, setPicked] = useState<SourceCopy[]>([]);
  const [busy, setBusy] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const byId = new Map(sources.map((source) => [source.id, source]));

  useEffect(() => {
    let live = true;
    setSets(null);
    setError("");
    void sourcesAPI.duplicates().then(
      (found) => live && setSets(found),
      (cause) => live && setError(messageOf(cause, "Duplicates couldn't be found.")),
    );
    return () => {
      live = false;
    };
  }, [attempt]);

  const trashable = (copy: SourceCopy) => {
    const source = byId.get(copy.source);
    return source?.origin.type === "local" || source?.origin.type === "cloud";
  };
  const isPicked = (copy: SourceCopy) => picked.some((other) => keyOf(other) === keyOf(copy));
  const toggle = (copy: SourceCopy, on: boolean) =>
    setPicked((now) => (on ? [...now, copy] : now.filter((other) => keyOf(other) !== keyOf(copy))));

  const trash = async () => {
    if (!sets) return;
    setBusy(true);
    try {
      const failed: string[] = [];
      for (const set of sets) {
        const removing = set.copies.filter(isPicked);
        if (!removing.length) continue;
        const keep = set.copies.find((copy) => !isPicked(copy));
        if (!keep) {
          failed.push(`Every copy of ${nameOf(set.copies[0].path)} was picked, so one is kept.`);
          continue;
        }
        const refused = await sourcesAPI.trashDuplicates(
          { source: keep.source, path: keep.path },
          removing.map((copy) => ({ source: copy.source, path: copy.path })),
        );
        failed.push(...refused.map((failure) => failure.error));
      }
      if (failed.length) setError(failed[0]);
      else onClose();
    } catch (cause) {
      setError(messageOf(cause, "Those couldn't be moved to the Trash."));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
      <DialogContent size="lg" layout="scroll" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>Duplicates everywhere</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {error ? (
            <ErrorState
              inline
              title="Duplicates couldn't be found"
              line={error}
              action={{
                label: "Try again",
                variant: "secondary",
                onClick: () => setAttempt((n) => n + 1),
              }}
            />
          ) : sets === null ? (
            <ListRowSkeleton label="Finding duplicates" lines={2} />
          ) : sets.length === 0 ? (
            <EmptyState
              inline
              title="No duplicates"
              line="No file is kept twice across your places."
            />
          ) : (
            <RowGroupStack>
              {sets.map((set) => (
                <RowGroupSection
                  key={set.contentId}
                  title={`${countText(set.copies.length, "copy", "copies")} of ${formatBytes(set.size)} each`}
                >
                  {set.copies.map((copy) => (
                    <ListRow
                      key={keyOf(copy)}
                      label={nameOf(copy.path)}
                      description={
                        parentOf(copy.path)
                          ? `${copy.sourceName}, ${parentOf(copy.path)}`
                          : copy.sourceName
                      }
                      trailing={
                        trashable(copy) ? (
                          <Checkbox
                            aria-label={`Move ${nameOf(copy.path)} to the Trash`}
                            checked={isPicked(copy)}
                            onCheckedChange={(checked) => toggle(copy, checked === true)}
                          />
                        ) : undefined
                      }
                    />
                  ))}
                </RowGroupSection>
              ))}
            </RowGroupStack>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" size="lg" disabled={busy} onClick={onClose}>
            Close
          </Button>
          <Button
            variant="primary"
            size="lg"
            disabled={busy || picked.length === 0}
            onClick={() => void trash()}
          >
            {picked.length ? `Move ${countText(picked.length)} to Trash` : "Move to Trash"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
