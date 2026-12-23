import {
  ActionBar,
  ActionSheet,
  afterSheet,
  Button,
  EmptyState,
  Icon,
  IconButton,
  keyboardDismissMode,
  NavRow,
  Notice,
  PageHeader,
  SearchField,
  SectionHeading,
  Spinner,
  usePullToRefresh,
} from "@misty/ui-native";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { ArrowDownToLine, CircleCheck, Copy, Ellipsis, Eye, FileUp, Folder, FolderInput, FolderPlus, Images, LayoutGrid, List, ListFilter, Pin, PinOff, Plus, RotateCw, Search, Share, Trash2, Undo2, Unplug } from "lucide-react-native";
import { useCallback, useMemo, useState } from "react";
import { FlatList, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useBack } from "@/shell/back";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { useClashes } from "./ClashSheet";
import { isComputer } from "./computer_source";
import { dropPicked, pickFiles, startAdding, startCopy, startDuplicate, type OpenPlace } from "./copies";
import { CopyRows } from "./CopyRows";
import { DriveIcon, FileItem, PlaceIcon } from "./FileItem";
import { useFilePlaces, usePlaceAt } from "./file_places";
import { useFiles, useView } from "./files_store";
import { actsFor, FileSheets, NameSheet, pinWord, removeWord, type FilesAct, type FilesStep } from "./FileSheets";
import { folderAbove, freeName, isOfKind, namesWith, sorted, type FilesSort, type KindFilter, type Step } from "./file_words";
import { FolderProblem, FolderReading, photosClosed, SomePhotos } from "./FolderState";
import { KindChips, KindSheet } from "./KindSheet";
import { usePin } from "./pins";
import { removeAsked, usePutBack } from "./removing";
import { wasStopped, type FilePlace, type PhoneFile } from "./source";
import { asProblem, useFind, useFolder } from "./use_folder";

/** A place, or a folder in it. */
export function PlaceScreen() {
  const navigation = useNavigation<PagesNavigation>();
  const { placeId, trail, find } = useRoute<RouteProp<Pages, "Place">>().params;
  const at = usePlaceAt(placeId);
  if (!at)
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="Folder" onBack={navigation.goBack} />
        <EmptyState title="This folder isn't in Files any more" />
      </View>
    );
  return <FolderPage at={at} trail={trail ?? []} find={find} />;
}

const sorts: { value: FilesSort; label: string }[] = [
  { value: "name", label: "Sort by name" },
  { value: "changed", label: "Sort by last changed" },
  { value: "size", label: "Sort by size" },
];

/** The folder a found file is in, by the name people know the first one by. */
const whereOf = (place: FilePlace, file: PhoneFile) => {
  const above = folderAbove(file.path);
  return above === place.root ? place.name : place.kind === "computer" ? above : above.slice(1);
};

type Sheet = "above" | "add" | "folder" | "kinds" | "more";

function FolderPage({ at, trail, find = "" }: { at: OpenPlace; trail: readonly Step[]; find?: string }) {
  const { place, source } = at;
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const access = useFilePlaces();
  const { setView, forgetViews, changed } = useFiles.getState();
  const { layout, sort, hidden } = useView(place);
  const trashed = usePutBack(place.id);
  const path = trail.at(-1)?.path ?? place.root;
  const name = trail.at(-1)?.name ?? place.name;
  const { files, problem, reading, coming, pulled, again } = useFolder(place, source, path);
  const { pinned, toggle: togglePin } = usePin(place.id, { path, name });
  const { askThen, clashSheet } = useClashes();
  const [words, setWords] = useState(find);
  const asked = words.trim();
  // Typing narrows this folder. The rest of the place is looked through only when the person says so.
  const [everywhere, setEverywhere] = useState(Boolean(find));
  const search = useFind(source, everywhere ? asked : "");
  const [kinds, setKinds] = useState<KindFilter[]>([]);
  const type = (next: string) => {
    setWords(next);
    if (!next.trim()) setEverywhere(false);
  };
  const [sheet, setSheet] = useState<Sheet>();
  const [held, setHeld] = useState<{ files: PhoneFile[]; step?: FilesStep }>();
  const [picked, setPicked] = useState<ReadonlySet<string>>();
  const [trouble, setTrouble] = useState<string>();
  const attempt = async (work: () => Promise<unknown>) => {
    setTrouble(undefined);
    await work().catch((error: unknown) => !wasStopped(error) && setTrouble(asProblem(error).message));
  };
  const { scroll, mark } = usePullToRefresh({ busy: pulled, onRefresh: () => void again(true) });

  const grid = layout === "grid";
  const all = useMemo(() => sorted(files ?? [], sort, place.kind === "photos"), [files, place.kind, sort]);
  const searching = search !== undefined;
  const found = search?.files;
  const shown = useMemo(() => {
    const matches = searching ? () => true : namesWith(asked);
    return (searching ? (found ?? []) : all).filter((file) => matches(file.name) && isOfKind(file, kinds));
  }, [all, asked, found, kinds, searching]);
  const chosen = useMemo(() => (picked ? shown.filter((file) => picked.has(file.path)) : []), [picked, shown]);

  const openFile = useCallback(
    (file: PhoneFile) => {
      if (file.folder) navigation.push("Place", { placeId: place.id, trail: [...trail, { path: file.path, name: file.name }] });
      else navigation.push("PlacedFile", { placeId: place.id, file, trail: [...trail] });
    },
    [navigation, place.id, trail],
  );
  const selecting = picked !== undefined;
  useBack(selecting, () => setPicked(undefined));
  const press = useCallback(
    (file: PhoneFile) => {
      if (!selecting) return openFile(file);
      setPicked((now) => {
        const next = new Set(now);
        if (!next.delete(file.path)) next.add(file.path);
        return next;
      });
    },
    [openFile, selecting],
  );
  const hold = useCallback((file: PhoneFile) => (selecting ? press(file) : setHeld({ files: [file], step: "menu" })), [press, selecting]);

  const misty = access.places.find((item) => item.kind === "misty");
  const act = (what: FilesAct, on: PhoneFile[]) => {
    if (!on[0]) return;
    if (what === "open") return openFile(on[0]);
    if (what === "copy" || what === "move") navigation.navigate("PickFolder", { placeId: place.id, files: on, how: what });
    else if (what === "save") {
      if (misty) {
        const to = { place: misty, source: access.sourceOf(misty) };
        void askThen(on, to, misty.root, misty.name, (goes) => startCopy(at, goes.files, to, misty.root, misty.name, "copy", goes.over));
      }
    } else if (what === "remove" && source.iosAsks) return void removeAsked(at, on, () => setPicked(undefined));
    else if (what === "duplicate") startDuplicate(at, on);
    else return setHeld({ files: on, step: what });
    setPicked(undefined);
  };

  const closed = photosClosed(place, access.photos, () => void attempt(access.askForPhotos), trouble);
  const adds = [
    ...(source.createFolder ? [{ label: "New folder", icon: FolderPlus, onPress: () => afterSheet(() => setSheet("folder")) }] : []),
    ...(source.add
      ? [{
          label: "Add files from this phone",
          icon: FileUp,
          onPress: () => afterSheet(() => attempt(async () => askThen(await pickFiles(), at, path, name, (goes) => startAdding(goes.files, at, path, name, goes.over), dropPicked))),
        }]
      : []),
  ];
  // The drives and folders a computer starts from that aren't already in its home folder.
  const started = isComputer(source) && !trail.length ? source.started() : undefined;
  const drives = started?.places.filter((item) => item.path !== started.home && folderAbove(item.path) !== started.home) ?? [];
  const usable = files !== undefined && !closed;
  const allPicked = chosen.length > 0 && chosen.length === shown.length;

  const whole = source.find && !everywhere ? { label: `Search everywhere in ${place.name}`, onPress: () => setEverywhere(true) } : undefined;

  const header = (
    <>
      {mark}
      <SomePhotos place={place} photos={access.photos} onChoose={() => void attempt(access.choosePhotos)} />
      {problem && files ? <Notice className="mx-3 mt-2" tone="error" message={problem.message} action={{ label: "Try again", onPress: () => void again() }} /> : null}
      {trouble ? <Notice className="mx-3 mt-2" tone="error" message={trouble} /> : null}
      <SearchField
        className="mx-3 mt-2 mb-1"
        label={everywhere ? `Search ${place.name}` : "Search this folder"}
        value={words}
        onChangeText={type}
        onSubmitEditing={() => asked && whole?.onPress()}
      />
      {kinds.length ? (
        <View className="px-3 py-1">
          <KindChips only kinds={kinds} onKinds={setKinds} />
        </View>
      ) : null}
      {asked && whole && shown.length ? <NavRow mark={<Icon icon={Search} color="cream-muted" />} {...whole} /> : null}
      {search ? <NavRow mark={<Icon icon={Folder} color="cream-muted" />} label={`Only look in ${name}`} onPress={() => setEverywhere(false)} /> : null}
      {drives.length && !asked && !kinds.length ? (
        <>
          <SectionHeading title="Drives and other folders" />
          {drives.map((item) => (
            <NavRow
              key={item.path}
              mark={<DriveIcon />}
              label={item.name}
              onPress={() => navigation.push("Place", { placeId: place.id, trail: [{ path: item.path, name: item.name }] })}
            />
          ))}
          <SectionHeading title="Home folder" />
        </>
      ) : null}
      {files?.cut && !search ? (
        <Notice
          className="mx-3 my-1"
          message={asked || kinds.length ? "This folder holds more files than fit here, so some that match may be missing." : "This folder holds more files than fit here. Search everywhere to find the others."}
        />
      ) : null}
      {search?.files?.cut ? <Notice className="mx-3 my-1" message={`Only the first ${search.files.length} matches were looked at. Type more of the name to find the others.`} /> : null}
    </>
  );
  const nothing = search ? (
    search.problem ? (
      <FolderProblem problem={search.problem} onAgain={search.again} />
    ) : search.finding ? (
      <FolderReading name={name} />
    ) : (
      <EmptyState
        title="Nothing matches"
        line="Only names are searched."
        action={kinds.length ? { label: "Show all kinds", onPress: () => setKinds([]) } : { label: "Clear the search", onPress: () => type("") }}
      />
    )
  ) : files?.length && (asked || kinds.length) ? (
    <EmptyState
      title={asked ? "Nothing in this folder matches" : "None of these kinds are here"}
      action={kinds.length ? { label: "Show all kinds", onPress: () => setKinds([]) } : (whole ?? { label: "Clear the search", onPress: () => type("") })}
    />
  ) : (
    <EmptyState title={place.kind === "photos" ? "No photos here" : "This folder is empty"} action={adds.length ? { label: "Add something", onPress: () => setSheet("add") } : undefined} />
  );

  return (
    <View className="flex-1 bg-charcoal-bg">
      {selecting ? (
        <PageHeader
          title={chosen.length ? `${chosen.length} selected` : "Select files"}
          line={name}
          actions={
            <>
              <Button label={allPicked ? "Select none" : "Select all"} variant="quiet" onPress={() => setPicked(new Set(allPicked ? [] : shown.map((file) => file.path)))} />
              <Button label="Done" variant="primary" className="mr-1 ml-1" onPress={() => setPicked(undefined)} />
            </>
          }
        />
      ) : (
        <PageHeader
          title={name}
          line={trail.length ? [place.name, ...trail.slice(0, -1).map((step) => step.name)].join(", ") : undefined}
          leading={<PlaceIcon place={place} />}
          onBack={navigation.goBack}
          onPress={trail.length ? () => setSheet("above") : undefined}
          actions={
            <>
              {usable ? (
                <IconButton label={grid ? "Show as a list" : "Show as pictures"} icon={grid ? List : LayoutGrid} onPress={() => setView(place.id, { layout: grid ? "list" : "grid" })} />
              ) : null}
              {usable && adds.length ? <IconButton label="Add" icon={Plus} onPress={() => setSheet("add")} /> : null}
              <IconButton label="More" icon={Ellipsis} onPress={() => setSheet("more")} />
            </>
          }
        />
      )}
      {closed ?? (files === undefined ? (
        problem ? <FolderProblem problem={problem} checks onAgain={() => void again()} /> : reading ? <FolderReading name={name} /> : null
      ) : (
        <FlatList
          key={grid ? "grid" : "list"}
          {...scroll}
          data={shown}
          extraData={picked}
          numColumns={grid ? 2 : 1}
          keyExtractor={(file) => file.path}
          columnWrapperClassName={grid ? "px-2.5" : undefined}
          className="flex-1"
          contentContainerStyle={{ flexGrow: 1, paddingBottom: bottom + 18 }}
          keyboardShouldPersistTaps="handled"
          keyboardDismissMode={keyboardDismissMode}
          initialNumToRender={16}
          windowSize={9}
          ListHeaderComponent={header}
          ListEmptyComponent={nothing}
          ListFooterComponent={
            coming && !search ? (
              <View className="h-11 items-center justify-center">
                <Spinner label="Reading the rest" />
              </View>
            ) : undefined
          }
          renderItem={({ item }) => (
            <FileItem
              file={item}
              source={source}
              grid={grid}
              where={search && place.kind !== "photos" ? whereOf(place, item) : undefined}
              selected={picked?.has(item.path)}
              onPress={press}
              onLongPress={hold}
            />
          )}
        />
      ))}
      <CopyRows last={!chosen.length} />
      {chosen.length ? <PickedBar at={at} files={chosen} onAct={(what) => act(what, chosen)} /> : null}
      <ActionSheet
        open={sheet === "above"}
        onClose={() => setSheet(undefined)}
        label="Folders above this one"
        rows={[{ name: place.name }, ...trail.slice(0, -1)].map((step, index) => ({
          label: step.name,
          icon: Folder,
          onPress: () => navigation.pop(trail.length - index),
        })).reverse()}
      />
      <ActionSheet open={sheet === "add"} onClose={() => setSheet(undefined)} label={`Add to ${name}`} rows={adds} />
      <NameSheet
        key={sheet === "folder" ? "open" : "closed"}
        open={sheet === "folder"}
        onClose={() => setSheet(undefined)}
        title="New folder"
        confirm="Create"
        name={freeName("untitled folder", new Set(files?.map((file) => file.name)), true)}
        folder
        onName={async (next) => {
          await source.createFolder?.(path, next);
          changed(place.id);
        }}
      />
      <ActionSheet
        open={sheet === "more"}
        onClose={() => setSheet(undefined)}
        label={name}
        rows={[
          ...(usable && shown.length ? [{ label: "Select several", icon: CircleCheck, onPress: () => setPicked(new Set()) }] : []),
          { label: "Read again", icon: RotateCw, onPress: () => void again() },
          ...(usable && place.kind !== "photos"
            ? [{ label: "Filter by kind", icon: ListFilter, detail: kinds.length ? "On" : undefined, onPress: () => afterSheet(() => setSheet("kinds")) }]
            : []),
          ...(isComputer(source) && trail.length ? [{ label: pinWord(pinned), icon: pinned ? PinOff : Pin, onPress: togglePin }] : []),
          ...(trashed && usable ? [{ label: `Put back ${trashed.what}`, icon: Undo2, onPress: trashed.act }] : []),
          ...(isComputer(source) && usable ? [{ label: "Show hidden files", icon: Eye, selected: hidden, many: true, onPress: () => setView(place.id, { hidden: !hidden }) }] : []),
          // Photos doesn't say how large its files are.
          ...(usable
            ? sorts
                .filter(({ value }) => value !== "size" || place.kind !== "photos")
                .map(({ value, label }) => ({ label, selected: value === sort, onPress: () => setView(place.id, { sort: value }) }))
            : []),
          ...(place.kind === "photos" && access.photos === "some" ? [{ label: "Choose more photos", icon: Images, onPress: () => afterSheet(() => attempt(access.choosePhotos)) }] : []),
          ...(place.kind === "picked"
            ? [{ label: "Remove from Files", icon: Unplug, onPress: () => void attempt(() => access.forget(place).then(() => (forgetViews((id) => id === place.id), navigation.pop(trail.length + 1)))) }]
            : []),
        ]}
      />
      <KindSheet open={sheet === "kinds"} onClose={() => setSheet(undefined)} kinds={kinds} onKinds={setKinds} />
      {clashSheet}
      {held ? (
        <FileSheets
          at={at}
          files={held.files}
          step={held.step}
          onStep={(step) => setHeld({ ...held, step })}
          onAct={(what) => act(what, held.files)}
          onRemoved={() => setPicked(undefined)}
        />
      ) : null}
    </View>
  );
}

const barActs: { act: FilesAct; label: string; icon: typeof Copy; danger?: boolean }[] = [
  { act: "copy", label: "Copy to", icon: Copy },
  { act: "move", label: "Move to", icon: FolderInput },
  { act: "save", label: "Save", icon: ArrowDownToLine },
  { act: "share", label: "Share", icon: Share },
  { act: "remove", label: "Trash", icon: Trash2, danger: true },
];

function PickedBar({ at, files, onAct }: { at: OpenPlace; files: readonly PhoneFile[]; onAct: (act: FilesAct) => void }) {
  const can = actsFor(at, files);
  return (
    <ActionBar
      label="Selected files"
      actions={barActs
        .filter(({ act }) => can.has(act))
        .map(({ act, label, ...look }) => ({ ...look, label: act === "remove" && removeWord(at) === "Delete" ? "Delete" : label, onPress: () => onAct(act) }))}
    />
  );
}
