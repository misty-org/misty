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
  FieldError,
  ListRow,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
} from "@misty-ui/desktop";
import {
  sourcesAPI,
  type DuplicateSet,
  type Source,
  type SourceCopy,
} from "@/features/file-access";
import { countText, formatBytes, messageOf } from "@/features/file-manager/format";
import { nameOf, parentOf } from "@/features/file-manager/model";
import { trashWords } from "@/features/file-manager/trashWords";
import { useTrashNotice } from "./UseTrashNotice";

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
  const [refusal, setRefusal] = useState("");
  const [picked, setPicked] = useState<SourceCopy[]>([]);
  const [busy, setBusy] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const byId = new Map(sources.map((source) => [source.id, source]));
  const { ready, notice } = useTrashNotice();

  useEffect(() => {
    let live = true;
    setSets(null);
    setError("");
    setRefusal("");
    setPicked([]);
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

  const wordsFor = (copies: SourceCopy[]) =>
    trashWords(copies.map((copy) => byId.get(copy.source)));
  const words = wordsFor(
    picked.length ? picked : (sets ?? []).flatMap((set) => set.copies.filter(trashable)),
  );

  const trash = async () => {
    if (!sets) return;
    const local = picked.some((copy) => byId.get(copy.source)?.origin.type === "local");
    if (local && !(await ready())) return;
    setBusy(true);
    setRefusal("");
    try {
      const failed: string[] = [];
      let stopped = false;
      let gone = false;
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
        stopped = refused.cancelled;
        if (stopped) break;
        failed.push(...refused.failed.map((failure) => failure.error));
        gone = true;
      }
      if (failed.length) setRefusal(failed[0]);
      else if (!stopped) onClose();
      else if (gone) setAttempt((n) => n + 1);
    } catch (cause) {
      setRefusal(messageOf(cause, `Those couldn't ${words.verb}.`));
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
            <PaneLoading label="Finding duplicates" inline />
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
                            aria-label={wordsFor([copy]).named(nameOf(copy.path))}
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
        {refusal ? <FieldError message={refusal} /> : null}
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Close
          </Button>
          <Button
            variant={words.forGood ? "danger" : "primary"}
            disabled={busy || picked.length === 0}
            onClick={() => void trash()}
          >
            {picked.length ? words.counted(picked.length) : words.label}
          </Button>
        </DialogFooter>
        {notice}
      </DialogContent>
    </Dialog>
  );
}
