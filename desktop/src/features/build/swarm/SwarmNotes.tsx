import { useState } from "react";
import { Trash2 } from "lucide-react";
import {
  Button,
  EmptyState,
  IconButton,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  RowItem,
  RowTools,
  Text,
  Textarea,
} from "@misty-ui/desktop";
import {
  removeSwarmNote,
  setSwarmNote,
  swarmNotes,
  type SwarmNote,
} from "@misty/agent-kit/build/swarms";
import { useSavedText, useSwarmAction, useSwarmRead, type SwarmPlace } from "./useSwarms";

const MOST = 2_000;

function NoteRow({
  note,
  busy,
  onWrite,
  onRemove,
}: {
  note: SwarmNote;
  busy: boolean;
  onWrite(text: string, before: string): void;
  onRemove(): void;
}) {
  const text = useSavedText(note.text, (next, before) => {
    if (next.trim()) onWrite(next, before);
    else onRemove();
  });
  return (
    <RowItem multiline as="li">
      {note.by === "owner" ? (
        <Textarea
          variant="quiet"
          aria-label={note.kind === "rule" ? "Rule" : "Note"}
          rows={2}
          maxLength={MOST}
          className="min-w-0 flex-1"
          {...text}
        />
      ) : (
        <div className="grid min-w-0 flex-1 gap-px py-0.5">
          <Text size="control" wrap className="whitespace-pre-wrap">
            {note.text}
          </Text>
          <Text size="caption" tone="muted">
            {`From the coordinator, ${note.name}`}
          </Text>
        </div>
      )}
      <RowTools reveal="hover">
        <IconButton label="Remove" disabled={busy} onClick={onRemove}>
          <Trash2 />
        </IconButton>
      </RowTools>
    </RowItem>
  );
}

function NewNote({
  kind,
  onAdd,
}: {
  kind: SwarmNote["kind"];
  onAdd(text: string): Promise<boolean>;
}) {
  const [text, setText] = useState("");
  return (
    <RowItem multiline as="li">
      <Textarea
        variant="quiet"
        aria-label={kind === "rule" ? "New rule" : "New note"}
        placeholder={kind === "rule" ? "Add a rule" : "Add a note"}
        rows={1}
        maxLength={MOST}
        className="min-w-0 flex-1"
        value={text}
        onChange={(event) => setText(event.target.value)}
      />
      {text.trim() ? (
        <Button
          size="sm"
          variant="secondary"
          onClick={() =>
            void onAdd(text.trim()).then((added) => {
              if (added) setText("");
            })
          }
        >
          Add
        </Button>
      ) : null}
    </RowItem>
  );
}

/** What every chat of the swarm reads: the rules, and the notes the coordinator and the owner keep. */
export function SwarmNotes({ place, live }: { place: SwarmPlace; live: boolean }) {
  const { host, swarm } = place;
  const {
    data: notes,
    error,
    refresh,
  } = useSwarmRead(place, live ? "notes" : null, () => swarmNotes({ swarm }, host));
  const { busy, act } = useSwarmAction(host, refresh);
  if (!notes)
    return (
      <PaneLoading
        label="Reading its notes"
        what="its notes"
        error={error}
        onRetry={() => void refresh()}
      />
    );
  const write = (note: Pick<SwarmNote, "kind" | "text"> & { name?: string }) =>
    setSwarmNote({ swarm, ...note }, host);
  const group = (kind: SwarmNote["kind"], title: string, description: string) => {
    const shown = notes.filter((note) => note.kind === kind);
    return (
      <RowGroupSection
        as="ul"
        title={title}
        count={shown.length || undefined}
        description={description}
      >
        {shown.map((note) => (
          <NoteRow
            key={note.name}
            note={note}
            busy={busy}
            onWrite={(text, before) =>
              void act(() => write({ kind, name: note.name, text }), {
                message: kind === "rule" ? "Rule changed" : "Note changed",
                undo: () => write({ kind, name: note.name, text: before }),
              })
            }
            onRemove={() =>
              void act(() => removeSwarmNote({ swarm, name: note.name }, host), {
                message: kind === "rule" ? "Rule removed" : "Note removed",
                undo: () => write({ kind, name: note.name, text: note.text }),
              })
            }
          />
        ))}
        <NewNote kind={kind} onAdd={(text) => act(() => write({ kind, text }))} />
      </RowGroupSection>
    );
  };
  return (
    <RowGroupStack>
      {group("rule", "Rules", "Every chat of the swarm follows these.")}
      {group("note", "Notes", "What everyone in the swarm should know.")}
      {notes.length ? null : (
        <EmptyState inline title="The coordinator hasn’t written a note yet" />
      )}
    </RowGroupStack>
  );
}
