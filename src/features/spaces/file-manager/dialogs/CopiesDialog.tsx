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
  ListRow,
  ListRowSkeleton,
  RowGroupSection,
  RowGroupStack,
  Text,
} from "@misty/ui";
import { sourcesAPI, type Redundancy, type Source } from "@/features/files";
import { countText, formatBytes, messageOf } from "@/features/spaces/file-manager/format";
import { nameOf, parentOf } from "@/features/spaces/file-manager/model";

export function CopiesDialog({ source, onClose }: { source: Source; onClose(): void }) {
  const [found, setFound] = useState<Redundancy | null>(null);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let live = true;
    setFound(null);
    setError("");
    void sourcesAPI.copies(source.id).then(
      (copies) => live && setFound(copies),
      (cause) => live && setError(messageOf(cause, "Copies couldn't be checked.")),
    );
    return () => {
      live = false;
    };
  }, [source.id, attempt]);

  const place = found?.places[0];
  const count = (value: number) => (
    <Text size="meta" tone="muted">
      {countText(value, "file")}
    </Text>
  );

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="lg" layout="scroll" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{`Copies of ${source.name}`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {error ? (
            <ErrorState
              inline
              title="Copies couldn't be checked"
              line={error}
              action={{
                label: "Try again",
                variant: "secondary",
                onClick: () => setAttempt((n) => n + 1),
              }}
            />
          ) : found === null || !place ? (
            <ListRowSkeleton label="Checking copies" lines={2} />
          ) : (
            <RowGroupStack>
              <RowGroupSection title="Files">
                <ListRow label="Kept somewhere else too" trailing={count(place.elsewhere)} />
                <ListRow
                  label="Only here"
                  description={place.alone ? formatBytes(place.aloneBytes) : undefined}
                  trailing={count(place.alone)}
                />
                {place.files > place.checked ? (
                  <ListRow label="Not checked yet" trailing={count(place.files - place.checked)} />
                ) : null}
              </RowGroupSection>
              {found.onlyHere.length ? (
                <RowGroupSection title="Only here">
                  {found.onlyHere.map((copy) => (
                    <ListRow
                      key={copy.path}
                      label={nameOf(copy.path)}
                      description={parentOf(copy.path) || source.name}
                      trailing={
                        <Text size="meta" tone="muted">
                          {formatBytes(copy.size)}
                        </Text>
                      }
                    />
                  ))}
                </RowGroupSection>
              ) : (
                <EmptyState
                  inline
                  title="Nothing is only here"
                  line="Every file checked so far is kept in another place too."
                />
              )}
            </RowGroupStack>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" size="lg" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
