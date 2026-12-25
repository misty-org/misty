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
import { ArrowDownUp, CalendarDays, CircleCheck, Copy, Ellipsis, Eye, FileUp, Folder, FolderInput, FolderPlus, Images, LayoutGrid, List, ListFilter, MapPin, Pin, PinOff, Plus, RotateCw, Search, Settings2, Share, Trash2, Undo2, Unplug, Wrench } from "lucide-react-native";
import { useCallback, useMemo, useState } from "react";
import { FlatList, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useBack } from "@/shell/back";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { phoneWord } from "@/shell/this_phone";
import { useClashes } from "./ClashSheet";
import { isComputer } from "./computer_source";
import { dropPicked, pickFiles, startAdding } from "./copies";
import { CopyRows } from "./CopyRows";
import { DriveIcon, FileItem, PlaceIcon } from "./FileItem";
import { useFilePlaces, usePlaceAt } from "./file_places";
import { useFiles, useView } from "./files_store";
import { actsFor, FileSheets, isStep, NameSheet, pinWord, removeWord, type FilesAct, type FilesStep } from "./FileSheets";
import { everything, folderAbove, freeName, namesWith, narrows, passes, sorted, type FilesSort, type Step } from "./file_words";
import { FilterChips, FilterSheet } from "./FilterSheet";
import { FolderProblem, FolderReading, photosClosed, SomePhotos } from "./FolderState";
import { allTags, forgetKept, useKept, type Tag } from "./kept_items";
import { usePin } from "./pins";
import { removeAsked, usePutBack } from "./removing";
import { isFar, wasStopped, type FilePlace, type OpenPlace, type PhoneFile } from "./source";
import { toolsFor, type ToolAct } from "./ToolSheet";
import { folderAt } from "./tools/walk";
import { forgetTransfers } from "./transfers";
import { openPlaced, useFileActs } from "./use_file_acts";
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

/** Forgets how a folder from another app was shown and arranged, once it is taken out of Files. */
function forgetPlace(id: string) {
  const isIt = (placeId: string) => placeId === id;
  useFiles.getState().forgetViews(isIt);
  forgetKept(isIt);
  forgetTransfers(isIt);
}

type Sheet = "above" | "add" | "folder" | "filter" | "more";

function FolderPage({ at, trail, find = "" }: { at: OpenPlace; trail: readonly Step[]; find?: string }) {
  const { place, source } = at;
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const access = useFilePlaces();
  const { setView, changed } = useFiles.getState();
  const { layout, sort, hidden } = useView(place);
  const trashed = usePutBack(place.id);
  const path = trail.at(-1)?.path ?? place.root;
  const name = trail.at(-1)?.name ?? place.name;
  const { files, problem, reading, coming, pulled, again } = useFolder(place, source, path);
  const { pinned, toggle: togglePin } = usePin(place.id, { path, name });
  const { askThen, clashSheet } = useClashes();
  const { act: actOn, clashSheet: actClashes } = useFileActs();
  const [words, setWords] = useState(find);
  const asked = words.trim();
  // Typing narrows this folder. The rest of the place is looked through only when the person says so.
  const [everywhere, setEverywhere] = useState(Boolean(find));
  const search = useFind(source, everywhere ? asked : "");
  const [narrowed, setNarrowed] = useState(everything);
  const narrow = narrows(narrowed);
  /** What "Today" is counted from. */
  const [opened] = useState(Date.now);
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
  // What was arranged on this phone, by path, so a row doesn't look through all of it.
  const { starred, tagged } = useKept();
  const stars = useMemo(() => new Set(starred.filter(({ placeId }) => placeId === place.id).map(({ file }) => file.path)), [place.id, starred]);
  const labels = useMemo(() => new Map(tagged.filter(({ placeId }) => placeId === place.id).map(({ file, tags }) => [file.path, tags])), [place.id, tagged]);
  const shown = useMemo(() => {
    const matches = searching ? () => true : namesWith(asked);
    return (searching ? (found ?? []) : all).filter((file) => matches(file.name) && passes(file, narrowed, [...(file.tags ?? []), ...(labels.get(file.path) ?? [])], opened));
  }, [all, asked, found, labels, narrowed, opened, searching]);
  const tags = useMemo((): Tag[] => {
    const own = new Map<string, Tag>(allTags({ tagged: tagged.filter(({ placeId }) => placeId === place.id) }).map((tag) => [tag.name, tag]));
    for (const file of all) for (const tag of file.tags ?? []) if (!own.has(tag.name)) own.set(tag.name, tag);
    return [...own.values()];
  }, [all, place.id, tagged]);
  const chosen = useMemo(() => (picked ? shown.filter((file) => picked.has(file.path)) : []), [picked, shown]);

  const openFile = useCallback((file: PhoneFile) => openPlaced(navigation, { place, source }, file, trail), [navigation, place, source, trail]);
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

  const act = (what: FilesAct | ToolAct | "menu", on: PhoneFile[]) => {
    if (!on[0]) return;
    if (what === "remove" && source.phoneAsks) return void removeAsked(at, on, () => setPicked(undefined));
    if (isStep(what)) return setHeld({ files: on, step: what });
    actOn(at, what, on, { trail });
    setPicked(undefined);
  };

  const closed = photosClosed(place, access.photos, () => void attempt(access.askForPhotos), trouble);
  const adds = [
    ...(source.createFolder ? [{ label: "New folder", icon: FolderPlus, onPress: () => afterSheet(() => setSheet("folder")) }] : []),
    ...(source.add
      ? [{
          label: `Add files from this ${phoneWord}`,
          icon: FileUp,
          onPress: () => afterSheet(() => attempt(async () => askThen(await pickFiles(), at, path, name, (goes) => startAdding(goes.files, at, path, name, goes.over), dropPicked))),
        }]
      : []),
  ];
  // The drives and folders a computer starts from that aren't already in its home folder.
  const started = isComputer(source) && !trail.length ? source.started() : undefined;
  const drives = started?.places.filter((item) => item.path !== started.home && folderAbove(item.path) !== started.home) ?? [];
  const usable = files !== undefined && !closed;
  // A computer starts in a folder whose path only it knows.
  const here = folderAt(path || started?.home || "", name);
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
      {narrow ? (
        <View className="px-3 py-1">
          <FilterChips narrowed={narrowed} onNarrowed={setNarrowed} />
        </View>
      ) : null}
      {asked && whole && shown.length ? <NavRow mark={<Icon icon={Search} color="cream-muted" />} {...whole} /> : null}
      {search ? <NavRow mark={<Icon icon={Folder} color="cream-muted" />} label={`Only look in ${name}`} onPress={() => setEverywhere(false)} /> : null}
      {drives.length && !asked && !narrow ? (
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
          message={asked || narrow ? "This folder holds more files than fit here, so some that match may be missing." : "This folder holds more files than fit here. Search everywhere to find the others."}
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
        action={narrow ? { label: "Show all files", onPress: () => setNarrowed(everything) } : { label: "Clear the search", onPress: () => type("") }}
      />
    )
  ) : files?.length && (asked || narrow) ? (
    <EmptyState
      title={asked ? "Nothing in this folder matches" : "Nothing here is like that"}
      action={narrow ? { label: "Show all files", onPress: () => setNarrowed(everything) } : (whole ?? { label: "Clear the search", onPress: () => type("") })}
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
              labels={labels.get(item.path)}
              starred={stars.has(item.path)}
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
          ...(usable ? [{ label: "Filter", icon: ListFilter, detail: narrow ? "On" : undefined, onPress: () => afterSheet(() => setSheet("filter")) }] : []),
          ...(usable && toolsFor(at, [here]).size ? [{ label: "Tools", icon: Wrench, onPress: () => afterSheet(() => setHeld({ files: [here], step: "tools" })) }] : []),
          ...(source.located && !trail.length
            ? [
                { label: "By date", icon: CalendarDays, onPress: () => afterSheet(() => navigation.navigate("FilesDates", { placeId: place.id })) },
                { label: "Map", icon: MapPin, onPress: () => afterSheet(() => navigation.navigate("FilesMap", { placeId: place.id })) },
              ]
            : []),
          ...(source.trash ? [{ label: "Trash", icon: Trash2, onPress: () => afterSheet(() => navigation.navigate("FilesTrash", { placeId: place.id })) }] : []),
          { label: "Transfers", icon: ArrowDownUp, onPress: () => afterSheet(() => navigation.navigate("FilesTransfers")) },
          ...(isFar(place) && trail.length ? [{ label: pinWord(pinned), icon: pinned ? PinOff : Pin, onPress: togglePin }] : []),
          ...(trashed && usable ? [{ label: `Put back ${trashed.what}`, icon: Undo2, onPress: trashed.act }] : []),
          ...(isFar(place) && usable ? [{ label: "Show hidden files", icon: Eye, selected: hidden, many: true, onPress: () => setView(place.id, { hidden: !hidden }) }] : []),
          // Photos doesn't say how large its files are.
          ...(usable
            ? sorts
                .filter(({ value }) => value !== "size" || place.kind !== "photos")
                .map(({ value, label }) => ({ label, selected: value === sort, onPress: () => setView(place.id, { sort: value }) }))
            : []),
          ...(place.kind === "photos" && access.photos === "some" ? [{ label: "Choose more photos", icon: Images, onPress: () => afterSheet(() => attempt(access.choosePhotos)) }] : []),
          ...(place.kind === "storage" ? [{ label: "Account settings", icon: Settings2, onPress: () => afterSheet(() => navigation.navigate("StorageAccounts")) }] : []),
          ...(place.kind === "picked"
            ? [{ label: "Remove from Files", icon: Unplug, onPress: () => void attempt(() => access.forget(place).then(() => (forgetPlace(place.id), navigation.pop(trail.length + 1)))) }]
            : []),
        ]}
      />
      <FilterSheet open={sheet === "filter"} onClose={() => setSheet(undefined)} narrowed={narrowed} onNarrowed={setNarrowed} tags={tags} sizes={place.kind !== "photos"} />
      {clashSheet}
      {actClashes}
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

const barActs: { act: FilesAct | "menu"; label: string; icon: typeof Copy; danger?: boolean }[] = [
  { act: "copy", label: "Copy to", icon: Copy },
  { act: "move", label: "Move to", icon: FolderInput },
  { act: "share", label: "Share", icon: Share },
  { act: "remove", label: "Trash", icon: Trash2, danger: true },
  { act: "menu", label: "More", icon: Ellipsis },
];

function PickedBar({ at, files, onAct }: { at: OpenPlace; files: readonly PhoneFile[]; onAct: (act: FilesAct | "menu") => void }) {
  const can = actsFor(at, files);
  return (
    <ActionBar
      label="Selected files"
      actions={barActs
        .filter(({ act }) => act === "menu" || can.has(act))
        .map(({ act, label, ...look }) => ({ ...look, label: act === "remove" && removeWord(at) === "Delete" ? "Delete" : label, onPress: () => onAct(act) }))}
    />
  );
}
