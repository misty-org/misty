import { useCallback, useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { create } from "zustand";
import { IconButton, Textarea, notify } from "@misty-ui/desktop";
import {
  getBuildThread,
  MOST_NOTE_CHARACTERS,
  updateBuildThread,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";

const SAVE_AFTER_MS = 600;

/** The chat whose note was just asked for, so its field takes the keys. */
const useNoteAsked = create<{ id: string | null }>(() => ({ id: null }));

/** Shows a chat's note for writing. The chat has to be open, or be opened with it. */
export function writeChatNote(scope: string, thread: BuildThread): void {
  if (getBuildThread(scope, thread.id)?.note === undefined)
    updateBuildThread(scope, thread.id, { note: "" }, false);
  useNoteAsked.setState({ id: thread.id });
}

/** What the owner wrote down about a chat, over its messages. It is edited where it stands and saves itself. */
export function ChatNote({ scope, thread }: { scope: string; thread: BuildThread }) {
  if (thread.note === undefined) return null;
  return <NoteField key={thread.id} scope={scope} threadId={thread.id} note={thread.note} />;
}

function NoteField({ scope, threadId, note }: { scope: string; threadId: string; note: string }) {
  const [text, setText] = useState(note);
  const field = useRef<HTMLTextAreaElement>(null);
  /** What isn't saved yet. */
  const unsaved = useRef<string | null>(null);
  const asked = useNoteAsked((state) => state.id === threadId);

  const save = useCallback(() => {
    if (unsaved.current === null) return;
    const next = unsaved.current;
    unsaved.current = null;
    updateBuildThread(scope, threadId, { note: next });
  }, [scope, threadId]);

  useEffect(() => {
    if (!asked) return;
    field.current?.focus();
    useNoteAsked.setState({ id: null });
  }, [asked]);

  // Another window or device changed it, and nothing here waits to be saved.
  useEffect(() => {
    if (unsaved.current === null) setText(note);
  }, [note]);

  useEffect(() => {
    if (unsaved.current === null) return;
    const timer = setTimeout(save, SAVE_AFTER_MS);
    return () => clearTimeout(timer);
  }, [save, text]);

  useEffect(() => {
    window.addEventListener("pagehide", save);
    return () => {
      window.removeEventListener("pagehide", save);
      save();
    };
  }, [save]);

  const remove = () => {
    const before = text;
    unsaved.current = null;
    updateBuildThread(scope, threadId, { note: undefined });
    if (before.trim())
      notify({
        message: "Note removed.",
        action: {
          label: "Undo",
          onSelect: () => updateBuildThread(scope, threadId, { note: before }),
        },
      });
  };

  return (
    <div className="flex items-start gap-1">
      <Textarea
        ref={field}
        variant="quiet"
        aria-label="Note on this chat"
        placeholder="Write a note"
        maxLength={MOST_NOTE_CHARACTERS}
        value={text}
        onChange={(event) => {
          unsaved.current = event.target.value;
          setText(event.target.value);
        }}
        onBlur={() => {
          save();
          // One nobody wrote anything in goes away again.
          if (!text.trim()) updateBuildThread(scope, threadId, { note: undefined }, false);
        }}
      />
      <IconButton label="Remove note" onClick={remove}>
        <X />
      </IconButton>
    </div>
  );
}
