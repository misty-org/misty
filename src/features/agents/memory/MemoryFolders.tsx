import { useCallback, useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  ListRow,
  RowGroupSection,
  RowGroupStack,
  SkeletonList,
  Textarea,
} from "@misty/ui";
import {
  foldersOf,
  spaceMemoryAPI,
  type SpaceMemoryFile,
  type SpaceMemoryPlace,
} from "./space_memory_api";

const message = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

function titleOf(file: SpaceMemoryFile) {
  if (file.name === "MEMORY.md") return "Index";
  const heading = file.content.match(/^#\s+(.+)$/m)?.[1]?.trim();
  return heading || file.name.replace(/\.md$/, "").replace(/-/g, " ");
}

function MemoryFileDialog({
  place,
  file,
  onSaved,
  onClose,
}: {
  place: SpaceMemoryPlace;
  file: SpaceMemoryFile;
  onSaved(file: SpaceMemoryFile): void;
  onClose(): void;
}) {
  const [text, setText] = useState(file.content);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const save = async () => {
    setBusy(true);
    setError("");
    try {
      onSaved(await spaceMemoryAPI.save(place, file, text));
      onClose();
    } catch (reason) {
      const text = message(reason);
      setError(
        /conflict|409/i.test(text)
          ? "Someone changed this at the same time. Close it and open it again to see their change."
          : text,
      );
    } finally {
      setBusy(false);
    }
  };
  return (
    <DialogContent size="lg">
      <DialogHeader>
        <DialogTitle>{titleOf(file)}</DialogTitle>
      </DialogHeader>
      <DialogBody className="grid gap-2">
        <Textarea
          aria-label={titleOf(file)}
          className="min-h-64 resize-y"
          rows={16}
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
        <FieldError message={error} />
      </DialogBody>
      <DialogFooter>
        <Button variant="quiet" onClick={onClose}>
          Cancel
        </Button>
        <Button
          variant="primary"
          disabled={busy || text === file.content || !text.trim()}
          onClick={() => void save()}
        >
          Save
        </Button>
      </DialogFooter>
    </DialogContent>
  );
}

export function MemoryFolders({ place }: { place: SpaceMemoryPlace }) {
  const [files, setFiles] = useState<SpaceMemoryFile[] | null>(null);
  const [error, setError] = useState("");
  const [opened, setOpened] = useState<SpaceMemoryFile>();
  const { spaceId, agentId, conversationId } = place;
  const load = useCallback(() => {
    setError("");
    void spaceMemoryAPI
      .list({ spaceId, agentId, conversationId })
      .then(setFiles)
      .catch((reason) => {
        setFiles([]);
        setError(message(reason));
      });
  }, [spaceId, agentId, conversationId]);
  useEffect(load, [load]);
  if (files === null) return <SkeletonList label="Memory folders" rows={3} lines={2} />;
  const folders = foldersOf(files);
  if (!folders.length && !error) return null;
  return (
    <>
      <RowGroupStack>
        {folders.map((folder) => (
          <RowGroupSection
            key={folder.person}
            title={`${folder.name}'s folder`}
            count={folder.files.length}
          >
            {folder.files.map((file) => (
              <ListRow
                key={`${file.person}/${file.name}`}
                label={titleOf(file)}
                description={file.name}
                onOpen={() => setOpened(file)}
              />
            ))}
          </RowGroupSection>
        ))}
      </RowGroupStack>
      <FieldError message={error} />
      <Dialog open={Boolean(opened)} onOpenChange={(open) => !open && setOpened(undefined)}>
        {opened ? (
          <MemoryFileDialog
            key={`${opened.person}/${opened.name}/${opened.version}`}
            place={place}
            file={opened}
            onSaved={(saved) =>
              setFiles((current) =>
                (current ?? []).map((each) =>
                  each.person === saved.person && each.name === saved.name
                    ? { ...each, ...saved }
                    : each,
                ),
              )
            }
            onClose={() => setOpened(undefined)}
          />
        ) : null}
      </Dialog>
    </>
  );
}
