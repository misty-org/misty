import { ActionSheet, ChoiceGroup, EmptyState, Icon, IconButton, keyboardDismissMode, PageHeader, SearchField, SectionHeading, Text } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Ban, CircleAlert, CircleCheck, Ellipsis, ListX, Pause, Play } from "lucide-react-native";
import { useMemo, useState } from "react";
import { FlatList, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { agoText } from "@/library/kinds";
import type { PagesNavigation } from "@/shell/pages";
import { holdAll, useCopies, type Copy } from "./copy_list";
import { CopyRow, DiscardSheet } from "./CopyRows";
import { namesWith } from "./file_words";
import { clearTransfers, useTransfers, type Transfer } from "./transfers";

type Shown = "all" | "going" | "failed" | "done";
const choices: { value: Shown; label: string }[] = [
  { value: "all", label: "All" },
  { value: "going", label: "Going on" },
  { value: "failed", label: "Failed" },
  { value: "done", label: "Done" },
];
const stateOf = ({ state }: Copy): Shown => (state === "failed" || state === "done" ? state : "going");
/** One that is still "running" in the list but isn't going on any more was cut off. */
const endOf = ({ state, alone }: Transfer): Shown => (state === "done" ? "done" : state === "running" && alone ? "done" : "failed");

const lineOf = ({ state, alone, line }: Transfer) =>
  state === "stopped" ? "Stopped" : state === "running" ? (alone ? "Misty was closed, and the computer went on with it." : "Misty was closed before it was done.") : line;
const marks = { done: { icon: CircleCheck, color: "tone-green" }, failed: { icon: CircleAlert, color: "tone-red" }, stopped: { icon: Ban, color: "cream-muted" }, running: { icon: CircleAlert, color: "cream-muted" } } as const;

/** Copies, moves and other long operations of the last week. */
export function TransfersScreen() {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const { copies, held } = useCopies();
  const transfers = useTransfers((state) => state.transfers);
  const [shown, setShown] = useState<Shown>("all");
  const [words, setWords] = useState("");
  const [menu, setMenu] = useState(false);
  const [leaving, setLeaving] = useState<Copy>();
  const going = useMemo(() => new Set(copies.flatMap(({ noted }) => noted ?? [])), [copies]);
  const matches = namesWith(words);
  const now = copies.filter((copy) => (shown === "all" || stateOf(copy) === shown) && matches(copy.label));
  const before = transfers.filter((item) => !going.has(item.id) && (shown === "all" || endOf(item) === shown) && matches(item.label));
  const any = copies.length > 0 || transfers.length > 0;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Transfers"
        line={held ? "Paused" : undefined}
        onBack={navigation.goBack}
        actions={
          <>
            <IconButton label={held ? "Resume queue" : "Pause queue"} icon={held ? Play : Pause} onPress={() => holdAll(!held)} />
            <IconButton label="More" icon={Ellipsis} disabled={!transfers.length} onPress={() => setMenu(true)} />
          </>
        }
      />
      {any ? (
        <View className="gap-2 px-3 py-2">
          <SearchField label="Search transfers" value={words} onChangeText={setWords} />
          <ChoiceGroup label="Show" value={shown} options={choices} onChange={setShown} />
        </View>
      ) : null}
      <FlatList
        data={before}
        keyExtractor={({ id }) => id}
        className="flex-1"
        contentContainerStyle={{ flexGrow: 1, paddingBottom: bottom + 18 }}
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode={keyboardDismissMode}
        ListHeaderComponent={
          <>
            {now.map((copy) => (
              <CopyRow key={copy.id} copy={copy} rests onDiscard={setLeaving} />
            ))}
            {now.length && before.length ? <SectionHeading title="Earlier" /> : null}
          </>
        }
        ListEmptyComponent={
          now.length ? undefined : any ? <EmptyState title="No transfers match" /> : <EmptyState title="No transfers yet" line="Copies, moves and other long operations show up here." />
        }
        renderItem={({ item }) => {
          const { icon, color } = marks[item.state];
          return (
            <View accessible accessibilityLabel={[item.label, lineOf(item), agoText(item.at)].filter(Boolean).join(", ")} className="mx-2 min-h-12 flex-row items-center gap-3 rounded-lg px-2 py-1.5">
              <Icon icon={icon} color={color} />
              <View className="min-w-0 flex-1">
                <View className="flex-row items-baseline gap-2">
                  <Text oneLine weight="medium" className="min-w-0 flex-1">{item.label}</Text>
                  <Text size="caption" tone="muted">{agoText(item.at)}</Text>
                </View>
                {lineOf(item) ? <Text size="meta" tone={item.state === "failed" ? "failed" : "muted"}>{lineOf(item)}</Text> : null}
              </View>
            </View>
          );
        }}
      />
      <ActionSheet open={menu} onClose={() => setMenu(false)} label="Transfers" rows={[{ label: "Clear finished", icon: ListX, onPress: () => clearTransfers(going) }]} />
      <DiscardSheet copy={leaving} onClose={() => setLeaving(undefined)} />
    </View>
  );
}
