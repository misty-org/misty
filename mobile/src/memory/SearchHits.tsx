import { Badge, EmptyState, GroupRow, Notice, RowGroup, Spinner } from "@misty/ui-native";
import { FileText } from "lucide-react-native";
import { useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { useLoaded } from "@/model/loaded";
import { useMemory } from "@/model/memory_store";

/** Memory files whose name or contents hold the words, in every Space. */
export function SearchHits({ words, onOpen }: { words: string; onOpen: (fileId: string) => void }) {
  const [asked, setAsked] = useState(words);
  useEffect(() => {
    const timer = setTimeout(() => setAsked(words), 250);
    return () => clearTimeout(timer);
  }, [words]);
  const { answer: hits, problem, reload } = useLoaded(asked, () => useMemory.getState().search(asked));
  return (
    <ScrollView className="flex-1" contentContainerClassName="gap-3 py-3" keyboardShouldPersistTaps="handled">
      {problem ? (
        <Notice tone="error" message={problem} action={{ label: "Try again", onPress: reload }} className="mx-3" />
      ) : !hits ? (
        <View className="items-center py-8"><Spinner label="Searching memory" /></View>
      ) : hits.length ? (
        <RowGroup>
          {hits.map((hit) => (
            <GroupRow
              key={hit.id}
              icon={FileText}
              label={hit.path}
              line={hit.snippet || hit.source_detail || undefined}
              lines={2}
              end={<Badge label={hit.is_public ? "Public" : "Private"} tone={hit.is_public ? "green" : undefined} />}
              spoken={hit.is_public ? "Public" : "Private"}
              onPress={() => onOpen(hit.id)}
            />
          ))}
        </RowGroup>
      ) : (
        <EmptyState title="No matching memory files" />
      )}
    </ScrollView>
  );
}
