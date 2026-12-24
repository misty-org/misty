import type { MemoryFileRecord, MemoryFileVersionRecord } from "@misty/work/memory/memory_file_types";
import { Badge, BottomSheet, Button, GroupRow, Markdown, Notice, RowGroup, Spinner, Text } from "@misty/ui-native";
import { ChevronLeft, RotateCcw } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useLoaded } from "@/model/loaded";
import { useMemory } from "@/model/memory_store";

const lineOf = (version: MemoryFileVersionRecord) => [version.source_detail || version.origin, new Date(version.created_at).toLocaleString()].filter(Boolean).join(", ");

/** The earlier versions of a memory file, to read and to go back to. */
export function VersionsSheet({ open, file, onClose, onRestored }: { open: boolean; file: MemoryFileRecord; onClose: () => void; onRestored: (file: MemoryFileRecord) => void }) {
  const { answer: versions, problem: missing, reload } = useLoaded(open ? `${file.id} ${file.version}` : "", () => useMemory.getState().loadVersions(file.id));
  const [reading, setReading] = useState<MemoryFileVersionRecord>();
  const { doing, problem, setProblem, run } = useDoing();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setReading(undefined);
      setProblem(undefined);
    }
  }
  const locked = Boolean(file.departed_at) || !file.space_id;
  const restore = (version: MemoryFileVersionRecord) =>
    void run(version.id, async () => {
      onRestored(await useMemory.getState().restoreVersion(file, version));
      onClose();
    });

  return (
    <BottomSheet full open={open} onClose={onClose} title={reading ? `Version ${reading.version}` : "Version history"}>
      <View className="gap-3 pb-4">
        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        {reading ? (
          <>
            <View className="flex-row flex-wrap items-center gap-2 px-3">
              <Button variant="quiet" icon={ChevronLeft} label="All versions" onPress={() => setReading(undefined)} />
              {reading.version === file.version ? <Badge label="Current" /> : <Button icon={RotateCcw} label="Undo to this version" busy={doing === reading.id} disabled={Boolean(doing) || locked} onPress={() => restore(reading)} />}
            </View>
            <Text size="caption" tone="muted" className="px-4">{lineOf(reading)}</Text>
            <View className="px-4">{reading.content ? <Markdown text={reading.content} /> : <Text tone="muted">This version is empty.</Text>}</View>
          </>
        ) : missing ? (
          <Notice tone="error" message={missing} action={{ label: "Try again", onPress: reload }} className="mx-3" />
        ) : !versions ? (
          <View className="items-center py-8"><Spinner label="Opening the version history" /></View>
        ) : versions.length ? (
          <RowGroup note="Up to 20 recent versions are kept. Undo writes the chosen version as a new one.">
            {versions.slice(0, 20).map((version) => (
              <GroupRow key={version.id} label={`Version ${version.version}`} line={lineOf(version)} value={version.version === file.version ? "Current" : undefined} onPress={() => setReading(version)} />
            ))}
          </RowGroup>
        ) : (
          <Text tone="muted" className="px-4">No earlier versions yet</Text>
        )}
      </View>
    </BottomSheet>
  );
}
