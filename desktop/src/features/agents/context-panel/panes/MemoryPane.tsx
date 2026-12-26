import { ArrowRight, RotateCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  Button,
  EmptyState,
  ErrorState,
  ListRow,
  notify,
  OverflowFadeText,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  Textarea,
  useNow,
} from "@misty/ui";
import { agoText } from "@misty/work/files/file_kinds";
import {
  keptNotePath,
  noteText,
  noteTitle,
  withNoteText,
  type WorkspaceNote,
  type WorkspaceNotes,
} from "@misty/work/memory/workspace_notes";
import { openInFilesPane } from "@/features/agents/context-panel/ChatActivity";
import { engineDisplayName } from "@/features/agents/personal/engine_display_name";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { memoryFilesAPI } from "@/features/memory/memory_api";
import { useWindowSpace } from "@/features/spaces";
import { invoke } from "@/native/invoke";
import { errorText } from "@/shared/lib/format";
import { requestOpenRoute } from "@/shared/lib/open_route";
import type { AgentProfile } from "@/shared/schemas";
import { PaneFolder } from "./PaneFolder";

const fail = (reason: unknown) => notify({ message: errorText(reason), tone: "error" });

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

/** A note seen in two workspaces is worth asking about. Keeping it copies it to the brain. */
function KeepNote({ note }: { note: WorkspaceNote }) {
  const space = useWindowSpace();
  const [kept, setKept] = useState(false);
  if (!space || kept) return null;
  const keep = () => {
    void memoryFilesAPI
      .write({
        space_id: space.id,
        path: keptNotePath(note),
        content: noteText(note.content),
        origin: "you",
      })
      .then((file) => {
        setKept(true);
        notify({
          message: "Kept, only for you",
          action: {
            label: "Undo",
            onSelect: () =>
              void memoryFilesAPI.trash(file.id, file.version).then(() => setKept(false), fail),
          },
        });
      }, fail);
  };
  return (
    <div className="flex items-center gap-2">
      <Text size="meta" tone="muted" wrap className="min-w-0 flex-1">
        Also came up in another workspace. Keep it after this one ends?
      </Text>
      <Button size="sm" variant="secondary" onClick={keep}>
        Keep
      </Button>
    </div>
  );
}

function Reader({ note, onWrite, onDelete }: {
  note: WorkspaceNote;
  onWrite(text: string): void;
  onDelete(): void;
}) {
  const now = useNow();
  const text = noteText(note.content);
  const [draft, setDraft] = useState<string | null>(null);
  const finish = () => {
    if (draft !== null && draft !== text) onWrite(draft);
    setDraft(null);
  };
  return (
    <div className="grid content-start gap-3 p-4">
      <div className="flex items-start gap-3">
        <div className="grid min-w-0 flex-1 gap-0.5">
          <Text as="h2" size="body" weight="medium" tone="bright" wrap>
            {noteTitle(note)}
          </Text>
          <Text as="div" size="meta" tone="muted">
            <OverflowFadeText>{note.path}</OverflowFadeText>
          </Text>
          <Text size="meta" tone="muted">
            {note.saved
              ? note.at
                ? `Saved ${agoText(note.at, now).toLowerCase()}`
                : "Saved by the agent"
              : "Part of the project"}
          </Text>
        </div>
        {note.editable ? (
          <>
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
          </>
        ) : note.saved ? null : (
          <Button size="sm" variant="secondary" onClick={() => openInFilesPane(note.path)}>
            Open in Files
          </Button>
        )}
      </div>
      {note.elsewhere ? <KeepNote key={note.id} note={note} /> : null}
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
    </div>
  );
}

function Notes({ engine, folder }: { engine: string; folder: string }) {
  const { found, problem, load } = useNotes(engine, folder);
  const [openId, setOpenId] = useState("");
  if (problem)
    return (
      <ErrorState
        title="Couldn't read this workspace's notes"
        line={problem}
        action={{ label: "Try again", icon: RotateCw, onClick: () => void load() }}
      />
    );
  if (!found) return <PaneLoading label="Reading this workspace's notes" />;
  const saved = found.notes.filter((note) => note.saved);
  const project = found.notes.filter((note) => !note.saved);
  const open = found.notes.find((note) => note.id === openId) ?? saved[0] ?? project[0];
  const write = (note: WorkspaceNote, content: string, was: string | null) =>
    invoke("engine_workspace_note_write", { engine, folder, id: note.id, content, was }).then(
      load,
      (reason: unknown) => {
        fail(reason);
        void load();
      },
    );
  const remove = (note: WorkspaceNote) => {
    void invoke("engine_workspace_note_delete", { engine, folder, id: note.id }).then(() => {
      setOpenId("");
      notify({
        message: `Deleted ${noteTitle(note)}`,
        action: { label: "Undo", onSelect: () => void write(note, note.content, null) },
      });
      return load();
    }, fail);
  };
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
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <SplitPanes direction="horizontal" autoSaveId="chat-memory" className="min-h-0 min-w-0 flex-1">
        <SplitPane id="notes" order={1} defaultSize={38} minSize={26} className="flex flex-col">
          <div className="min-h-0 flex-1 overflow-y-auto p-2.5">
            <RowGroupStack>
              <RowGroupSection title={`Saved by ${engineDisplayName(engine)}`}>
                {saved.length ? rows(saved) : <EmptyState inline title="Nothing saved yet" />}
              </RowGroupSection>
              {project.length ? (
                <RowGroupSection title="Project instructions">{rows(project)}</RowGroupSection>
              ) : null}
            </RowGroupStack>
          </div>
        </SplitPane>
        <SplitHandle direction="horizontal" label="Resize the list of notes" />
        <SplitPane id="note" order={2} defaultSize={62} minSize={36} className="flex flex-col">
          <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
            {open ? (
              <Reader
                key={open.id}
                note={open}
                onWrite={(text) => void write(open, withNoteText(open.content, text), open.content)}
                onDelete={() => remove(open)}
              />
            ) : (
              <EmptyState title="The agent's notes for this workspace show here" />
            )}
          </div>
        </SplitPane>
      </SplitPanes>
      <div className="flex items-center gap-2 px-3.5 py-2">
        <Text size="meta" tone="muted" wrap className="min-w-0 flex-1">
          Only in this workspace. It ends when the workspace does.
        </Text>
        <Button
          size="sm"
          variant="quiet"
          iconEnd={ArrowRight}
          onClick={() => requestOpenRoute("/memory")}
        >
          Open the brain
        </Button>
      </div>
    </div>
  );
}

/** What the agent wrote down for this workspace, and the project's instructions. */
export default function MemoryPane(props: { conversationId: string; agent: AgentProfile }) {
  return (
    <PaneFolder conversationId={props.conversationId}>
      {(folder) => <Notes engine={props.agent.engine || "misty"} folder={folder} />}
    </PaneFolder>
  );
}
