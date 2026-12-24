import { ActionBar, ActionSheet, afterSheet, Button, ChatRow, CheckMark, ConfirmSheet, EmptyState, FileKindMark, IconButton, keyboardDismissMode, Notice, PageHeader, SearchField, Text, usePullToRefresh } from "@misty/ui-native";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { CircleCheck, Ellipsis, RotateCw, Trash2, Undo2 } from "lucide-react-native";
import { useCallback, useMemo, useState } from "react";
import { FlatList, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { agoText } from "@/library/kinds";
import { useBack } from "@/shell/back";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { goingOn, run } from "./copy_list";
import { CopyRows } from "./CopyRows";
import { bytesText, countText, markOf, namesWith, titleFor } from "./file_words";
import { useFiles } from "./files_store";
import type { OpenPlace, Trash, TrashDoubt, TrashItem } from "./source";
import { asProblem } from "./use_folder";
import { LookingState, useLooking } from "./use_looking";
import { WithPlace } from "./WithPlace";

/** What waits in a place's trash. */
export function TrashScreen() {
  const { placeId } = useRoute<RouteProp<Pages, "FilesTrash">>().params;
  return <WithPlace placeId={placeId} title="Trash">{(at) => (at.source.trash ? <TrashPage at={at} trash={at.source.trash} /> : null)}</WithPlace>;
}

const kindOf = ({ id, name, folder, size, trashedAt }: TrashItem) => markOf({ path: id, name, folder, size, modifiedAt: trashedAt });

/** Why something can't simply go back. */
const doubtWords: Record<TrashDoubt["why"], (one: boolean) => string> = {
  taken: (one) => `Something else has ${one ? "its name" : "their names"} now. That stays as it is, and what comes back gets a number.`,
  gone: (one) => `The folder ${one ? "it was" : "they were"} in isn't there any more, so it is made again.`,
  unknown: (one) => `Nothing says where ${one ? "it" : "they"} came from, so ${one ? "it stays" : "they stay"} in the Trash.`,
};

function doubtLines(doubts: readonly TrashDoubt[]) {
  return (["taken", "gone", "unknown"] as const).flatMap((why) => {
    const names = doubts.filter((doubt) => doubt.why === why).map(({ item }) => `“${item.name}”`);
    if (!names[0]) return [];
    const said = names.length > 3 ? `${names.slice(0, 3).join(", ")} and ${names.length - 3} more` : names.join(", ");
    return [{ why, names: said, line: doubtWords[why](names.length === 1) }];
  });
}

type Asking = { what: "back"; items: TrashItem[]; doubts: TrashDoubt[] } | { what: "erase"; items: TrashItem[] };

function TrashPage({ at: { place, source }, trash }: { at: OpenPlace; trash: Trash }) {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  // What was put back or deleted changes the place, so the Trash is read again.
  const changes = useFiles((state) => state.changes[place.id] ?? 0);
  const look = useCallback(async () => ({ items: await trash.list(), changes }), [changes, trash]);
  const { answer, problem, looking, again } = useLooking(look);
  const [words, setWords] = useState("");
  const [held, setHeld] = useState<TrashItem>();
  const [menu, setMenu] = useState<"item" | "more">();
  const [picked, setPicked] = useState<ReadonlySet<string>>();
  const [asking, setAsking] = useState<Asking>();
  const [open, setOpen] = useState(false);
  const [trouble, setTrouble] = useState<string>();
  const { scroll, mark } = usePullToRefresh({ busy: looking && Boolean(answer), onRefresh: again });
  const items = answer?.items;
  const shown = useMemo(() => (items ?? []).filter(({ name }) => namesWith(words)(name)), [items, words]);
  const selecting = picked !== undefined;
  const chosen = selecting ? shown.filter(({ id }) => picked.has(id)) : [];
  useBack(selecting, () => setPicked(undefined));
  const onComputer = place.kind === "computer";

  const start = (on: TrashItem[], act: Trash["putBack"], doing: string, done: string, failed: string) => {
    const work = goingOn((progress, signal) => act(on, progress, signal));
    run({
      labels: { doing: `${doing} ${titleFor(on)}`, done: `${done} ${titleFor(on)}`, failed: `Couldn't ${failed} ${titleFor(on)}` },
      places: [place.id], here: false, alone: onComputer, whole: onComputer,
      act: (progress, signal) => work((now, total) => progress(now, total, "files"), signal),
    });
    setPicked(undefined);
  };
  const putBack = (on: TrashItem[]) => start(on, trash.putBack, "Putting back", "Put back", "put back");
  const ask = (next: Asking) => {
    setAsking(next);
    setOpen(true);
  };
  /** Says first what would be different from before. Without any of that it just goes back. */
  const back = async (on: TrashItem[]) => {
    setTrouble(undefined);
    try {
      const doubts = (await trash.doubts?.(on)) ?? [];
      if (doubts.length) ask({ what: "back", items: on, doubts });
      else putBack(on);
    } catch (error) {
      setTrouble(asProblem(error).message);
    }
  };
  const known = asking?.what === "back" ? asking.items.filter((item) => !asking.doubts.some((doubt) => doubt.item === item && doubt.why === "unknown")) : [];
  const note = onComputer
    ? `Only ${place.name} itself can empty its Trash.`
    : source.removes === "forever"
      ? `What a copy or a move replaced waits here. What you delete in ${place.name} is gone for good.`
      : undefined;
  return (
    <View className="flex-1 bg-charcoal-bg">
      {selecting ? (
        <PageHeader
          title={chosen.length ? `${chosen.length} selected` : "Select items"}
          line="Trash"
          actions={
            <>
              <Button label={chosen.length && chosen.length === shown.length ? "Select none" : "Select all"} variant="quiet" onPress={() => setPicked(new Set(chosen.length === shown.length ? [] : shown.map(({ id }) => id)))} />
              <Button label="Done" variant="primary" className="mr-1 ml-1" onPress={() => setPicked(undefined)} />
            </>
          }
        />
      ) : (
        <PageHeader title="Trash" line={place.name} onBack={navigation.goBack} actions={<IconButton label="More" icon={Ellipsis} onPress={() => setMenu("more")} />} />
      )}
      {!answer ? (
        <LookingState title="Opening the Trash" looking={looking} problem={problem} onAgain={again} />
      ) : !items ? (
        <EmptyState title={`${place.name} shows its trash only on its own page`} line="Open it in a browser to bring something back or to empty it." />
      ) : (
        <FlatList
          {...scroll}
          data={shown}
          extraData={picked}
          keyExtractor={({ id }) => id}
          className="flex-1"
          contentContainerStyle={{ flexGrow: 1, paddingBottom: bottom + 18 }}
          keyboardShouldPersistTaps="handled"
          keyboardDismissMode={keyboardDismissMode}
          ListHeaderComponent={
            <>
              {mark}
              {problem ? <Notice className="mx-3 mt-2" tone="error" message={problem.message} action={{ label: "Try again", onPress: again }} /> : null}
              {trouble ? <Notice className="mx-3 mt-2" tone="error" message={trouble} /> : null}
              {items.length ? <SearchField className="mx-3 mt-2 mb-1" label="Search the Trash" value={words} onChangeText={setWords} /> : null}
              {items.length && note ? <Text size="meta" tone="muted" className="px-4 py-1">{note}</Text> : null}
              {items.cut ? <Notice className="mx-3 my-1" message={`The Trash holds more than fits here. These are the ${items.length.toLocaleString()} that went there last.`} /> : null}
            </>
          }
          ListEmptyComponent={items.length ? <EmptyState title="Nothing in the Trash matches" /> : <EmptyState title="The Trash is empty" line={note} />}
          renderItem={({ item }) => (
            <ChatRow
              face={<FileKindMark kind={kindOf(item)} />}
              name={item.name}
              line={[item.from ? `From ${item.from}` : "", item.folder || !item.size ? "" : bytesText(item.size)].filter(Boolean).join(", ") || "Nothing says where it was"}
              when={item.trashedAt > 0 ? agoText(item.trashedAt) : undefined}
              end={selecting ? <CheckMark checked={picked.has(item.id)} /> : undefined}
              accessibilityRole={selecting ? "checkbox" : "button"}
              accessibilityState={selecting ? { checked: picked.has(item.id) } : undefined}
              onPress={() => {
                if (!selecting) {
                  setHeld(item);
                  return setMenu("item");
                }
                const next = new Set(picked);
                if (!next.delete(item.id)) next.add(item.id);
                setPicked(next);
              }}
            />
          )}
        />
      )}
      <CopyRows last={!chosen.length} />
      {chosen.length ? (
        <ActionBar
          label="Selected items"
          actions={[
            { label: "Put back", icon: Undo2, onPress: () => void back(chosen) },
            ...(trash.erase ? [{ label: "Delete", icon: Trash2, danger: true, onPress: () => ask({ what: "erase", items: chosen }) }] : []),
          ]}
        />
      ) : null}
      <ActionSheet
        open={menu === "item"}
        onClose={() => setMenu(undefined)}
        label={held?.name ?? "Item"}
        rows={
          held
            ? [
                { label: "Put back", icon: Undo2, onPress: () => afterSheet(() => void back([held])) },
                ...(trash.erase ? [{ label: "Delete for good", icon: Trash2, danger: true, onPress: () => afterSheet(() => ask({ what: "erase", items: [held] })) }] : []),
              ]
            : []
        }
      />
      <ActionSheet
        open={menu === "more"}
        onClose={() => setMenu(undefined)}
        label="Trash"
        rows={[
          ...(shown.length ? [{ label: "Select several", icon: CircleCheck, onPress: () => setPicked(new Set()) }] : []),
          { label: "Read again", icon: RotateCw, onPress: again },
          ...(trash.erase && items?.length ? [{ label: "Empty Trash", icon: Trash2, danger: true, onPress: () => afterSheet(() => ask({ what: "erase", items: [...items] })) }] : []),
        ]}
      />
      <ConfirmSheet
        open={open && asking?.what === "erase"}
        onClose={() => setOpen(false)}
        title={asking?.items.length === 1 ? `Delete ${titleFor(asking.items)}?` : `Delete ${countText(asking?.items.length ?? 0)} in the Trash?`}
        body={`${asking?.items.length === 1 ? "It is" : "They are"} deleted for good. You can't undo this.`}
        confirm="Delete"
        danger
        onConfirm={() => {
          if (asking && trash.erase) start(asking.items, trash.erase, "Deleting", "Deleted", "delete");
        }}
      />
      <ConfirmSheet
        open={open && asking?.what === "back"}
        onClose={() => setOpen(false)}
        title={`Put back ${titleFor(asking?.items ?? [])}?`}
        confirm="Put back"
        disabled={!known.length}
        onConfirm={() => putBack(known)}
      >
        {asking?.what === "back"
          ? doubtLines(asking.doubts).map(({ why, names, line }) => (
              <View key={why} className="px-1">
                <Text>{names}</Text>
                <Text size="meta" tone="muted">{line}</Text>
              </View>
            ))
          : null}
      </ConfirmSheet>
    </View>
  );
}
