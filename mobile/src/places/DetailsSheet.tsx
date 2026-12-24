import { BottomSheet, Button, GroupRow, RowGroup } from "@misty/ui-native";
import { mapLink, mediaFacts, type MediaFacts } from "@misty/work/files/media_facts";
import { useEffect, useState } from "react";
import { Linking, View } from "react-native";
import { bytesText, countText, dateText, folderAbove, kindWord } from "./file_words";
import { tagsOf, useKept } from "./kept_items";
import { isFar, type OpenPlace, type PhoneFile } from "./source";
import { canSum, checksum, folderFacts } from "./tools/facts";
import { asProblem } from "./use_folder";

type Told = { path: string; text?: string; problem?: string };

/** Asks for one fact, and keeps the answer with the file it is about. `ask` goes on until it is called again or the sheet is gone. */
function useFact(path: string) {
  const [told, setTold] = useState<Told>();
  const [asking, setAsking] = useState<{ path: string; turn: AbortController }>();
  useEffect(() => () => asking?.turn.abort(), [asking]);
  const ask = (work: (signal: AbortSignal) => Promise<string>) => {
    const turn = new AbortController();
    setAsking({ path, turn });
    setTold(undefined);
    work(turn.signal)
      .then((text) => ({ path, text }), (error: unknown) => ({ path, problem: asProblem(error).message }))
      .then((next) => !turn.signal.aborted && (setTold(next), setAsking(undefined)));
  };
  const now = told?.path === path ? told : undefined;
  return { text: now?.text, problem: now?.problem, busy: asking?.path === path, ask };
}

/** What is known about a file or a folder. */
export function DetailsSheet({ open, onClose, at: { place, source }, file }: { open: boolean; onClose: () => void; at: OpenPlace; file: PhoneFile }) {
  const [media, setMedia] = useState<{ path: string; facts: MediaFacts | null }>();
  const [held, setHeld] = useState<{ path: string; text: string }>();
  const size = useFact(`${file.path}\n${file.modifiedAt}`);
  const sum = useFact(`${file.path}\n${file.modifiedAt}`);
  const given = useKept((state) => state.tagged);
  const { facts } = source;
  // A storage is asked for every folder in it, so there the person says when.
  const counts = file.folder && place.kind !== "photos" && !source.far;
  useEffect(() => {
    if (!open || !counts) return;
    const turn = new AbortController();
    folderFacts(source, file, turn.signal)
      .then(({ bytes, items }) => `${bytesText(bytes)}, ${countText(items)}`)
      .catch(() => "Not known")
      .then((text) => !turn.signal.aborted && setHeld({ path: file.path, text }));
    return () => turn.abort();
  }, [counts, file, open, source]);
  useEffect(() => {
    if (!open || !facts || file.folder) return;
    let wanted = true;
    // A file that can't be read simply has nothing more to say.
    facts(file).then((said) => wanted && setMedia({ path: file.path, facts: said }), () => undefined);
    return () => {
      wanted = false;
    };
  }, [facts, file, open]);
  const counted = held?.path === file.path ? held.text : undefined;
  const more = media?.path === file.path ? mediaFacts(media.facts, false, dateText) : [];
  const tags = [...(file.tags ?? []), ...tagsOf({ tagged: given }, place.id, file.path)];
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title={file.name}
      footer={<Button size="lg" variant="secondary" label="Close" onPress={onClose} className="mx-3 mt-3" />}
    >
      <View className="gap-3">
        <RowGroup>
          <GroupRow label="Kind" value={kindWord(file)} />
          {counts ? <GroupRow label="Size" value={counted} busy={counted === undefined} /> : null}
          {file.folder && source.far ? (
            <GroupRow
              label="Size"
              value={size.text ?? (size.busy ? undefined : "Count it")}
              line={size.problem}
              busy={size.busy}
              acts
              onPress={size.busy || size.text ? undefined : () => size.ask((signal) => folderFacts(source, file, signal).then(({ bytes, items }) => `${bytesText(bytes)}, ${countText(items)}`))}
            />
          ) : null}
          {/* Photos doesn't say how large a picture is. */}
          {file.folder || place.kind === "photos" ? null : <GroupRow label="Size" value={bytesText(file.size)} />}
          <GroupRow label={place.kind === "photos" ? "Date" : "Last changed"} value={dateText(file.modifiedAt)} />
          <GroupRow label="In" value={place.name} line={isFar(place) ? folderAbove(file.path) || undefined : undefined} />
          {tags.length ? <GroupRow label="Tags" value={tags.map((tag) => tag.name).join(", ")} /> : null}
          {file.readOnly ? <GroupRow label="Changes" value="It can only be read here" /> : null}
        </RowGroup>
        {more.length ? (
          <RowGroup>
            {more.map(({ label, value, place: where }) => (
              <GroupRow key={label} label={label} value={value} onPress={where ? () => void Linking.openURL(mapLink(where)) : undefined} />
            ))}
          </RowGroup>
        ) : null}
        {canSum(source, file) && place.kind !== "photos" ? (
          <RowGroup note={sum.text ? "SHA-256. Two files with the same one have the same contents." : undefined}>
            <GroupRow
              label="Checksum"
              line={sum.problem ?? sum.text}
              value={sum.text || sum.busy ? undefined : "Work it out"}
              busy={sum.busy}
              acts
              onPress={sum.busy || sum.text ? undefined : () => sum.ask((signal) => checksum(source, file, signal))}
            />
          </RowGroup>
        ) : null}
      </View>
    </BottomSheet>
  );
}
