import {
  ActionSheet,
  afterSheet,
  ChatRow,
  ChoiceGroup,
  ConfirmSheet,
  EmptyState,
  FileKindMark,
  GroupRow,
  Notice,
  PageHeader,
  RowGroup,
  Spinner,
} from "@misty-ui/mobile";
import { artifactTypeLabel, formatArtifactDate } from "@misty/core/files/libraryList";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { Image } from "expo-image";
import { Eye, RotateCcw, Share, Trash2 } from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { ScrollView, StyleSheet, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Face } from "@/features/spaces/chats/Face";
import { useDoing } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import { useChats } from "@/state/chatStore";
import { changedAt, latest, useLibrary, versionCount } from "@/state/libraryStore";
import type { FileVersion, LibraryFile } from "@/state/libraryTypes";
import { useTasks } from "@/state/taskStore";
import { PlaceRuleRow } from "@/features/account/permissions/PlaceRuleRow";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { useCover } from "./contents";
import { shareFile } from "./FileSheets";
import { agoText, kindOf, sizeText, titleOf } from "./kinds";
import { useLibraryRights, useNamed } from "./rights";

type Tab = "details" | "activity";

/** What a Library file is, and every version of it with who saved it. */
export function FileDetailsScreen() {
  const navigation = useNavigation<PagesNavigation>();
  const { id, tab: first } = useRoute<RouteProp<Pages, "FileDetails">>().params;
  const file = useLibrary((state) => state.files.find((item) => item.id === id));
  const loadVersions = useLibrary((state) => state.loadVersions);
  const [tab, setTab] = useState<Tab>(first ?? "details");
  const [read, setRead] = useState(false);
  const [problem, setProblem] = useState<string>();
  const { bottom } = useSafeAreaInsets();
  const load = useCallback(() => {
    setProblem(undefined);
    loadVersions(id).then(
      () => setRead(true),
      (reason: unknown) => setProblem(reasonOf(reason)),
    );
  }, [id, loadVersions]);
  // Another version, or one less, is news about the activity.
  const now = file && `${file.currentVersion} ${file.versionCount} ${file.lastVersion}`;
  useEffect(() => {
    if (now) load();
  }, [load, now]);
  if (!file)
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="Details" onBack={navigation.goBack} />
        <EmptyState title="This file was deleted" />
      </View>
    );
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={titleOf(file.name)}
        leading={<FileKindMark bare kind={kindOf(file.name)} />}
        onBack={navigation.goBack}
      />
      <View className="px-4 py-2">
        <ChoiceGroup
          label="What to show"
          value={tab}
          onChange={setTab}
          options={[
            { value: "details", label: "Details" },
            { value: "activity", label: "Activity" },
          ]}
        />
      </View>
      <ScrollView className="flex-1" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
        {tab === "details" ? (
          <Details file={file} />
        ) : problem ? (
          <Notice
            tone="error"
            message={problem}
            action={{ label: "Try again", onPress: load }}
            className="mx-3 mt-2"
          />
        ) : read ? (
          <Activity file={file} />
        ) : (
          <View className="items-center pt-10">
            <Spinner label="Loading the activity" />
          </View>
        )}
      </ScrollView>
    </View>
  );
}

function Details({ file }: { file: LibraryFile }) {
  const cover = useCover(file);
  const maker = useNamed(file.createdBy);
  const team = useTasks((state) =>
    file.projectId ? state.teams.find((item) => item.id === file.projectId)?.name : undefined,
  );
  const facts: [string, string][] = [
    ["Type", artifactTypeLabel({ name: file.name, mime: file.mime ?? "" })],
    ["Size", sizeText(latest(file).size)],
    ["Versions", String(versionCount(file))],
    ["Who can see it", file.open ? "Everyone in the Space" : "Only you"],
    ["Made by", maker ?? "Someone in this Space"],
    ...(team ? [["Team", team] as [string, string]] : []),
    ["Updated", formatArtifactDate(new Date(changedAt(file)).toISOString())],
  ];
  return (
    <View className="gap-4 pt-2">
      {cover ? (
        <View className="mx-3 aspect-video overflow-hidden rounded-xl bg-row-hover">
          <Image
            source={cover}
            contentFit="cover"
            contentPosition="top"
            transition={160}
            style={StyleSheet.absoluteFill}
          />
        </View>
      ) : null}
      <RowGroup>
        {facts.map(([label, value]) => (
          <GroupRow key={label} label={label} value={value} />
        ))}
      </RowGroup>
      {file.open ? (
        <PlaceRuleRow
          spaceId={file.spaceId}
          kind="page"
          placeId={file.id}
          fallbackPlaceId={file.notebookId}
        />
      ) : null}
    </View>
  );
}

function Activity({ file }: { file: LibraryFile }) {
  const navigation = useNavigation<PagesNavigation>();
  const people = useChats((state) => state.people);
  const restore = useLibrary((state) => state.restore);
  const removeVersion = useLibrary((state) => state.removeVersion);
  const { canWrite, canDelete } = useLibraryRights(file.spaceId);
  const { doing, problem, setProblem, run } = useDoing();
  const [picked, setPicked] = useState<FileVersion>();
  const [open, setOpen] = useState<"menu" | "delete">();
  const now = latest(file).version;
  const first = file.versions[0]?.version;
  const close = () => setOpen(undefined);
  return (
    <>
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "Dismiss", onPress: () => setProblem(undefined) }}
          className="mx-3 mb-2"
        />
      ) : null}
      {[...file.versions].reverse().map((version) => {
        const person = people.find((item) => item.id === version.savedBy);
        const made = version.version === first && first === 1;
        return (
          <ChatRow
            key={version.version}
            face={
              <Face
                person={person ?? { id: version.savedBy, name: "Someone", presence: "offline" }}
              />
            }
            name={`${person?.name ?? "Someone"} ${made ? "made it" : "saved a new version"}`}
            line={`Version ${version.version}, ${sizeText(version.size)}${version.version === now ? ", current" : ""}`}
            when={agoText(version.at)}
            end={doing === String(version.version) ? <Spinner /> : undefined}
            onPress={() => {
              setPicked(version);
              setOpen("menu");
            }}
          />
        );
      })}
      {picked ? (
        <>
          <ActionSheet
            open={open === "menu"}
            onClose={close}
            label={`Version ${picked.version}`}
            rows={[
              {
                label: "Preview",
                icon: Eye,
                onPress: () =>
                  navigation.push(
                    "File",
                    picked.version === now
                      ? { id: file.id }
                      : { id: file.id, version: picked.version },
                  ),
              },
              {
                label: "Share a copy",
                icon: Share,
                onPress: () =>
                  afterSheet(() => run(String(picked.version), () => shareFile(file, picked))),
              },
              ...(picked.version !== now && canWrite
                ? [
                    {
                      label: "Restore",
                      icon: RotateCcw,
                      onPress: () =>
                        void run(String(picked.version), () => restore(file.id, picked.version)),
                    },
                  ]
                : []),
              ...(picked.version !== now && canDelete(file)
                ? [
                    {
                      label: "Delete",
                      icon: Trash2,
                      danger: true,
                      onPress: () => afterSheet(() => setOpen("delete")),
                    },
                  ]
                : []),
            ]}
          />
          <ConfirmSheet
            open={open === "delete"}
            onClose={close}
            title={`Delete version ${picked.version}?`}
            body="This version is deleted for everyone in this Space. This can’t be undone."
            confirm="Delete"
            danger
            onConfirm={() => removeVersion(file.id, picked.version)}
          />
        </>
      ) : null}
    </>
  );
}
