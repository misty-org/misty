import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  Field,
  Input,
  ListRow,
  ListRowSkeleton,
  MenuItem,
  OptionSelect,
  RowGroupSection,
  RowGroupStack,
} from "@misty/ui";
import { sourcesAPI, type Source, type SyncRule } from "@/features/files";
import { countText, messageOf } from "@/features/spaces/file-manager/format";

function lineOf(rule: SyncRule) {
  if (rule.lastError) return rule.lastError;
  if (rule.lastRun === null) return "Copying for the first time";
  return rule.lastCopied
    ? `Last brought ${countText(rule.lastCopied, "file")} up to date`
    : "Up to date";
}

export function KeepCopyDialog({
  source,
  sources,
  onClose,
}: {
  source: Source;
  sources: Source[];
  onClose(): void;
}) {
  const targets = sources.filter(
    (other) => other.id !== source.id && other.origin.type !== "computer",
  );
  const [rules, setRules] = useState<SyncRule[] | null>(null);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [into, setInto] = useState(targets[0]?.id ?? "");
  const [folder, setFolder] = useState(source.name);
  const [adding, setAdding] = useState(false);
  const [formError, setFormError] = useState("");

  useEffect(() => {
    let live = true;
    setRules(null);
    setError("");
    void sourcesAPI.syncRules().then(
      (all) => live && setRules(all.filter((rule) => rule.fromSource === source.id)),
      (cause) => live && setError(messageOf(cause, "Copies couldn't be listed.")),
    );
    return () => {
      live = false;
    };
  }, [source.id, attempt]);

  const nameOfPlace = (id: string) => sources.find((other) => other.id === id)?.name ?? "";
  const add = async () => {
    setAdding(true);
    setFormError("");
    try {
      await sourcesAPI.syncAdd(source.id, "", into, folder.trim());
      setAttempt((n) => n + 1);
    } catch (cause) {
      setFormError(messageOf(cause, "That copy couldn't be set up."));
    } finally {
      setAdding(false);
    }
  };
  const act = (work: Promise<unknown>) =>
    void work.then(
      () => setAttempt((n) => n + 1),
      (cause: unknown) => setError(messageOf(cause, "That couldn't be done.")),
    );

  return (
    <Dialog open onOpenChange={(open) => !open && !adding && onClose()}>
      <DialogContent size="lg" layout="scroll" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{`Keep a copy of ${source.name}`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {error ? (
            <ErrorState
              inline
              title="Copies couldn't be listed"
              line={error}
              action={{
                label: "Try again",
                variant: "secondary",
                onClick: () => setAttempt((n) => n + 1),
              }}
            />
          ) : rules === null ? (
            <ListRowSkeleton label="Listing copies" lines={2} />
          ) : (
            <RowGroupStack>
              {rules.length ? (
                <RowGroupSection title="Kept in">
                  {rules.map((rule) => (
                    <ListRow
                      key={rule.id}
                      label={
                        rule.toPath
                          ? `${nameOfPlace(rule.toSource)}, ${rule.toPath}`
                          : nameOfPlace(rule.toSource)
                      }
                      description={lineOf(rule)}
                      menu={
                        <>
                          <MenuItem
                            label="Copy now"
                            onSelect={() => act(sourcesAPI.syncRun(rule.id))}
                          />
                          <MenuItem
                            label="Stop keeping a copy"
                            onSelect={() => act(sourcesAPI.syncRemove(rule.id))}
                          />
                        </>
                      }
                    />
                  ))}
                </RowGroupSection>
              ) : null}
              {targets.length ? (
                <div className="grid gap-4">
                  <Field label="Into">
                    <OptionSelect
                      value={into}
                      options={targets.map((target) => ({ value: target.id, label: target.name }))}
                      onValueChange={setInto}
                    />
                  </Field>
                  <Field label="Folder there" error={formError || undefined}>
                    <Input value={folder} onChange={(event) => setFolder(event.target.value)} />
                  </Field>
                </div>
              ) : (
                <EmptyState
                  inline
                  title="Nowhere to keep a copy yet"
                  line="Add another folder or cloud storage in Files first."
                />
              )}
            </RowGroupStack>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" size="lg" disabled={adding} onClick={onClose}>
            Close
          </Button>
          <Button
            variant="primary"
            size="lg"
            disabled={adding || !into || !targets.length}
            onClick={() => void add()}
          >
            Keep a copy
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
