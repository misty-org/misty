import { memoryScopeLine, type MemoryEntry } from "@misty/work/memory/memory_api";
import { EmptyState, GroupRow, IconButton, Notice, PageHeader, PaneLoading, RowGroup, SectionHeading } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Globe, Lock, Plus } from "lucide-react-native";
import { useEffect, useState } from "react";
import { RefreshControl, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useChats } from "@/model/chat_store";
import { useMemory } from "@/model/memory_store";
import type { Pages } from "@/shell/pages";

/** What the owner wrote down for their agents, and what each of their Spaces keeps. */
export function MemoryScreen({ navigation }: NativeStackScreenProps<Pages, "Memory">) {
  const { entries, problem, load } = useMemory();
  const spaces = useChats((state) => state.spaces);
  const { bottom } = useSafeAreaInsets();
  const [refreshing, setRefreshing] = useState(false);
  useEffect(() => void load(), [load]);
  const compose = () => navigation.navigate("MemoryEditor");
  const mine = entries?.filter((entry) => entry.scope === "private") ?? [];
  const group = (title: string, line: string, icon: typeof Lock, items: MemoryEntry[]) =>
    items.length ? (
      <View key={title}>
        <SectionHeading title={title} />
        <RowGroup note={line}>
          {items.map(({ item }) => (
            <GroupRow key={item.id} icon={icon} label={item.title} line={item.body} lines={2} onPress={() => navigation.navigate("MemoryEditor", { id: item.id })} />
          ))}
        </RowGroup>
      </View>
    ) : null;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Memory" onBack={navigation.goBack} actions={<IconButton label="New memory" icon={Plus} onPress={compose} />} />
      {entries ? (
        <ScrollView
          className="flex-1"
          contentContainerClassName="grow gap-3 pt-1"
          contentContainerStyle={{ paddingBottom: bottom + 18 }}
          refreshControl={
            <RefreshControl
              refreshing={refreshing}
              onRefresh={() => {
                setRefreshing(true);
                void load().finally(() => setRefreshing(false));
              }}
            />
          }
        >
          {problem ? <Notice tone="error" message={problem} action={{ label: "Try again", onPress: () => void load() }} className="mx-3 mt-2" /> : null}
          {group("Private", memoryScopeLine.private, Lock, mine)}
          {spaces.map((space) => group(space.name, memoryScopeLine.space, Globe, entries.filter((entry) => entry.scope === "space" && entry.spaceId === space.id)))}
          {entries.length ? null : <EmptyState title="Write down what your agents should always know" action={{ label: "New memory", onPress: compose }} />}
        </ScrollView>
      ) : (
        <PaneLoading label="Reading memory" problem={problem} onRetry={() => void load()} />
      )}
    </View>
  );
}
