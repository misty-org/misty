import type { MemoryHit } from "@misty/work/memory/memory_types";
import { EmptyState, GroupRow, MemoryDot, Notice, RowGroup, Spinner, type MemoryPart } from "@misty/ui-native";
import { useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useLoaded } from "@/model/loaded";
import { memoryApi } from "@/model/memory_store";

const partOf: Record<MemoryHit["kind"], MemoryPart> = { fact: "facts", event: "past", how_to: "how_tos" };

/** Memories of every part that match what was typed. */
export function SearchHits({ words, spaceId, onOpen }: { words: string; spaceId: string; onOpen: (id: string) => void }) {
  const { bottom } = useSafeAreaInsets();
  const [asked, setAsked] = useState("");
  useEffect(() => {
    const timer = setTimeout(() => setAsked(words), 250);
    return () => clearTimeout(timer);
  }, [words]);
  const { answer: hits, problem, reload } = useLoaded(asked ? `${spaceId}\n${asked}` : "", () => memoryApi.recall(asked, spaceId));
  if (problem) return <Notice tone="error" message={problem} action={{ label: "Try again", onPress: reload }} className="mx-3" />;
  if (!hits) return <View className="items-center py-8"><Spinner label="Searching" /></View>;
  if (!hits.length) return <EmptyState title="Nothing found" />;
  return (
    <ScrollView keyboardShouldPersistTaps="handled" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
      <RowGroup>
        {hits.map((hit) => (
          <GroupRow key={hit.id} label={hit.line} line={hit.owner_name} lines={2} face={<MemoryDot part={partOf[hit.kind]} />} onPress={() => onOpen(hit.id)} />
        ))}
      </RowGroup>
    </ScrollView>
  );
}
