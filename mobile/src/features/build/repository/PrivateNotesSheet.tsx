import type { PRLineNote } from "@misty-ui/shared/review";
import {
  ActionSheet,
  BottomSheet,
  Button,
  ButtonPair,
  ConfirmSheet,
  IconButton,
  PropertyChip,
  Text,
} from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { Copy, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { phoneWord } from "@/app/shell/thisPhone";
import { dropNotes, notesPrompt, verifyNotes, type ReviewPlace } from "./reviewStore";

/** The notes someone kept for themselves during a review. They are never posted. */
export function PrivateNotesSheet({
  open,
  place,
  notes,
  onClose,
  onDraft,
}: {
  open: boolean;
  place: ReviewPlace;
  notes: readonly PRLineNote[];
  onClose: () => void;
  /** Asks an agent about them, once this sheet has left. */
  onDraft: (prompt: string) => void;
}) {
  const [path, setPath] = useState("");
  const [choosing, setChoosing] = useState(false);
  const [removing, setRemoving] = useState<{ rows: readonly PRLineNote[]; open: boolean }>();
  const [copied, setCopied] = useState(false);
  const { doing, problem, run } = useDoing();
  const paths = [...new Set(notes.map((note) => note.path))];
  const only = paths.includes(path) ? path : "";
  const rows = only ? notes.filter((note) => note.path === only) : notes;
  const copy = () =>
    void run("copy", async () => {
      await Clipboard.setStringAsync(notesPrompt(place, rows));
      setCopied(true);
    });
  const draft = () =>
    void run("draft", async () => {
      const prompt = notesPrompt(place, rows);
      await verifyNotes(place, rows);
      onClose();
      onDraft(prompt);
    });
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title="Private review notes"
      footer={
        <ButtonPair className="px-3 pt-4">
          <Button
            size="lg"
            icon={Copy}
            label={copied ? "Copied" : "Copy notes"}
            disabled={!rows.length || Boolean(doing)}
            onPress={copy}
          />
          <Button
            size="lg"
            variant="primary"
            label="Prepare private draft"
            busy={doing === "draft"}
            disabled={!rows.length}
            onPress={draft}
          />
        </ButtonPair>
      }
    >
      <View className="gap-3 px-3">
        <Text size="meta" tone="muted" className="px-1">
          These notes stay on this {phoneWord} while Misty is open. Copy them or prepare a private
          draft before leaving.
        </Text>
        <View className="flex-row items-center justify-between gap-2">
          <PropertyChip
            label="Include notes from"
            value={only ? only.slice(only.lastIndexOf("/") + 1) : "All files"}
            onPress={() => setChoosing(true)}
          />
          <Button
            variant="quiet"
            label="Clear notes"
            disabled={!rows.length}
            onPress={() => setRemoving({ rows, open: true })}
          />
        </View>
        {rows.map((note) => (
          <View key={note.id} className="flex-row items-start gap-2 px-1">
            <View className="min-w-0 flex-1 gap-0.5">
              <Text weight="medium">{note.path}</Text>
              <Text
                size="meta"
                tone="muted"
              >{`${note.left ? "Original" : "Modified"} ${note.startLine ? `lines ${note.startLine}–${note.line}` : `line ${note.line}`}`}</Text>
              <Text selectable>{note.body}</Text>
            </View>
            <IconButton
              label={`Remove note from ${note.path} line ${note.line}`}
              icon={Trash2}
              onPress={() => setRemoving({ rows: [note], open: true })}
            />
          </View>
        ))}
        {problem ? (
          <Text size="meta" tone="danger" className="px-1">
            {problem}
          </Text>
        ) : null}
      </View>
      <ActionSheet
        open={choosing}
        onClose={() => setChoosing(false)}
        label="Include notes from"
        rows={["", ...paths].map((each) => ({
          label: each || "All files",
          selected: each === only,
          onPress: () => {
            setPath(each);
            setCopied(false);
          },
        }))}
      />
      <ConfirmSheet
        open={Boolean(removing?.open)}
        onClose={() => setRemoving(removing && { ...removing, open: false })}
        title={removing?.rows.length === 1 ? "Remove this note?" : "Clear selected notes?"}
        body="The selected private notes will be removed from this review."
        confirm="Remove"
        danger
        onConfirm={() => {
          if (!removing) return;
          dropNotes(place, removing.rows);
          setCopied(false);
          if (removing.rows.length === notes.length) onClose();
        }}
      />
    </BottomSheet>
  );
}
