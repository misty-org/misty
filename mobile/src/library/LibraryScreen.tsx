import {
  BottomSheet,
  Button,
  ButtonPair,
  EmptyState,
  Icon,
  IconButton,
  Notice,
  OptionRow,
  PageTitle,
  PropertyChip,
  SearchField,
  SectionHeading,
  Spinner,
  useTabBarRoom,
  useWhenConnectionBack,
} from "@misty/ui-native";
import { fileKindNames, type FileKind } from "@misty/work/files/file_kinds";
import { libraryMatches, librarySorts, libraryUpdatedFilters, sortArtifacts, updatedSince, type LibraryUpdatedFilter } from "@misty/work/files/library_list";
import { useNavigation } from "@react-navigation/native";
import { FileArchive, LayoutGrid, List, ListFilter, UsersRound } from "lucide-react-native";
import { useEffect, useMemo, useRef, useState } from "react";
import { FlatList, ScrollView, View, type FlatList as FlatListInstance } from "react-native";
import { useChats } from "@/model/chat_store";
import { changedAt, latest, useLibrary } from "@/model/library_store";
import type { LibraryFile } from "@/model/library_types";
import { useTasks } from "@/model/task_store";
import { useOpened } from "@/shell/opened";
import type { PagesNavigation } from "@/shell/pages";
import { FileRow, FileTile } from "./FileRow";
import { FileSheets, type FileStep } from "./FileSheets";
import { kindOf } from "./kinds";
import { LibraryZipSheet } from "./LibraryZipSheet";
import { useLibraryRights } from "./rights";

const listed = (file: LibraryFile) => ({ file, name: file.name, mime: file.mime ?? "", size: latest(file).size, updated_at: new Date(changedAt(file)).toISOString() });
const kindOrder = Object.keys(fileKindNames) as FileKind[];

/** The open Space's files: the ones that moved last as pictures, then all of them. */
export function LibraryScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const opened = useOpened();
  const isOpen = (file: LibraryFile) => opened.is("File", { id: file.id });
  const { spaces, spaceId, openSpace } = useChats();
  const { files, layout, sort, direction, problem, loadingSpaceId, setLayout, setSort, load } = useLibrary();
  const projects = useTasks((state) => state.projects);
  const { canWrite } = useLibraryRights(spaceId);
  const [query, setQuery] = useState("");
  const [kinds, setKinds] = useState<FileKind[]>([]);
  const [updated, setUpdated] = useState<LibraryUpdatedFilter>("all");
  const [project, setProject] = useState("all");
  const [sheet, setSheet] = useState<"space" | "view" | "zip">();
  const [held, setHeld] = useState<{ id: string; step?: FileStep }>();
  const [trouble, setTrouble] = useState<string>();
  const list = useRef<FlatListInstance>(null);
  const room = useTabBarRoom();

  useEffect(() => {
    if (spaceId) void load(spaceId);
  }, [load, spaceId]);
  useWhenConnectionBack(problem && spaceId ? () => void load(spaceId) : undefined);

  useEffect(() => {
    list.current?.scrollToOffset({ offset: 0 });
  }, [returns, spaceId]);

  const clear = () => {
    setKinds([]);
    setUpdated("all");
    setProject("all");
  };
  // Another Space has other kinds and projects.
  const [inSpace, setInSpace] = useState(spaceId);
  if (inSpace !== spaceId) {
    setInSpace(spaceId);
    clear();
    setQuery("");
    setTrouble(undefined);
  }

  const here = useMemo(() => sortArtifacts(files.filter((file) => file.spaceId === spaceId).map(listed), "updated", "asc"), [files, spaceId]);
  const kindsHere = kindOrder.filter((kind) => here.some(({ name }) => kindOf(name) === kind));
  const projectsHere = [...new Set(here.flatMap(({ file }) => file.projectId ?? []))];
  const needle = query.trim().toLocaleLowerCase();
  const shown = useMemo(() => {
    const since = updatedSince(updated, Date.now());
    const kept = here.filter(
      ({ file, ...item }) =>
        (!kinds.length || kinds.includes(kindOf(item.name))) &&
        (project === "all" || file.projectId === project) &&
        (since === null || changedAt(file) >= since) &&
        libraryMatches(item, needle),
    );
    return sortArtifacts(kept, sort, direction).map(({ file }) => file);
  }, [direction, here, kinds, needle, project, sort, updated]);

  const open = (file: LibraryFile) => navigation.navigate("File", { id: file.id });
  const hold = (file: LibraryFile) => setHeld({ id: file.id, step: "menu" });
  const heldFile = files.find((file) => file.id === held?.id);
  const grid = layout === "grid";
  const filtered = kinds.length > 0 || updated !== "all" || project !== "all";
  // With only a few files, a shelf of the last ones would say everything twice.
  const shelf = !filtered && !needle && here.length > 5;
  const picked = librarySorts.find((item) => item.value === sort) ?? librarySorts[0];
  const close = () => setSheet(undefined);
  return (
    <>
      <FlatList
        key={layout}
        ref={list}
        data={shown}
        numColumns={grid ? 2 : 1}
        keyExtractor={(file) => file.id}
        className="flex-1"
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode="on-drag"
        contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }}
        columnWrapperClassName={grid ? "px-2.5" : undefined}
        ListHeaderComponent={
          <>
            <PageTitle
              title="Library"
              onPress={() => setSheet("space")}
              actions={
                <>
                  {here.length ? <IconButton label="Download files as ZIP" icon={FileArchive} onPress={() => setSheet("zip")} /> : null}
                  <IconButton label={grid ? "Show as a list" : "Show as pictures"} icon={grid ? List : LayoutGrid} onPress={() => setLayout(grid ? "list" : "grid")} />
                  <IconButton label="Sort and filter" icon={ListFilter} active={filtered || sort !== "updated" || direction !== "asc"} onPress={() => setSheet("view")} />
                </>
              }
            />
            {here.length ? <SearchField label="Search the library" value={query} onChangeText={setQuery} className="mx-3 mt-1" /> : null}
            {trouble ? <Notice tone="error" className="mx-3 mt-2" message={trouble} action={{ label: "Dismiss", onPress: () => setTrouble(undefined) }} /> : null}
            {problem ? (
              <Notice
                tone="error"
                className="mx-3 mt-2"
                message={problem}
                action={spaceId ? { label: "Try again", onPress: () => void load(spaceId) } : undefined}
              />
            ) : null}
            {shelf ? (
              <>
                <SectionHeading title="Recent" />
                <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerClassName="px-2.5 pt-0.5">
                  {here.slice(0, 6).map(({ file }) => (
                    <FileTile key={file.id} file={file} className="w-40" active={isOpen(file)} onPress={() => open(file)} onLongPress={() => hold(file)} />
                  ))}
                </ScrollView>
              </>
            ) : null}
            {shown.length ? <SectionHeading title={spaces.find((space) => space.id === spaceId)?.name ?? "Files"} count={shown.length} /> : null}
          </>
        }
        ListEmptyComponent={
          here.length ? (
            <EmptyState title="No items match" line="Try another search or filter." action={filtered ? { label: "Clear filters", onPress: clear } : undefined} />
          ) : loadingSpaceId === spaceId ? (
            <View className="items-center pt-16"><Spinner label="Loading the library" /></View>
          ) : problem ? undefined : (
            <EmptyState title="Nothing in your library yet" action={canWrite ? { label: "Add a file", onPress: onNew } : undefined} />
          )
        }
        renderItem={({ item }) =>
          grid ? (
            <FileTile file={item} className="w-1/2" active={isOpen(item)} onPress={() => open(item)} onLongPress={() => hold(item)} />
          ) : (
            <FileRow file={item} active={isOpen(item)} onPress={() => open(item)} onLongPress={() => hold(item)} />
          )
        }
      />
      <BottomSheet
        open={sheet === "space"}
        onClose={close}
        label="Space"
        footer={<Button size="lg" variant="secondary" label="Cancel" onPress={close} className="mx-3 mt-2" />}
      >
        {spaces.map((space) => (
          <OptionRow
            key={space.id}
            label={space.name}
            mark={<Icon icon={UsersRound} color="cream-muted" />}
            detail={String(files.filter((file) => file.spaceId === space.id).length)}
            selected={space.id === spaceId}
            onPress={() => {
              close();
              openSpace(space.id);
            }}
          />
        ))}
      </BottomSheet>
      <BottomSheet
        open={sheet === "view"}
        onClose={close}
        label="Sort and filter"
        footer={
          <ButtonPair className="px-3 pt-3">
            <Button size="lg" variant="quiet" label="Clear filters" disabled={!filtered} onPress={clear} />
            <Button size="lg" variant="primary" label="Done" onPress={close} />
          </ButtonPair>
        }
      >
        <Chips title="Sort by" value={sort} options={librarySorts} onPick={(value) => setSort(value, "asc")} />
        <Chips
          title="Order"
          value={direction}
          options={[{ value: "asc", label: picked.directions[0] }, { value: "desc", label: picked.directions[1] }]}
          onPick={(value) => setSort(sort, value)}
        />
        <SectionHeading title="Type" />
        <View className="flex-row flex-wrap gap-1.5 px-4 pb-2">
          <PropertyChip label="Type" value="All types" selected={!kinds.length} onPress={() => setKinds([])} />
          {kindsHere.map((kind) => (
            <PropertyChip
              key={kind}
              label="Type"
              value={fileKindNames[kind]}
              selected={kinds.includes(kind)}
              onPress={() => setKinds(kinds.includes(kind) ? kinds.filter((item) => item !== kind) : [...kinds, kind])}
            />
          ))}
        </View>
        <Chips title="Updated" value={updated} options={libraryUpdatedFilters} onPick={setUpdated} />
        {projectsHere.length || project !== "all" ? (
          <Chips
            title="Project"
            value={project}
            options={[{ value: "all", label: "Every project" }, ...projectsHere.map((id) => ({ value: id, label: projects.find((item) => item.id === id)?.name ?? "A project" }))]}
            onPick={setProject}
          />
        ) : null}
      </BottomSheet>
      <LibraryZipSheet files={here.map(({ file }) => file)} open={sheet === "zip"} onClose={close} />
      {heldFile ? <FileSheets file={heldFile} step={held?.step} onStep={(step) => setHeld({ id: heldFile.id, step })} onProblem={setTrouble} /> : null}
    </>
  );
}

/** One choice of a few, as chips under what they are about. */
function Chips<Value extends string>({ title, value, options, onPick }: { title: string; value: Value; options: readonly { value: Value; label: string }[]; onPick: (value: Value) => void }) {
  return (
    <>
      <SectionHeading title={title} />
      <View className="flex-row flex-wrap gap-1.5 px-4 pb-2">
        {options.map((option) => (
          <PropertyChip key={option.value} label={title} value={option.label} selected={option.value === value} onPress={() => onPick(option.value)} />
        ))}
      </View>
    </>
  );
}
