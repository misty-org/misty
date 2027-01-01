import { externalTrackerName, type ExternalTrackerProvider } from "@misty-ui/shared/review";
import { issueWorkspaceName, type TrackerStatus } from "@misty/core/git/trackerReferences";
import type { FoundIssue } from "@misty/core/git/trackerRequests";
import { sourceBranch, sourceName } from "@misty/core/workspaces/workspaceName";
import {
  ActionSheet,
  afterSheet,
  Button,
  ButtonPair,
  ChoiceGroup,
  EmptyState,
  IconButton,
  Notice,
  PageHeader,
  PaneLoading,
  Press,
  SearchField,
  Spinner,
  Text,
  keyboardDismissMode,
} from "@misty-ui/mobile";
import { useIsFocused } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  ExternalLink,
  Folder,
  FolderGit2,
  PanelsTopLeft,
  Pencil,
  RefreshCw,
} from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { FlatList, Linking, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { useStore } from "@/state/store";
import type { Computer } from "@/state/types";
import { useWorkspaceTree } from "@/state/workspaceStore";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { phoneWord } from "@/app/shell/thisPhone";
import { askTracker } from "./trackerRequests";

const trackers: { value: ExternalTrackerProvider; label: string }[] = [
  { value: "linear", label: "Linear" },
  { value: "jira", label: "Jira Cloud" },
];

/** Linear and Jira issues, found through the sign-in a computer has to them. */
export function TrackersScreen({ route, navigation }: NativeStackScreenProps<Pages, "Trackers">) {
  const { computerId, saved } = route.params;
  const computer = useStore((state) => state.computers.find((item) => item.id === computerId));
  const [tracker, setTracker] = useState<ExternalTrackerProvider>(saved?.tracker ?? "linear");
  const [tries, setTries] = useState(0);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Linear and Jira issues"
        line={computer?.name}
        onBack={navigation.goBack}
        actions={
          computer?.online ? (
            <IconButton
              label="Refresh connection"
              icon={RefreshCw}
              onPress={() => setTries(tries + 1)}
            />
          ) : undefined
        }
      />
      <View className="px-3 pt-3">
        <ChoiceGroup
          label="Issue tracker"
          value={tracker}
          options={trackers}
          onChange={setTracker}
        />
      </View>
      {!computer ? (
        <EmptyState title="This computer isn’t one of yours anymore" />
      ) : !computer.online ? (
        <EmptyState
          title={`${computer.name} is asleep or offline`}
          line="Its sign-ins to Linear and Jira stay on it, so it has to be awake."
        />
      ) : (
        <Tracker
          key={`${tracker} ${tries} ${saved?.at}`}
          tracker={tracker}
          computer={computer}
          start={saved?.tracker === tracker ? saved.key : undefined}
          navigation={navigation}
        />
      )}
    </View>
  );
}

function Tracker({
  tracker,
  computer,
  start,
  navigation,
}: {
  tracker: ExternalTrackerProvider;
  computer: Computer;
  /** An issue that was just saved. */ start?: string;
  navigation: PagesNavigation;
}) {
  const { id: computerId } = computer;
  const name = externalTrackerName(tracker);
  const focused = useIsFocused();
  const { bottom } = useSafeAreaInsets();
  const [status, setStatus] = useState<TrackerStatus>();
  const [query, setQuery] = useState(start ?? "");
  const [asked, setAsked] = useState(start === undefined ? undefined : { text: start });
  const [issues, setIssues] = useState<FoundIssue[]>();
  const [held, setHeld] = useState<FoundIssue>();
  const [sheet, setSheet] = useState<"issue" | "start">();
  const connection = useDoing();
  const search = useDoing();
  const { run } = connection;
  const find = search.run;
  const connect = useCallback(
    () =>
      run("connect", async () =>
        setStatus((await askTracker(computerId, "issues.list", { tracker })).status),
      ),
    [computerId, run, tracker],
  );
  useEffect(() => void connect(), [connect]);
  const connectionId = status?.connected ? status.connectionId : undefined;
  useEffect(() => {
    // Going back to it looks again: a workspace may have been started on one.
    if (!focused || !asked || !connectionId) return;
    let wanted = true;
    void find("search", async () => {
      const found = await askTracker(computerId, "issues.list", {
        tracker,
        search: { connectionId, query: asked.text },
      });
      if (wanted) setIssues(found.issues ?? []);
    });
    return () => {
      wanted = false;
    };
  }, [asked, computerId, connectionId, find, focused, tracker]);
  const { answer: tree } = useWorkspaceTree(computer);

  if (!status)
    return (
      <PaneLoading
        label="Checking connection"
        problem={connection.problem}
        onRetry={() => void connect()}
      />
    );
  if (!connectionId)
    return (
      <EmptyState
        title={`${computer.name} isn’t connected to ${name}`}
        line={`Connect it in Misty on that computer, under Linear and Jira issues. The key stays there and never comes to this ${phoneWord}.`}
      />
    );
  const go = () => {
    setIssues(undefined);
    setAsked({ text: query.trim() });
  };
  const started = held && { name: issueWorkspaceName(held), trackerRef: held.trackerRef };
  const repositories =
    tree?.repositories.flatMap((repository) =>
      repository.git && repository.workspace
        ? [{ name: repository.name, workspaceId: repository.workspace }]
        : [],
    ) ?? [];
  return (
    <>
      <FlatList
        data={issues ?? []}
        keyExtractor={(item) => item.url}
        contentContainerStyle={{ paddingBottom: bottom + 18 }}
        keyboardDismissMode={keyboardDismissMode}
        keyboardShouldPersistTaps="handled"
        ListHeaderComponent={
          <View className="gap-3 px-3 py-3">
            <Text size="meta" tone="muted" className="px-1">
              {[status.accountName || "Connected", status.siteUrl].filter(Boolean).join(" · ")}
            </Text>
            <SearchField
              label="Issue key, link or title"
              maxLength={512}
              value={query}
              onChangeText={setQuery}
              onSubmitEditing={go}
            />
            <ButtonPair>
              <Button
                label={
                  query.trim()
                    ? "Search"
                    : tracker === "linear"
                      ? "Recent issues"
                      : "Assigned to me"
                }
                disabled={Boolean(search.doing)}
                onPress={go}
              />
              <Button
                variant="primary"
                label="New issue"
                onPress={() =>
                  navigation.navigate("TrackerIssue", {
                    computerId,
                    connection: status,
                    target: { kind: "create", key: "" },
                  })
                }
              />
            </ButtonPair>
            {search.problem ? <Notice tone="error" message={search.problem} /> : null}
          </View>
        }
        ListEmptyComponent={
          search.doing ? (
            <View className="items-center p-6">
              <Spinner label="Finding issues" />
            </View>
          ) : issues && !search.problem ? (
            <Text tone="muted" className="p-6 text-center">
              No matching issues.
            </Text>
          ) : undefined
        }
        renderItem={({ item }) => (
          <Row
            issue={item}
            onPress={() => {
              setHeld(item);
              setSheet("issue");
            }}
          />
        )}
      />
      <ActionSheet
        open={sheet === "issue"}
        onClose={() => setSheet(undefined)}
        label={held?.key ?? ""}
        rows={
          held
            ? [
                held.workspace
                  ? {
                      label: "Open workspace",
                      icon: PanelsTopLeft,
                      onPress: () => navigation.navigate("Workspace", { id: held.workspace! }),
                    }
                  : {
                      label: "Start workspace",
                      icon: PanelsTopLeft,
                      onPress: () => afterSheet(() => setSheet("start")),
                    },
                {
                  label: `Edit ${held.key}`,
                  icon: Pencil,
                  onPress: () =>
                    navigation.navigate("TrackerIssue", {
                      computerId,
                      connection: status,
                      target: { kind: "edit", key: held.key, id: held.id },
                    }),
                },
                {
                  label: `Open in ${name}`,
                  icon: ExternalLink,
                  onPress: () => void Linking.openURL(held.url),
                },
              ]
            : []
        }
      />
      <ActionSheet
        open={sheet === "start"}
        onClose={() => setSheet(undefined)}
        label={`Start a workspace for ${held?.key ?? ""}`}
        rows={
          held && started
            ? [
                ...repositories.map((repository) => ({
                  label: `New worktree of ${repository.name}`,
                  icon: FolderGit2,
                  onPress: () =>
                    navigation.navigate("NewWorktree", {
                      workspaceId: repository.workspaceId,
                      branch: sourceBranch(sourceName(held)),
                      issue: started,
                    }),
                })),
                {
                  label: "In another folder",
                  icon: Folder,
                  onPress: () =>
                    navigation.navigate("AddWorkspace", { computerId, issue: started }),
                },
              ]
            : []
        }
      />
    </>
  );
}

function Row({ issue, onPress }: { issue: FoundIssue; onPress: () => void }) {
  const { key, title, state, assignee, priority, description, workspace } = issue;
  return (
    <Press
      scrolls
      wash="bg-row-active"
      accessibilityLabel={[key, title, state, assignee, priority, workspace && "Has a workspace"]
        .filter(Boolean)
        .join(", ")}
      className="gap-1 px-4 py-2.5"
      onPress={onPress}
    >
      <Text>{`${key} · ${title}`}</Text>
      <Text size="meta" tone="muted">
        {[state, assignee, priority, workspace && "Has a workspace"].filter(Boolean).join(" · ")}
      </Text>
      {description ? (
        <Text size="meta" numberOfLines={3}>
          {description.slice(0, 280)}
        </Text>
      ) : null}
    </Press>
  );
}
