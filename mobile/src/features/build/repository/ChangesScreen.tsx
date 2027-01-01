import type { CheckoutChanges, DiffSource } from "@misty/core/git/repositoryRequests";
import type { WorkingDiffScope } from "@misty/core/git/repositoryTypes";
import {
  discardWords,
  noChangesLine,
  workingTree,
  workingTreeHeadings,
  type WorkingTreeArea,
  type WorkingTreeEntry,
} from "@misty/core/git/workingTree";
import {
  ActionSheet,
  Button,
  ChangedFileRow,
  ConfirmSheet,
  Icon,
  IconButton,
  KeyboardPage,
  Notice,
  PropertyChip,
  SearchField,
  SectionHeading,
  SwipeRow,
  Text,
  type SwipeAction,
  keyboardDismissMode,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  ArrowDown,
  ArrowUp,
  GitBranch,
  GitCommitHorizontal,
  GitMerge,
  GitPullRequest,
  Minus,
  Plus,
  Undo2,
} from "lucide-react-native";
import { useMemo, useState } from "react";
import { FlatList, View } from "react-native";
import { AskAgentSheet } from "@/features/build/AskAgent";
import { askWorkspace, useAsked, useDoing } from "@/state/asked";
import { requirePresenceStepUp } from "@/state/presenceLock";
import type { Pages } from "@/app/shell/pages";
import { AskedPage, useWorkspace } from "./AskedPage";
import { CommitBar } from "./CommitBar";

const scopes: Record<WorkingDiffScope, string> = {
  all: "All changes",
  unstaged: "Not staged",
  staged: "Staged",
  base: "The whole branch",
};
/** Which side of a file its row opens. */
const sideOf: Record<WorkingTreeArea, WorkingDiffScope> = {
  staged: "staged",
  unstaged: "unstaged",
  untracked: "unstaged",
  conflicts: "all",
  base: "base",
};
const areas: WorkingTreeArea[] = ["conflicts", "staged", "unstaged", "untracked"];

type Row =
  | { heading: string; area: WorkingTreeArea; paths: string[] }
  | { area: WorkingTreeArea; entry: WorkingTreeEntry };

export function ChangesScreen({ route, navigation }: NativeStackScreenProps<Pages, "Changes">) {
  const { workspaceId } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const [scope, setScope] = useState<WorkingDiffScope>("all");
  const asked = useAsked(computer?.id, "git.changes", { workspace: workspaceId, scope });
  // The branch and its remote are the same in every scope, so the page stays while another one is read.
  const [last, setLast] = useState<CheckoutChanges>();
  if (asked.answer && asked.answer !== last) setLast(asked.answer);
  const answer = asked.answer ?? (asked.problem ? undefined : last);
  return (
    <>
      <AskedPage
        title="Changes"
        line={where}
        onBack={navigation.goBack}
        label="Reading the changes"
        computer={computer}
        asked={{ ...asked, answer }}
        actions={
          <>
            <IconButton
              label="Commits"
              icon={GitCommitHorizontal}
              onPress={() => navigation.navigate("Commits", { workspaceId })}
            />
            {answer?.forge ? (
              <IconButton
                label="Pull requests"
                icon={GitPullRequest}
                onPress={() => navigation.navigate("PullRequests", { workspaceId })}
              />
            ) : null}
          </>
        }
      >
        {(changes) => (
          <Changes
            changes={changes}
            reading={!asked.answer}
            scope={scope}
            onScope={setScope}
            workspaceId={workspaceId}
            onRefresh={asked.reload}
            onOpen={(area, path) =>
              area === "conflicts"
                ? navigation.navigate("Conflict", { workspaceId, path })
                : navigation.navigate("Diff", {
                    workspaceId,
                    path,
                    source: { kind: "working", scope: sideOf[area] } satisfies DiffSource,
                  })
            }
          />
        )}
      </AskedPage>
      <AskAgentSheet />
    </>
  );
}

function Changes({
  changes,
  reading,
  scope,
  onScope,
  workspaceId,
  onRefresh,
  onOpen,
}: {
  changes: CheckoutChanges;
  reading: boolean;
  scope: WorkingDiffScope;
  onScope: (scope: WorkingDiffScope) => void;
  workspaceId: string;
  onRefresh: () => Promise<unknown>;
  onOpen: (area: WorkingTreeArea, path: string) => void;
}) {
  const { status, base, files, staged = files, unstaged = files } = changes;
  const [query, setQuery] = useState("");
  const [choosing, setChoosing] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [discarding, setDiscarding] = useState<{ path: string; untracked: boolean }>();
  const { doing, problem, run } = useDoing();
  const tree = useMemo(
    () => workingTree({ status, diff: { files }, staged, unstaged }, scope, query),
    [files, query, scope, staged, status, unstaged],
  );
  const rows = useMemo(
    () =>
      (scope === "base" ? (["base"] as const) : areas).flatMap((area): Row[] => {
        const entries = tree.entries[area];
        if (!entries.length) return [];
        return [
          { area, heading: workingTreeHeadings[area], paths: entries.map((entry) => entry.path) },
          ...entries.map((entry) => ({ area, entry })),
        ];
      }),
    [scope, tree],
  );
  const busy = Boolean(doing) || reading;
  const stage = (paths: string[], undo = false) =>
    void run("stage", () => askWorkspace(workspaceId, "git.stage", { paths, undo }));
  const sync = (op: "git.push" | "git.pull") =>
    void run(op, async () => {
      if (op === "git.push") {
        await requirePresenceStepUp("Confirm pushing commits to the remote repository");
      }
      await askWorkspace(workspaceId, op, {});
    });
  const words = discarding && discardWords(discarding.path, discarding.untracked);

  const swipes = (area: WorkingTreeArea, path: string): SwipeAction[] => {
    if (area === "base") return [];
    if (area === "conflicts")
      return [{ label: "Resolve", icon: GitMerge, onPress: () => onOpen(area, path) }];
    if (area === "staged")
      return [{ label: "Unstage", icon: Minus, onPress: () => stage([path], true) }];
    return [
      {
        label: area === "untracked" ? "Delete" : "Discard",
        icon: Undo2,
        danger: true,
        onPress: () => setDiscarding({ path, untracked: area === "untracked" }),
      },
      { label: "Stage", icon: Plus, onPress: () => stage([path]) },
    ];
  };
  return (
    <KeyboardPage
      foot={
        scope === "base" ? undefined : (
          <CommitBar
            workspaceId={workspaceId}
            status={status}
            scope={scope}
            query={query}
            disabled={busy}
          />
        )
      }
    >
      <View className="gap-2 px-3 pt-3 pb-1">
        <View className="min-h-8 flex-row items-center gap-2 px-1">
          <Icon icon={GitBranch} color="cream-muted" />
          <Text oneLine weight="medium" className="min-w-0 flex-1">
            {status.branch || "No branch"}
          </Text>
          {status.behind ? (
            <Button
              size="sm"
              icon={ArrowDown}
              label={`Pull ${status.behind}`}
              busy={doing === "git.pull"}
              disabled={busy}
              onPress={() => sync("git.pull")}
            />
          ) : null}
          {status.ahead ? (
            <Button
              size="sm"
              icon={ArrowUp}
              label={`Push ${status.ahead}`}
              busy={doing === "git.push"}
              disabled={busy}
              onPress={() => sync("git.push")}
            />
          ) : null}
        </View>
        <View className="flex-row flex-wrap items-center gap-2">
          <PropertyChip label="Showing" value={scopes[scope]} onPress={() => setChoosing(true)} />
          <SearchField
            label="Filter files"
            value={query}
            onChangeText={setQuery}
            className="min-w-40 flex-1"
          />
        </View>
        {problem ? <Notice tone="error" message={problem} /> : null}
      </View>
      <FlatList
        data={rows}
        keyExtractor={(row) => ("heading" in row ? row.area : `${row.area}/${row.entry.path}`)}
        className="flex-1"
        contentContainerClassName="grow pb-4"
        keyboardDismissMode={keyboardDismissMode}
        keyboardShouldPersistTaps="handled"
        refreshing={refreshing}
        onRefresh={() => {
          setRefreshing(true);
          void onRefresh().finally(() => setRefreshing(false));
        }}
        ListEmptyComponent={
          <View className="flex-1 items-center justify-center p-6">
            <Text tone="muted" className="text-center">
              {reading ? "Reading the changes" : noChangesLine(scope, base, tree)}
            </Text>
          </View>
        }
        renderItem={({ item: row }) => {
          const undo = row.area === "staged";
          if ("heading" in row)
            return (
              <View className="flex-row items-center justify-between pr-3">
                <SectionHeading title={row.heading} count={row.paths.length} />
                {row.area === "base" || row.area === "conflicts" || row.paths.length < 2 ? null : (
                  <Button
                    size="sm"
                    variant="quiet"
                    label={`${undo ? "Unstage" : "Stage"} ${tree.filtered ? "these" : "all"}`}
                    disabled={busy}
                    onPress={() => stage(row.paths, undo)}
                    className="mt-2"
                  />
                )}
              </View>
            );
          const { path, status: letter, added, removed } = row.entry;
          const open = {
            path,
            status: row.area === "conflicts" ? "!" : letter,
            added,
            removed,
            onPress: () => onOpen(row.area, path),
          };
          const actions = swipes(row.area, path);
          if (!actions.length) return <ChangedFileRow {...open} />;
          return (
            <SwipeRow actions={actions}>
              {(rowActions) => (
                <ChangedFileRow
                  {...open}
                  {...rowActions}
                  action={
                    row.area === "conflicts"
                      ? undefined
                      : {
                          label: undo ? "Unstage" : "Stage",
                          icon: undo ? Minus : Plus,
                          disabled: busy,
                          onPress: () => stage([path], undo),
                        }
                  }
                />
              )}
            </SwipeRow>
          );
        }}
      />
      <ActionSheet
        open={choosing}
        onClose={() => setChoosing(false)}
        label="Which changes to show"
        rows={(Object.keys(scopes) as WorkingDiffScope[])
          .filter((each) => each !== "base" || base)
          .map((each) => ({
            label: scopes[each],
            detail: each === "base" ? `Against ${base}` : undefined,
            selected: each === scope,
            onPress: () => onScope(each),
          }))}
      />
      <ConfirmSheet
        open={Boolean(discarding)}
        onClose={() => setDiscarding(undefined)}
        title={words?.title ?? ""}
        body={words?.what}
        confirm={words?.confirm ?? ""}
        danger
        onConfirm={() => discarding && askWorkspace(workspaceId, "git.discard", discarding)}
      />
    </KeyboardPage>
  );
}
