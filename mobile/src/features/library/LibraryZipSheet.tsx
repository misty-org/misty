import {
  afterSheet,
  BottomSheet,
  Button,
  FileKindMark,
  OptionRow,
  SearchField,
  Text,
} from "@misty-ui/mobile";
import { artifactTypeLabel, libraryMatches } from "@misty/core/files/libraryList";
import { libraryExportLimit, zipEntryName, zipFile } from "@misty/core/files/zipFile";
import { File, Paths } from "expo-file-system";
import * as Sharing from "expo-sharing";
import { useRef, useState } from "react";
import { View } from "react-native";
import { reasonOf } from "@/state/reason";
import { latest } from "@/state/libraryStore";
import type { LibraryFile } from "@/state/libraryTypes";
import { bytesOf } from "@/state/spaceFiles";
import { contentsOf } from "./contents";
import { kindOf, sizeText } from "./kinds";

/** Picks files of the Library and hands them on as one ZIP. */
export function LibraryZipSheet({
  files,
  open,
  onClose,
}: {
  files: LibraryFile[];
  open: boolean;
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const [done, setDone] = useState<number>();
  const [problem, setProblem] = useState<string>();
  /** The packing that is wanted. Closing the sheet leaves it behind. */
  const wanted = useRef(0);
  const needle = query.trim().toLocaleLowerCase();
  const shown = files.filter((file) =>
    libraryMatches({ name: file.name, mime: file.mime ?? "" }, needle),
  );
  const chosen = files.filter((file) => picked.has(file.id));
  const total = chosen.reduce((sum, file) => sum + latest(file).size, 0);
  const blocked = chosen.length > libraryExportLimit.count || total > libraryExportLimit.bytes;
  const busy = done !== undefined;
  const all = shown.length > 0 && shown.every((file) => picked.has(file.id));

  const close = () => {
    wanted.current += 1;
    setDone(undefined);
    setProblem(undefined);
    setPicked(new Set());
    setQuery("");
    onClose();
  };
  const pick = (next: ReadonlySet<string>) => {
    setProblem(undefined);
    setPicked(next);
  };
  const toggle = (id: string) => {
    const next = new Set(picked);
    if (!next.delete(id)) next.add(id);
    pick(next);
  };
  const download = async () => {
    const mine = ++wanted.current;
    setProblem(undefined);
    setDone(0);
    try {
      const names = new Set<string>();
      const entries: { name: string; bytes: Uint8Array }[] = [];
      for (const file of chosen) {
        const bytes = await bytesOf(await contentsOf(file, latest(file)));
        if (wanted.current !== mine) return;
        entries.push({ name: zipEntryName(file.name, names), bytes });
        setDone(entries.length);
      }
      const zip = new File(Paths.cache, "Misty Library.zip");
      if (zip.exists) zip.delete();
      await zip.write(zipFile(entries));
      if (wanted.current !== mine) return;
      close();
      afterSheet(() => Sharing.shareAsync(zip.uri, { mimeType: "application/zip" }));
    } catch (reason) {
      if (wanted.current !== mine) return;
      setProblem(reasonOf(reason));
      setDone(undefined);
    }
  };
  return (
    <BottomSheet
      full
      open={open}
      onClose={close}
      title="Download files as ZIP"
      footer={
        <View className="gap-2 px-3 pt-3">
          {problem || blocked ? (
            <Text size="meta" tone="danger" className="px-1">
              {problem ?? "Choose fewer files or a smaller total size."}
            </Text>
          ) : null}
          <View className="flex-row gap-2">
            <Button size="lg" variant="quiet" label="Cancel" onPress={close} className="flex-1" />
            <Button
              size="lg"
              variant="primary"
              label={busy ? `Preparing ${done} of ${chosen.length}` : "Download ZIP"}
              disabled={!chosen.length || blocked || busy}
              onPress={() => void download()}
              className="flex-1"
            />
          </View>
        </View>
      }
    >
      <Text size="meta" tone="muted" className="px-4 pb-2">
        Select up to 100 files totaling 32 MB.
      </Text>
      <SearchField
        label="Search by name or type"
        value={query}
        onChangeText={setQuery}
        editable={!busy}
        className="mx-3 mb-2"
      />
      <OptionRow
        many
        label={`${chosen.length} selected (${sizeText(total)})`}
        selected={all}
        disabled={busy || !shown.length}
        onPress={() =>
          pick(
            new Set(
              all
                ? [...picked].filter((id) => !shown.some((file) => file.id === id))
                : [...picked, ...shown.map((file) => file.id)],
            ),
          )
        }
      />
      {shown.map((file) => (
        <OptionRow
          key={file.id}
          many
          mark={<FileKindMark bare kind={kindOf(file.name)} />}
          label={file.name}
          line={`${artifactTypeLabel({ name: file.name, mime: file.mime ?? "" })}, version ${latest(file).version}, ${sizeText(latest(file).size)}`}
          selected={picked.has(file.id)}
          disabled={busy}
          onPress={() => toggle(file.id)}
        />
      ))}
      {shown.length ? null : (
        <Text tone="muted" className="px-4 pt-6 text-center">
          No matching files
        </Text>
      )}
    </BottomSheet>
  );
}
