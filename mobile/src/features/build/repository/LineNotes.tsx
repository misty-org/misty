import type { DiffRow, PRLineDraft, PRLineNote } from "@misty-ui/shared/review";
import {
  Badge,
  Button,
  ConfirmSheet,
  Field,
  IconButton,
  Markdown,
  Notice,
  Press,
  Text,
} from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { Trash2 } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { phoneWord } from "@/app/shell/thisPhone";
import { Byline } from "./Byline";
import { changeThread, dropNotes, unstage, type Review, type ReviewPlace } from "./reviewStore";

/** Something under a line: a thread, a note of one's own, or a comment that isn't posted yet. */
type Hanging =
  | { kind: "thread"; key: string; notes: PRLineNote[] }
  | { kind: "kept"; key: string; note: PRLineNote }
  | { kind: "staged"; key: string; draft: PRLineDraft };

const lineKey = (left: boolean, line: number) => `${left ? "old" : "new"}${line}`;
const copy = (text: string) => void Clipboard.setStringAsync(text);
const lines = ({ left, line, startLine }: PRLineDraft) =>
  `${left ? "Original" : "Modified"} ${startLine ? `lines ${startLine}–${line}` : `line ${line}`}`;

/** What is written on a file, by the line each hangs from. `rest` is on lines that aren't shown. */
export function hangingNotes(
  rows: readonly DiffRow[],
  path: string,
  { notes = [], kept, staged }: Pick<Review, "notes" | "kept" | "staged">,
) {
  // An unchanged line is one row with a number on both sides, so a comment on the old side goes there too.
  const shown = new Map<string, string>();
  for (const row of rows) {
    if (row.kind === "gap") continue;
    const own = row.kind === "removed" ? lineKey(true, row.old ?? 0) : lineKey(false, row.new ?? 0);
    shown.set(own, own);
    if (row.kind === "context" && row.old) shown.set(lineKey(true, row.old), own);
  }
  const places = new Map<string, Hanging[]>();
  const rest: Hanging[] = [];
  const threads = new Map<string, Hanging & { kind: "thread" }>();
  const put = ({ left, line }: PRLineDraft, item: Hanging) => {
    const key = shown.get(lineKey(left, line));
    if (!key) rest.push(item);
    else places.set(key, [...(places.get(key) ?? []), item]);
  };
  for (const note of notes) {
    if (note.path !== path) continue;
    const id = note.threadId ?? note.id;
    const thread = threads.get(id);
    if (thread) thread.notes.push(note);
    else {
      const made: Hanging & { kind: "thread" } = { kind: "thread", key: id, notes: [note] };
      threads.set(id, made);
      put(note, made);
    }
  }
  for (const note of kept) if (note.path === path) put(note, { kind: "kept", key: note.id, note });
  staged.forEach(
    (draft, index) =>
      draft.path === path && put(draft, { kind: "staged", key: `staged-${index}`, draft }),
  );
  return { places, rest };
}

export function LineNotes({ place, items }: { place: ReviewPlace; items: readonly Hanging[] }) {
  return (
    <View className="gap-2 px-3 py-2">
      {items.map((item) =>
        item.kind === "thread" ? (
          <Thread key={item.key} place={place} notes={item.notes} />
        ) : item.kind === "kept" ? (
          <Own
            key={item.key}
            note={item.note}
            label="Private note"
            onRemove={() => dropNotes(place, [item.note])}
          />
        ) : (
          <Own
            key={item.key}
            note={item.draft}
            label="Not posted yet"
            onRemove={() => unstage(place, [item.draft])}
          />
        ),
      )}
    </View>
  );
}

function Own({
  note,
  label,
  onRemove,
}: {
  note: PRLineDraft;
  label: string;
  onRemove: () => void;
}) {
  const [removing, setRemoving] = useState(false);
  return (
    <View className="gap-1 rounded-xl border-[0.5px] border-charcoal-border-strong bg-charcoal-card py-1 pr-1 pl-3">
      <View className="flex-row items-center gap-2">
        <Badge label={label} tone="amber" className="self-center" />
        <Text size="caption" tone="muted" className="flex-1">
          {lines(note)}
        </Text>
        <IconButton
          label={`Remove note on line ${note.line}`}
          icon={Trash2}
          onPress={() => setRemoving(true)}
        />
      </View>
      <Text selectable size="meta" className="pr-2 pb-2">
        {note.body}
      </Text>
      <ConfirmSheet
        open={removing}
        onClose={() => setRemoving(false)}
        title="Remove this note?"
        body={`It was only on this ${phoneWord}, so it can’t be brought back.`}
        confirm="Remove"
        danger
        onConfirm={onRemove}
      />
    </View>
  );
}

function Thread({ place, notes }: { place: ReviewPlace; notes: readonly PRLineNote[] }) {
  const root = notes[0]!;
  const resolved = Boolean(root.resolved);
  const [open, setOpen] = useState(!resolved);
  const [replying, setReplying] = useState(false);
  const [body, setBody] = useState("");
  const { doing, problem, run } = useDoing();
  // Only a thread that was read there can be answered. One's own new comment becomes one when it is read again.
  const answers = place.pull.open && root.threadCursor !== undefined;
  return (
    <View className="overflow-hidden rounded-xl border-[0.5px] border-charcoal-border-strong bg-charcoal-card">
      <Press
        scrolls
        wash="bg-row-active"
        accessibilityLabel={`${lines(root)}, ${resolved ? "resolved, " : ""}${notes.length === 1 ? "1 comment" : `${notes.length} comments`}`}
        accessibilityState={{ expanded: open }}
        className="min-h-10 flex-row items-center gap-2 px-3 py-1.5"
        onPress={() => setOpen(!open)}
      >
        <Text oneLine size="caption" tone="muted" className="min-w-0 flex-1">
          {open ? lines(root) : `${root.author}: ${root.body.split("\n")[0]}`}
        </Text>
        {resolved ? <Badge label="Resolved" tone="green" className="self-center" /> : null}
      </Press>
      {open ? (
        <View className="gap-3 px-3 pb-3">
          {notes.map((note) => (
            <View key={note.id} className="gap-1">
              <Byline author={note.author} />
              <Markdown text={note.body} onCopy={copy} />
            </View>
          ))}
          {problem ? <Notice tone="error" message={problem} /> : null}
          {answers ? (
            <View className="flex-row justify-end gap-2">
              <Button label="Reply" disabled={Boolean(doing)} onPress={() => setReplying(true)} />
              <Button
                label={resolved ? "Reopen" : "Resolve"}
                busy={Boolean(doing)}
                onPress={() =>
                  void run("settle", async () => {
                    await changeThread(place, root, { kind: resolved ? "reopen" : "resolve" });
                    setOpen(resolved);
                  })
                }
              />
            </View>
          ) : null}
        </View>
      ) : null}
      <ConfirmSheet
        open={replying}
        onClose={() => setReplying(false)}
        title="Reply"
        body={lines(root)}
        confirm="Reply"
        disabled={!body.trim()}
        onConfirm={async () => {
          await changeThread(place, root, { kind: "reply", body: body.trim() });
          setBody("");
        }}
      >
        <Field
          label="Reply"
          multiline
          value={body}
          onChangeText={setBody}
          className="max-h-48 min-h-24"
        />
      </ConfirmSheet>
    </View>
  );
}
