import { RotateCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  AgentLogo,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  ListRow,
  notify,
  OverflowFadeText,
  PaneLoading,
  SectionHeading,
  Separator,
  Surface,
  Text,
  Textarea,
  useConfirmDelete,
  useNow,
} from "@misty-ui/desktop";
import { agoText } from "@misty/core/files/fileKinds";
import {
  noteFile,
  noteIndex,
  noteText,
  noteTitle,
  savedNotes,
  withNoteText,
  withoutNote,
  type WorkspaceNote,
  type WorkspaceNotes,
} from "@misty/agent-kit/memory/workspaceNotes";
import { engineDisplayName } from "@features/agents/personal/engineDisplayName";
import { MistyMarkdown } from "@features/agents/runs/markdown/MistyMarkdown";
import { useChatFolder } from "@features/agents/shared-folders/chatFolder";
import { invoke } from "@api/native/invoke";
import { errorText } from "@shared/lib/format";
import type { AgentProfile } from "@shared/schemas";
import { openInFilesPane } from "./ChatActivity";

const fail = (reason: unknown) => notify({ message: errorText(reason), tone: "error" });

/** The note being written, while the cursor is in it. */
const writing = () =>
  document.activeElement instanceof HTMLTextAreaElement ? document.activeElement : undefined;

/** Claude Code keeps its notes itself. Misty gives every other agent a folder for them. */
const whose = (engine: string, name: string) =>
  engine === "claude"
    ? `Shared with ${name} in your terminal and IDE for this folder or repository.`
    : `What ${name} saved in Misty for this folder or repository.`;

function useNotes(engine: string, folder: string) {
  const [found, setFound] = useState<WorkspaceNotes>();
  const [problem, setProblem] = useState("");
  const load = useCallback(() => {
    setProblem("");
    return invoke<WorkspaceNotes>("engine_workspace_notes", { engine, folder }).then(
      setFound,
      (reason: unknown) => setProblem(errorText(reason)),
    );
  }, [engine, folder]);
  useEffect(() => {
    void load();
    // The agent may have written a note while the window was behind another.
    const look = () => void load();
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, [load]);
  return { found, problem, load };
}

function Reader({
  note,
  onWrite,
  onDelete,
  onShowFile,
}: {
  note: WorkspaceNote;
  onWrite(text: string): void;
  onDelete(): void;
  onShowFile?(): void;
}) {
  const now = useNow();
  const text = noteText(note.content);
  const [draft, setDraft] = useState<string | null>(null);
  const finish = () => {
    if (draft !== null && draft !== text) onWrite(draft);
    setDraft(null);
  };
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-3">
      <div className="grid gap-1">
        <Text as="h3" size="body" weight="semibold" tone="bright" wrap>
          {noteTitle(note)}
        </Text>
        <Text as="div" size="meta" tone="muted">
          <OverflowFadeText full>{note.path}</OverflowFadeText>
        </Text>
        {note.saved && note.at ? (
          <Text size="meta" tone="muted">{`Saved ${agoText(note.at, now).toLowerCase()}`}</Text>
        ) : null}
      </div>
      {note.editable ? (
        <div className="flex items-center gap-2">
          <Button
            size="sm"
            variant="secondary"
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => (draft === null ? setDraft(text) : finish())}
          >
            {draft === null ? "Edit" : "Done"}
          </Button>
          <Button size="sm" variant="secondary" onClick={onDelete}>
            Delete
          </Button>
        </div>
      ) : onShowFile ? (
        <div className="flex items-center gap-2">
          <Button size="sm" variant="secondary" onClick={onShowFile}>
            Open in Files
          </Button>
        </div>
      ) : null}
      <Surface tone="page" radius="xl" className="min-h-0 flex-1 overflow-y-auto p-3.5">
        {draft === null ? (
          <MistyMarkdown size="control">{text}</MistyMarkdown>
        ) : (
          <Textarea
            variant="quiet"
            autoFocus
            aria-label={noteTitle(note)}
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape" && !event.nativeEvent.isComposing) setDraft(null);
            }}
            onBlur={finish}
          />
        )}
      </Surface>
    </div>
  );
}

function Notes({
  engine,
  name,
  folder,
  onClose,
}: {
  engine: string;
  name: string;
  folder: string;
  onClose(): void;
}) {
  const { found, problem, load } = useNotes(engine, folder);
  const [openId, setOpenId] = useState("");
  const { confirm, dialog } = useConfirmDelete();
  if (problem)
    return (
      <ErrorState
        title="Couldn't read the memories"
        line={problem}
        action={{ label: "Try again", icon: RotateCw, onClick: () => void load() }}
      />
    );
  if (!found) return <PaneLoading label="Reading the memories" />;
  const saved = savedNotes(found.notes);
  const project = found.notes.filter((note) => !note.saved);
  const open = found.notes.find((note) => note.id === openId) ?? saved[0] ?? project[0];
  const write = (note: WorkspaceNote, content: string) =>
    invoke("engine_workspace_note_write", {
      engine,
      folder,
      id: note.id,
      content,
      was: note.content,
    });
  const remove = (note: WorkspaceNote) =>
    void confirm({
      title: "Delete this memory?",
      what:
        engine === "claude"
          ? `${name} forgets it here and in your terminal. This can't be undone.`
          : `${name} forgets it. This can't be undone.`,
      onConfirm: async () => {
        await invoke("engine_workspace_note_delete", { engine, folder, id: note.id });
        const index = noteIndex(found.notes);
        if (index && index !== note) {
          const kept = withoutNote(index.content, noteFile(note));
          // The agent may be writing its index right now. It drops a line that leads nowhere.
          if (kept !== index.content) await write(index, kept).catch(() => undefined);
        }
        setOpenId("");
        await load();
      },
    });
  const rows = (notes: WorkspaceNote[]) =>
    notes.map((note) => (
      <ListRow
        key={note.id}
        label={noteTitle(note)}
        selected={note.id === open?.id}
        onOpen={() => setOpenId(note.id)}
      />
    ));
  return (
    <div className="flex min-h-0 min-w-0 flex-1 gap-4">
      <div className="flex min-h-0 w-1/3 shrink-0 flex-col gap-4 overflow-y-auto">
        <section className="grid gap-1">
          <SectionHeading
            kind="label"
            as="h3"
            mark={<AgentLogo agent={engine} />}
            title={`Saved by ${name}`}
          />
          {saved.length ? rows(saved) : <EmptyState inline title="Nothing saved yet" />}
        </section>
        {project.length ? (
          <section className="grid gap-1">
            <SectionHeading kind="label" as="h3" title="Project instructions" />
            {rows(project)}
          </section>
        ) : null}
      </div>
      <Separator orientation="vertical" className="self-stretch" />
      {open ? (
        <Reader
          key={open.id}
          note={open}
          onWrite={(text) =>
            void write(open, withNoteText(open.content, text)).catch(fail).then(load)
          }
          onDelete={() => remove(open)}
          onShowFile={
            open.saved
              ? undefined
              : () => {
                  onClose();
                  openInFilesPane(open.id.replace(/^file:/, ""));
                }
          }
        />
      ) : (
        <EmptyState title="What the agent saves shows here" />
      )}
      {dialog}
    </div>
  );
}

/** What the chat's agent wrote down for its folder, as its own program keeps it, and the project's instructions. */
export function MemoryDialog({
  conversationId,
  agent,
  onClose,
}: {
  conversationId: string;
  agent: AgentProfile;
  onClose(): void;
}) {
  const engine = agent.engine || "misty";
  const name = engine === "misty" ? "Misty" : engineDisplayName(engine);
  const { folder, loaded, failed, retry } = useChatFolder(conversationId);
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent
        size="xl"
        // Leaving the note saves it, which has to happen before the window goes.
        onPointerDownOutside={() => writing()?.blur()}
        onEscapeKeyDown={(event) => {
          if (writing()) event.preventDefault();
        }}
      >
        <DialogHeader>
          <DialogTitle>Memory</DialogTitle>
          <DialogDescription>{whose(engine, name)}</DialogDescription>
        </DialogHeader>
        <DialogBody className="flex h-[min(34rem,60dvh)] flex-col">
          {failed ? (
            <ErrorState
              title="Couldn't read the chat's folder"
              line="Something went wrong on this device. Try again in a moment."
              action={{ label: "Try again", icon: RotateCw, onClick: retry }}
            />
          ) : !loaded ? (
            <PaneLoading label="Loading the chat's folder" />
          ) : folder ? (
            <Notes engine={engine} name={name} folder={folder} onClose={onClose} />
          ) : (
            <EmptyState title="Memories show here once the chat has started" />
          )}
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
