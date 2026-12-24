import { ActionBar, afterSheet, BottomSheet, Button, ChatRow, CheckMark, EmptyState, FileKindMark, Icon, IconButton, Notice, PageHeader, PaneLoading, Text } from "@misty/ui-native";
import { archiveTree, type ArchiveRow } from "@misty/work/files/archive_tree";
import { remoteHeadInside } from "@misty/work/files/remote_tools";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { ArchiveRestore, ChevronRight, CircleCheck, Ellipsis, Lock } from "lucide-react-native";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { FlatList, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { File } from "expo-file-system";
import { Image } from "expo-image";
import { useBack } from "@/shell/back";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { isComputer } from "./computer_source";
import { CopyRows } from "./CopyRows";
import { FileSheets, type FilesStep } from "./FileSheets";
import { bytesText, countText, markOf, shownAs } from "./file_words";
import { noteOpened } from "./kept_items";
import type { OpenPlace, PhoneFile } from "./source";
import { headInside, lookInside, startExtract } from "./tools/archives";
import { useFileActs } from "./use_file_acts";
import { asProblem } from "./use_folder";
import { LookingState, useLooking } from "./use_looking";
import { WithPlace } from "./WithPlace";

/** What is inside an archive, without unpacking it. */
export function ArchiveScreen() {
  const { placeId, file } = useRoute<RouteProp<Pages, "FilesArchive">>().params;
  return <WithPlace placeId={placeId} title={file.name}>{(at) => <Archive at={at} opened={file} />}</WithPlace>;
}

const lineOf = ({ folder, item }: ArchiveRow, held: number) =>
  folder ? countText(held) : [item?.kind === "link" ? "Link" : item ? bytesText(item.size) : "", item?.locked ? "Locked with a password" : ""].filter(Boolean).join(", ");
const kindIn = ({ path, name, folder }: ArchiveRow) => markOf({ path, name, folder, size: 0, modifiedAt: 0 });

function Archive({ at, opened }: { at: OpenPlace; opened: PhoneFile }) {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const { source, place } = at;
  const [file, setFile] = useState(opened);
  const [inside, setInside] = useState("");
  const [picked, setPicked] = useState<ReadonlySet<string>>();
  const [seen, setSeen] = useState<ArchiveRow>();
  const [step, setStep] = useState<FilesStep>();
  const { act, clashSheet } = useFileActs();
  useEffect(() => void noteOpened(place.id, opened), [opened, place.id]);
  const look = useCallback((signal: AbortSignal) => lookInside(source, opened, signal), [opened, source]);
  const { answer, looking, problem, again, stop } = useLooking(look);
  const tree = useMemo(() => archiveTree(answer?.items ?? []), [answer]);
  const rows = tree.get(inside) ?? [];
  const selecting = picked !== undefined;
  const chosen = selecting ? rows.filter(({ path }) => picked.has(path)) : [];
  const up = () => {
    if (selecting) setPicked(undefined);
    else setInside(inside.includes("/") ? inside.slice(0, inside.lastIndexOf("/")) : "");
  };
  useBack(selecting || Boolean(inside), up);
  // Swiping leaves the archive, so it is only there while Back does the same.
  useLayoutEffect(() => navigation.setOptions({ gestureEnabled: !inside && !selecting, fullScreenGestureEnabled: !inside && !selecting }), [inside, navigation, selecting]);
  const canExtract = isComputer(source) || Boolean(source.add && source.createFolder);
  const extract = (items?: string[]) => {
    startExtract(at, file, items);
    setPicked(undefined);
  };
  const press = (row: ArchiveRow) => {
    if (selecting) {
      const next = new Set(picked);
      if (!next.delete(row.path)) next.add(row.path);
      setPicked(next);
    } else if (row.folder) setInside(row.path);
    else setSeen(row);
  };
  return (
    <View className="flex-1 bg-charcoal-bg">
      {selecting ? (
        <PageHeader
          title={chosen.length ? `${chosen.length} selected` : "Select items"}
          line={file.name}
          actions={
            <>
              <Button label={chosen.length === rows.length ? "Select none" : "Select all"} variant="quiet" onPress={() => setPicked(new Set(chosen.length === rows.length ? [] : rows.map(({ path }) => path)))} />
              <Button label="Done" variant="primary" className="mr-1 ml-1" onPress={() => setPicked(undefined)} />
            </>
          }
        />
      ) : (
        <PageHeader
          title={inside ? inside.slice(inside.lastIndexOf("/") + 1) : file.name}
          line={inside ? file.name : place.name}
          onBack={inside ? up : navigation.goBack}
          actions={
            <>
              {rows.length && canExtract ? <IconButton label="Select several" icon={CircleCheck} onPress={() => setPicked(new Set())} /> : null}
              <IconButton label="More" icon={Ellipsis} onPress={() => setStep("menu")} />
            </>
          }
        />
      )}
      {!answer ? (
        <LookingState title="Looking inside" looking={looking} problem={problem} onAgain={again} onStop={stop} />
      ) : (
        <FlatList
          data={rows}
          extraData={picked}
          keyExtractor={({ path }) => path}
          className="flex-1"
          contentContainerStyle={{ flexGrow: 1, paddingTop: 4.5, paddingBottom: 18 }}
          ListHeaderComponent={
            inside ? undefined : (
              <>
                {answer.cut ? <Notice className="mx-3 my-1" message="There is more in this archive than is listed." /> : null}
                {answer.leftOut ? <Notice className="mx-3 my-1" message={`${countText(answer.leftOut)} that Files won't unpack ${answer.leftOut === 1 ? "isn't" : "aren't"} listed.`} /> : null}
              </>
            )
          }
          ListEmptyComponent={<EmptyState title={inside ? "This folder is empty" : "This archive is empty"} />}
          renderItem={({ item: row }) => (
            <ChatRow
              face={<FileKindMark kind={kindIn(row)} />}
              name={row.name}
              line={lineOf(row, tree.get(row.path)?.length ?? 0)}
              end={
                selecting ? <CheckMark checked={picked.has(row.path)} /> : row.item?.locked ? <Icon icon={Lock} size="detail" color="cream-muted" /> : row.folder ? <Icon icon={ChevronRight} size="detail" color="cream-muted" /> : undefined
              }
              accessibilityRole={selecting ? "checkbox" : "button"}
              accessibilityState={selecting ? { checked: picked.has(row.path) } : undefined}
              onPress={() => press(row)}
            />
          )}
        />
      )}
      <CopyRows last={!answer?.items.length || !canExtract} />
      {chosen.length ? (
        <ActionBar label="Selected items" actions={[{ label: "Extract", icon: ArchiveRestore, onPress: () => extract(chosen.map(({ path }) => path)) }]} />
      ) : answer?.items.length && canExtract && !selecting ? (
        <View style={{ paddingBottom: Math.max(bottom, 9) }} className="border-t-[0.5px] border-charcoal-border px-3 pt-2">
          <Button size="lg" variant="primary" label="Extract all" onPress={() => extract()} />
        </View>
      ) : null}
      <SeenSheet at={at} file={file} row={seen} onClose={() => setSeen(undefined)} onExtract={canExtract ? extract : undefined} />
      <FileSheets
        onPage
        at={at}
        files={[file]}
        step={step}
        onStep={setStep}
        onAct={(what) => act(at, what, [file], { gives: true })}
        onRenamed={setFile}
        onRemoved={() => afterSheet(() => navigation.isFocused() && navigation.goBack())}
      />
      {clashSheet}
    </View>
  );
}

/** Longer texts are only looked at once they are unpacked. */
const mostText = 2_000_000;
type Seen = { path: string; text?: string; more?: boolean; picture?: string; none?: boolean; problem?: string };

/** A look at one file in the archive. */
function SeenSheet({ at: { source }, file, row, onClose, onExtract }: { at: OpenPlace; file: PhoneFile; row?: ArchiveRow; onClose: () => void; onExtract?: (items: string[]) => void }) {
  const [seen, setSeen] = useState<Seen>();
  // The sheet keeps its words while it leaves.
  const [last, setLast] = useState(row);
  if (row && row !== last) setLast(row);
  const done = useRef<() => void>(undefined);
  useEffect(() => {
    if (!row) return;
    const turn = new AbortController();
    const { path, name, item } = row;
    const shown = shownAs(name);
    const reads = shown === "text" || shown === "markdown";
    const look = async (): Promise<Seen> => {
      if (item?.locked || item?.kind === "link") return { path, none: true };
      if (isComputer(source)) {
        if (!reads) return { path, none: true };
        const { text, truncated, binary } = await source.say(remoteHeadInside(source.computer.id, file.path, path), turn.signal);
        return binary ? { path, none: true } : { path, text, more: truncated };
      }
      if (shown !== "image" && (!reads || (item?.size ?? 0) > mostText)) return { path, none: true };
      const out = await headInside(source, file, path, turn.signal);
      if (shown === "image") {
        done.current = out.done;
        return { path, picture: out.uri };
      }
      try {
        return { path, text: await new File(out.uri).text() };
      } finally {
        out.done();
      }
    };
    look()
      .catch((error: unknown): Seen => ({ path, problem: asProblem(error).message }))
      .then((next) => !turn.signal.aborted && setSeen(next));
    return () => {
      turn.abort();
      done.current?.();
      done.current = undefined;
    };
  }, [file, row, source]);
  const now = seen?.path === last?.path ? seen : undefined;
  return (
    <BottomSheet
      full
      open={Boolean(row)}
      onClose={onClose}
      title={last?.name}
      footer={
        <View className="gap-2 px-3 pt-3">
          {onExtract && last ? (
            <Button
              size="lg"
              variant="primary"
              label="Extract"
              onPress={() => {
                onExtract([last.path]);
                onClose();
              }}
            />
          ) : null}
          <Button size="lg" variant="quiet" label="Close" onPress={onClose} />
        </View>
      }
    >
      {!now ? (
        <PaneLoading label="Looking inside" />
      ) : now.picture ? (
        <Image source={now.picture} accessibilityLabel={last?.name} contentFit="contain" style={{ width: "100%", height: 420 }} />
      ) : now.text !== undefined ? (
        <View className="px-4 pb-4">
          <Text mono size="meta" selectable>{now.text || "This file is empty."}</Text>
          {now.more ? <Text size="meta" tone="muted" className="pt-3">There is more in this file than is shown.</Text> : null}
        </View>
      ) : (
        <EmptyState title={now.problem ? "This file couldn't be read" : last?.item?.locked ? "Locked with a password" : "Extract it to open it"} line={now.problem} />
      )}
    </BottomSheet>
  );
}
