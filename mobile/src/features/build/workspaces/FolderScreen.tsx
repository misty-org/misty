import { folderOf, inFolder, nameOf, type WorkspaceEntry } from "@misty/core/files/workspaceFiles";
import {
  ActionSheet,
  EmptyState,
  ExplorerRow,
  IconButton,
  Notice,
  SearchField,
  SectionHeading,
  Spinner,
  SwipeRow,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { Copy, CopyPlus, FilePlus2, FolderPlus, Pencil, Plus, Trash2 } from "lucide-react-native";
import { useDeferredValue, useEffect, useState } from "react";
import { FlatList, View } from "react-native";
import { askWorkspace, useAsked } from "@/state/asked";
import { kindOf } from "@/features/library/kinds";
import { AskedPage, useWorkspace } from "@/features/build/repository/AskedPage";
import type { Pages } from "@/app/shell/pages";
import { FolderSheets, type FolderStep } from "./FolderSheets";

/** The words, once typing has paused, so a computer isn't asked for every letter. */
function useSettled(words: string) {
  const [settled, setSettled] = useState(words);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(words), words ? 250 : 0);
    return () => clearTimeout(timer);
  }, [words]);
  return settled;
}

/** One folder of a workspace, read from its computer. Its search looks through the whole workspace. */
export function FolderScreen({ route, navigation }: NativeStackScreenProps<Pages, "Folder">) {
  const { workspaceId, path } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const [query, setQuery] = useState("");
  const [step, setStep] = useState<FolderStep>();
  const [refreshing, setRefreshing] = useState(false);
  const asked = useAsked(computer?.id, "workspace.files.list", { workspace: workspaceId, path });
  const words = useSettled(query.trim());
  const open = (entry: { path: string; isDir: boolean; line?: number }) =>
    entry.isDir
      ? navigation.push("Folder", { workspaceId, path: entry.path })
      : navigation.navigate("WorkspaceFile", { workspaceId, path: entry.path, line: entry.line });
  return (
    <AskedPage
      title={nameOf(path) || "Files"}
      line={folderOf(path) || where}
      onBack={navigation.goBack}
      label="Reading the folder"
      computer={computer}
      asked={asked}
      actions={
        <IconButton label="New file or folder" icon={Plus} onPress={() => setStep({ do: "new" })} />
      }
      over={
        asked.answer ? (
          <SearchField
            label="Search this workspace"
            value={query}
            onChangeText={setQuery}
            className="mx-3 mt-3 mb-1"
          />
        ) : null
      }
    >
      {({ entries }) =>
        query.trim() ? (
          <Found
            workspaceId={workspaceId}
            computerId={computer?.id}
            words={words}
            waiting={words !== query.trim()}
            onOpen={open}
          />
        ) : (
          <>
            <FlatList
              data={entries}
              keyExtractor={(entry) => entry.name}
              className="flex-1"
              contentContainerClassName="grow pt-1 pb-10"
              keyboardShouldPersistTaps="handled"
              refreshing={refreshing}
              onRefresh={() => {
                setRefreshing(true);
                void asked.reload().finally(() => setRefreshing(false));
              }}
              ListEmptyComponent={
                <EmptyState
                  title="This folder is empty"
                  action={{ label: "New file", onPress: () => setStep({ do: "createFile" }) }}
                />
              }
              renderItem={({ item: entry }) => (
                <SwipeRow
                  actions={
                    entry.revision
                      ? [
                          {
                            label: "Trash",
                            icon: Trash2,
                            danger: true,
                            onPress: () => setStep({ do: "trash", entry }),
                          },
                          {
                            label: "Rename",
                            icon: Pencil,
                            onPress: () => setStep({ do: "rename", entry }),
                          },
                        ]
                      : []
                  }
                >
                  {(rowActions) => (
                    <ExplorerRow
                      {...rowActions}
                      name={entry.name}
                      kind={entry.isDir ? undefined : kindOf(entry.name)}
                      ignored={entry.ignored}
                      onPress={() => open({ path: inFolder(path, entry.name), isDir: entry.isDir })}
                      onLongPress={() => setStep({ do: "menu", entry })}
                    />
                  )}
                </SwipeRow>
              )}
            />
            <Menu path={path} step={step} onStep={setStep} />
            <FolderSheets
              folder={path}
              step={step}
              onStep={setStep}
              onChange={(change) => askWorkspace(workspaceId, "workspace.files.change", { change })}
              onMade={(made) => navigation.navigate("WorkspaceFile", { workspaceId, path: made })}
            />
          </>
        )
      }
    </AskedPage>
  );
}

function Menu({
  path,
  step,
  onStep,
}: {
  path: string;
  step?: FolderStep;
  onStep: (step?: FolderStep) => void;
}) {
  // The sheet keeps what it was opened for while it leaves.
  const [entry, setEntry] = useState<WorkspaceEntry>();
  if (step?.do === "menu" && step.entry !== entry) setEntry(step.entry);
  return (
    <>
      <ActionSheet
        open={step?.do === "new"}
        onClose={() => onStep(undefined)}
        label="New"
        rows={[
          { label: "New file", icon: FilePlus2, onPress: () => onStep({ do: "createFile" }) },
          { label: "New folder", icon: FolderPlus, onPress: () => onStep({ do: "createFolder" }) },
        ]}
      />
      <ActionSheet
        open={step?.do === "menu"}
        onClose={() => onStep(undefined)}
        label={entry?.name ?? ""}
        rows={
          entry
            ? [
                {
                  label: "Copy path",
                  icon: Copy,
                  onPress: () => void Clipboard.setStringAsync(inFolder(path, entry.name)),
                },
                ...(entry.revision
                  ? [
                      {
                        label: "Rename",
                        icon: Pencil,
                        onPress: () => onStep({ do: "rename", entry }),
                      },
                      {
                        label: "Duplicate",
                        icon: CopyPlus,
                        onPress: () => onStep({ do: "duplicate", entry }),
                      },
                      {
                        label: "Move to Trash",
                        icon: Trash2,
                        danger: true,
                        onPress: () => onStep({ do: "trash", entry }),
                      },
                    ]
                  : []),
              ]
            : []
        }
      />
    </>
  );
}

type Row =
  | { heading: string; count: number }
  | {
      path: string;
      isDir: boolean;
      line?: number;
      text?: string;
      same?: boolean;
      highlight?: [number, number];
    };

function Found({
  workspaceId,
  computerId,
  words,
  waiting,
  onOpen,
}: {
  workspaceId: string;
  computerId?: string;
  words: string;
  waiting: boolean;
  onOpen: (entry: { path: string; isDir: boolean; line?: number }) => void;
}) {
  const args = words ? { workspace: workspaceId, query: words } : undefined;
  const names = useAsked(computerId, "workspace.files.find", args);
  // One letter is in nearly every line of every file.
  const texts = useAsked(computerId, "workspace.files.search", words.length > 1 ? args : undefined);
  const files = names.answer?.files ?? [];
  const hits = texts.answer?.hits ?? [];
  const rows = useDeferredValue<Row[]>([
    ...(files.length ? [{ heading: "Files", count: files.length }, ...files] : []),
    ...(hits.length
      ? [
          { heading: "In files", count: hits.length },
          ...hits.map((hit, at) => ({
            ...hit,
            isDir: false,
            same: hits[at - 1]?.path === hit.path,
          })),
        ]
      : []),
  ]);
  const reading = waiting || !words || names.loading || (words.length > 1 && texts.loading);
  const problem = names.problem ?? texts.problem;
  if (!rows.length && reading)
    return (
      <View className="flex-1 items-center justify-center">
        <Spinner label="Searching" size="leading" />
      </View>
    );
  return (
    <FlatList
      data={rows}
      keyExtractor={(row, at) =>
        "heading" in row ? row.heading : `${row.path}:${row.line ?? ""}:${at}`
      }
      className="flex-1"
      contentContainerClassName="grow pb-10"
      keyboardDismissMode="on-drag"
      keyboardShouldPersistTaps="handled"
      ListHeaderComponent={
        problem ? <Notice tone="error" message={problem} className="mx-3 mt-2" /> : undefined
      }
      ListEmptyComponent={problem ? undefined : <EmptyState title="Nothing found" />}
      ListFooterComponent={
        texts.answer?.more ? (
          <Text size="meta" tone="muted" className="px-4 pt-3">
            There is more. Type more words to narrow it.
          </Text>
        ) : undefined
      }
      renderItem={({ item: row }) =>
        "heading" in row ? (
          <SectionHeading title={row.heading} count={row.count} />
        ) : (
          <ExplorerRow
            name={nameOf(row.path)}
            kind={row.isDir ? undefined : kindOf(row.path)}
            folder={folderOf(row.path)}
            same={row.same}
            found={
              row.line
                ? { line: row.line, text: row.text ?? "", highlight: row.highlight }
                : undefined
            }
            onPress={() => onOpen(row)}
          />
        )
      }
    />
  );
}
