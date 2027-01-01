import {
  ChoiceGroup,
  EmptyState,
  Icon,
  IconButton,
  NavRow,
  Notice,
  PageTitle,
  SearchField,
  SectionHeading,
  Spinner,
  useTabBarRoom,
  useWhenConnectionBack,
} from "@misty-ui/mobile";
import { libraryMatches } from "@misty/core/files/libraryList";
import { useShallow } from "zustand/react/shallow";
import { useNavigation } from "@react-navigation/native";
import { FileArchive, LayoutGrid, List, Trash2 } from "lucide-react-native";
import { useEffect, useMemo, useRef, useState } from "react";
import { FlatList, View, type FlatList as FlatListInstance } from "react-native";
import { useChats } from "@/state/chatStore";
import { useLibrary } from "@/state/libraryStore";
import type { LibraryFile } from "@/state/libraryTypes";
import { AgentRulesButton } from "@/features/account/permissions/AgentRulesButton";
import { useOpened } from "@/app/shell/opened";
import type { PagesNavigation } from "@/app/shell/pages";
import { FileRow, FileTile } from "./FileRow";
import { FileSheets, type FileStep } from "./FileSheets";
import { LibraryZipSheet } from "./LibraryZipSheet";
import { useLibraryRights } from "./rights";
import { shelfOf } from "./shelf";
import { TrashSheet } from "./TrashSheet";

const seenBy = [
  { value: "all", label: "All" },
  { value: "private", label: "Private" },
  { value: "shared", label: "Shared" },
] as const;
type Seen = (typeof seenBy)[number]["value"];

type Listed =
  | { key: string; heading: string; count: number }
  | { key: string; tiles: LibraryFile[] }
  | { key: string; file: LibraryFile; inside?: boolean };

/** Two beside each other. */
const pairs = (files: LibraryFile[]): Listed[] =>
  files.flatMap((file, at) =>
    at % 2 ? [] : [{ key: `tiles-${file.id}`, tiles: files.slice(at, at + 2) }],
  );

/** The open Space's Library: its notebooks, and then the pages in none. */
export function LibraryScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const opened = useOpened();
  const spaceId = useChats((state) => state.spaceId);
  const { files, layout, unfolded, problem, loadingSpaceId, setLayout, unfold, load } = useLibrary(
    useShallow((state) => ({
      files: state.files,
      layout: state.layout,
      unfolded: state.unfolded,
      problem: state.problem,
      loadingSpaceId: state.loadingSpaceId,
      setLayout: state.setLayout,
      unfold: state.unfold,
      load: state.load,
    })),
  );
  const { canWrite } = useLibraryRights(spaceId);
  const [query, setQuery] = useState("");
  const [seen, setSeen] = useState<Seen>("all");
  const [sheet, setSheet] = useState<"zip" | "trash">();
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
  }, [returns]);

  const here = useMemo(() => files.filter((file) => file.spaceId === spaceId), [files, spaceId]);
  const shelf = useMemo(() => shelfOf(here), [here]);
  const needle = query.trim().toLocaleLowerCase();
  const grid = layout === "grid";
  const rows = useMemo<Listed[]>(() => {
    const fits = (file: LibraryFile) =>
      seen === "all" || (seen === "shared") === (file.open === true);
    const shown = (all: LibraryFile[]): Listed[] =>
      grid ? pairs(all) : all.map((file) => ({ key: file.id, file }));
    if (needle)
      return shown(
        [
          ...shelf.notebooks,
          ...shelf.loose,
          ...shelf.notebooks.flatMap((book) => shelf.pagesIn(book.id)),
        ].filter(
          (file) =>
            fits(file) && libraryMatches({ name: file.name, mime: file.mime ?? "" }, needle),
        ),
      );
    // A private page in a shared notebook is found through its notebook.
    const books = shelf.notebooks.filter((book) => fits(book) || shelf.pagesIn(book.id).some(fits));
    const loose = shelf.loose.filter(fits);
    const inBooks = grid
      ? pairs(books)
      : books.flatMap((file): Listed[] => [
          { key: file.id, file },
          ...(unfolded[file.id]
            ? shelf
                .pagesIn(file.id)
                .filter(fits)
                .map((page) => ({ key: page.id, file: page, inside: true }))
            : []),
        ]);
    return [
      ...(books.length
        ? [{ key: "notebooks", heading: "Notebooks", count: books.length }, ...inBooks]
        : []),
      ...(loose.length
        ? [{ key: "pages", heading: "Notes", count: loose.length }, ...shown(loose)]
        : []),
    ];
  }, [grid, needle, seen, shelf, unfolded]);

  const row = (file: LibraryFile) => ({
    file,
    pages: file.notebook ? shelf.pagesIn(file.id).length : undefined,
    active: opened.is("File", { id: file.id }),
    onPress: () => navigation.navigate("File", { id: file.id }),
    onLongPress: () => setHeld({ id: file.id, step: "menu" }),
  });
  const heldFile = files.find((file) => file.id === held?.id);
  const close = () => setSheet(undefined);
  return (
    <>
      <FlatList
        ref={list}
        data={rows}
        keyExtractor={(item) => item.key}
        className="flex-1"
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode="on-drag"
        contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }}
        ListHeaderComponent={
          <>
            <PageTitle
              title="Library"
              actions={
                <>
                  <AgentRulesButton page="library" />
                  {here.length ? (
                    <IconButton
                      label="Download files as ZIP"
                      icon={FileArchive}
                      onPress={() => setSheet("zip")}
                    />
                  ) : null}
                  <IconButton
                    label={grid ? "Show as a list" : "Show as cards"}
                    icon={grid ? List : LayoutGrid}
                    onPress={() => setLayout(grid ? "list" : "grid")}
                  />
                </>
              }
            />
            {here.length ? (
              <>
                <SearchField
                  label="Search the library"
                  value={query}
                  onChangeText={setQuery}
                  className="mx-3 mt-1"
                />
                <View className="mx-3 mt-2">
                  <ChoiceGroup
                    label="Who can see it"
                    value={seen}
                    options={seenBy}
                    onChange={setSeen}
                  />
                </View>
              </>
            ) : null}
            {trouble ? (
              <Notice
                tone="error"
                className="mx-3 mt-2"
                message={trouble}
                action={{ label: "Dismiss", onPress: () => setTrouble(undefined) }}
              />
            ) : null}
            {problem ? (
              <Notice
                tone="error"
                className="mx-3 mt-2"
                message={problem}
                action={
                  spaceId ? { label: "Try again", onPress: () => void load(spaceId) } : undefined
                }
              />
            ) : null}
          </>
        }
        ListEmptyComponent={
          here.length ? (
            needle ? (
              <EmptyState title={`Nothing matches “${query.trim()}”`} />
            ) : (
              <EmptyState
                title={seen === "private" ? "Nothing here is only yours" : "Nothing is shared yet"}
              />
            )
          ) : loadingSpaceId === spaceId ? (
            <View className="items-center pt-16">
              <Spinner label="Loading the library" />
            </View>
          ) : problem ? undefined : (
            <EmptyState
              title="Nothing in your library yet"
              line="Start with a notebook, or with a single note."
              action={canWrite ? { label: "New", onPress: onNew } : undefined}
            />
          )
        }
        ListFooterComponent={
          needle ? undefined : (
            <View className="pt-4">
              <NavRow
                mark={<Icon icon={Trash2} color="cream-muted" />}
                label="Trash"
                onPress={() => setSheet("trash")}
              />
            </View>
          )
        }
        renderItem={({ item }) => {
          if ("heading" in item) return <SectionHeading title={item.heading} count={item.count} />;
          if ("tiles" in item)
            return (
              <View className="flex-row px-2.5">
                {item.tiles.map((file: LibraryFile) => (
                  <FileTile key={file.id} className="w-1/2" {...row(file)} />
                ))}
              </View>
            );
          const { file } = item;
          return (
            <FileRow
              {...row(file)}
              inside={item.inside}
              unfolded={unfolded[file.id]}
              onUnfold={
                file.notebook && !needle ? () => unfold(file.id, !unfolded[file.id]) : undefined
              }
            />
          );
        }}
      />
      <LibraryZipSheet files={here} open={sheet === "zip"} onClose={close} />
      <TrashSheet spaceId={spaceId} open={sheet === "trash"} onClose={close} />
      {heldFile ? (
        <FileSheets
          file={heldFile}
          step={held?.step}
          onStep={(step) => setHeld({ id: heldFile.id, step })}
          onProblem={setTrouble}
        />
      ) : null}
    </>
  );
}
