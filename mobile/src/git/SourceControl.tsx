import type { WorkingDiffScope } from "@misty/work/git/repository_types";
import { commitChoice, discardWords, noChangesLine, workingTree, workingTreeHeadings, type WorkingTreeArea, type WorkingTreeEntry } from "@misty/work/git/working_tree";
import { splitPatch } from "@misty/work/project/git_patch";
import { pushBranch, repoStatus } from "@misty/work/project/repo_status";
import {
  ActionSheet,
  Button,
  ButtonPair,
  ChangedFileRow,
  ConfirmSheet,
  EmptyState,
  IconButton,
  KeyboardPage,
  Notice,
  PaneLoading,
  Press,
  PropertyChip,
  SearchField,
  SectionHeading,
  SwipeRow,
  Text,
  TextField,
  Icon,
  type SwipeAction,
  keyboardDismissMode,
} from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import {
  Archive,
  ArrowDown,
  ArrowUp,
  ChevronDown,
  CloudDownload,
  Ellipsis,
  FileText,
  FolderGit2,
  GitBranch,
  GitCommitHorizontal,
  GitMerge,
  Globe,
  ListOrdered,
  Minus,
  Package,
  Pencil,
  Plus,
  RotateCcw,
  SearchCheck,
  Tag,
  TriangleAlert,
  Undo2,
} from "lucide-react-native";
import { useMemo, useState } from "react";
import { FlatList, View } from "react-native";
import type { PagesNavigation } from "@/shell/pages";
import { GitNotices } from "./GitPage";
import { ResetSheet } from "./HistoryScreen";
import { NameSheet } from "./NameSheet";
import { PreviewSheet } from "./PreviewSheet";
import { useProjectRead } from "./project_reads";
import { useGit, type Git } from "./use_git";

const scopes: Record<WorkingDiffScope, string> = { all: "All changes", unstaged: "Not staged", staged: "Staged", base: "The whole branch" };
const areas: WorkingTreeArea[] = ["conflicts", "staged", "unstaged", "untracked"];
/** Which side of a file its row opens. */
const sideOf: Record<WorkingTreeArea, WorkingDiffScope> = { staged: "staged", unstaged: "unstaged", untracked: "unstaged", conflicts: "all", base: "base" };

type Row = { heading: string; area: WorkingTreeArea; paths: string[] } | { area: WorkingTreeArea; entry: WorkingTreeEntry };

/** A project's changes, and the way to everything else Git does. */
export function SourceControl({ project, onOpenFile }: { project: string; onOpenFile: (relative: string) => void }) {
  const git = useGit(project);
  const available = useProjectRead(project, "git", (access) => access.gitAvailability());
  if (!available.answer) return <PaneLoading label="Looking for Git" problem={available.problem} onRetry={() => void available.reload()} />;
  if (!available.answer.installed)
    return <EmptyState title="Git isn’t installed on this computer" line={available.answer.installSteps ?? "Install Git, then check again to use history, branches, stashes and diffs."} action={{ label: "Check again", onPress: () => void available.reload() }} />;
  return (
    <>
      <GitNotices project={project} git={git} />
      <Changes project={project} git={git} onOpenFile={onOpenFile} />
      <PreviewSheet project={project} git={git} />
    </>
  );
}

function Changes({ project, git, onOpenFile }: { project: string; git: Git; onOpenFile: (relative: string) => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const [scope, setScope] = useState<WorkingDiffScope>("all");
  const [query, setQuery] = useState("");
  const [sheet, setSheet] = useState<"scope" | "more" | "amend" | "reset">();
  const [discarding, setDiscarding] = useState<{ path: string; untracked: boolean }>();
  const [menu, setMenu] = useState<{ area: WorkingTreeArea; path: string }>();
  const [refreshing, setRefreshing] = useState(false);
  const read = useProjectRead(project, "changes", async (access) => {
    const [status, staged, unstaged] = await Promise.all([access.gitStatus(), access.gitReview("staged"), access.gitReview("unstaged")]);
    return { prefix: status.prefix, status: repoStatus(status), staged: splitPatch(staged.patch), unstaged: splitPatch(unstaged.patch), base: staged.base };
  });
  // The whole branch can be large, so it is read only once it is asked for.
  const branch = useProjectRead(project, scope === "base" ? "changes base" : undefined, async (access) => splitPatch((await access.gitReview("base")).patch));
  const answer = read.answer;
  const tree = useMemo(
    () => workingTree({ status: answer?.status, staged: answer?.staged, unstaged: answer?.unstaged, diff: { files: branch.answer ?? [] } }, scope, query),
    [answer, branch.answer, query, scope],
  );
  const rows = useMemo(
    () =>
      (scope === "base" ? (["base"] as const) : areas).flatMap((area): Row[] => {
        const entries = tree.entries[area];
        return entries.length ? [{ area, heading: workingTreeHeadings[area], paths: entries.map((entry) => entry.path) }, ...entries.map((entry) => ({ area, entry }))] : [];
      }),
    [scope, tree],
  );
  if (!answer) return <PaneLoading label="Reading the changes" problem={read.problem} onRetry={() => void read.reload()} />;
  const { status, prefix, base } = answer;
  const busy = Boolean(git.busy);
  const quietly = (name: string, work: Parameters<Git["run"]>[0]) => void git.run(work, { name });
  const stage = (paths: string[], undo = false) => quietly("stage", async (access) => { await (undo ? access.gitUnstage(paths) : access.gitStage(paths)); return { said: "" }; });
  const pull = () => void git.run(async (access) => ({ said: (await access.gitPull()) || "Pulled." }), { name: "pull", changesFiles: true });
  const push = () => quietly("push", async (access) => { await pushBranch(access); return { said: "Pushed." }; });
  const fetch = () => quietly("fetch", async (access) => { await access.gitFetch(null, true); return { said: "Fetched all remotes." }; });
  const open = (area: WorkingTreeArea, path: string) =>
    area === "conflicts" ? navigation.navigate("ProjectConflict", { project, path }) : navigation.navigate("ProjectDiff", { project, path, source: { kind: "working", scope: sideOf[area] } });
  /** The file from the opened folder, which can sit inside its repository. */
  const relativeOf = (path: string) => (path.startsWith(prefix) ? path.slice(prefix.length).replace(/^\//, "") : undefined);
  const words = discarding && discardWords(discarding.path, discarding.untracked);
  const go = (page: "GitHistory" | "GitBranches" | "GitStashes" | "GitTags" | "GitRemotes" | "GitBisect" | "GitWorktrees" | "GitSubmodules" | "GitUndo") => () => navigation.navigate(page, { project });
  const swipes = (area: WorkingTreeArea, path: string): SwipeAction[] => {
    if (area === "base") return [];
    if (area === "conflicts") return [{ label: "Resolve", icon: GitMerge, onPress: () => open(area, path) }];
    if (area === "staged") return [{ label: "Unstage", icon: Minus, onPress: () => stage([path], true) }];
    return [
      { label: area === "untracked" ? "Delete" : "Discard", icon: Undo2, danger: true, onPress: () => setDiscarding({ path, untracked: area === "untracked" }) },
      { label: "Stage", icon: Plus, onPress: () => stage([path]) },
    ];
  };
  const reading = scope === "base" && !branch.answer;
  return (
    <KeyboardPage foot={scope === "base" ? undefined : <CommitBox git={git} status={status} scope={scope} query={query} />}>
      <View className="gap-2 px-3 pt-2 pb-1">
        <View className="min-h-10 flex-row items-center gap-1">
          <Press accessibilityLabel={`Branch ${status.branch || "none"}`} accessibilityHint="Shows the branches" wash="rounded-lg bg-row-active" className="min-h-10 min-w-0 flex-1 flex-row items-center gap-2 rounded-lg px-1" onPress={go("GitBranches")}>
            <Icon icon={GitBranch} color="cream-muted" />
            <Text oneLine weight="medium" className="min-w-0 shrink">{status.branch || "No branch"}</Text>
            <Icon icon={ChevronDown} size="detail" color="cream-muted" />
          </Press>
          {status.behind ? <Button size="sm" icon={ArrowDown} label={`Pull ${status.behind}`} busy={git.busy === "pull"} disabled={busy} onPress={pull} /> : null}
          {status.ahead || (status.hasRemotes && !status.upstream) ? <Button size="sm" icon={ArrowUp} label={status.ahead ? `Push ${status.ahead}` : "Push"} busy={git.busy === "push"} disabled={busy} onPress={push} /> : null}
          <IconButton label="History" icon={GitCommitHorizontal} onPress={go("GitHistory")} />
          <IconButton label="More with Git" icon={Ellipsis} onPress={() => setSheet("more")} />
        </View>
        <View className="flex-row flex-wrap items-center gap-2">
          <PropertyChip label="Showing" value={scopes[scope]} onPress={() => setSheet("scope")} />
          <SearchField label="Filter files" value={query} onChangeText={setQuery} className="min-w-40 flex-1" />
        </View>
        {read.problem ?? branch.problem ? <Notice tone="error" message={read.problem ?? branch.problem ?? ""} action={{ label: "Try again", onPress: () => void Promise.all([read.reload(), branch.reload()]) }} /> : null}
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
          void Promise.all([read.reload(), branch.reload()]).finally(() => setRefreshing(false));
        }}
        ListEmptyComponent={<View className="flex-1 items-center justify-center p-6"><Text tone="muted" className="text-center">{reading ? "Reading the changes" : noChangesLine(scope, base, tree)}</Text></View>}
        renderItem={({ item: row }) => {
          const undo = row.area === "staged";
          if ("heading" in row)
            return (
              <View className="flex-row items-center justify-between pr-3">
                <SectionHeading title={row.heading} count={row.paths.length} />
                {row.area === "base" || row.area === "conflicts" || row.paths.length < 2 ? null : (
                  <Button size="sm" variant="quiet" label={`${undo ? "Unstage" : "Stage"} ${tree.filtered ? "these" : "all"}`} disabled={busy} onPress={() => stage(row.paths, undo)} className="mt-2" />
                )}
              </View>
            );
          const { path, status: letter, added, removed } = row.entry;
          const file = {
            path,
            status: row.area === "conflicts" ? "!" : letter,
            added,
            removed,
            onPress: () => open(row.area, path),
            onLongPress: () => setMenu({ area: row.area, path }),
          };
          const actions = swipes(row.area, path);
          if (!actions.length) return <ChangedFileRow {...file} />;
          return (
            <SwipeRow actions={actions}>
              {(rowActions) => (
                <ChangedFileRow {...file} {...rowActions} action={row.area === "conflicts" ? undefined : { label: undo ? "Unstage" : "Stage", icon: undo ? Minus : Plus, disabled: busy, onPress: () => stage([path], undo) }} />
              )}
            </SwipeRow>
          );
        }}
      />
      <ActionSheet
        open={sheet === "scope"}
        onClose={() => setSheet(undefined)}
        label="Which changes to show"
        rows={(Object.keys(scopes) as WorkingDiffScope[]).filter((each) => each !== "base" || base).map((each) => ({ label: scopes[each], detail: each === "base" ? `Against ${base}` : undefined, selected: each === scope, onPress: () => setScope(each) }))}
      />
      <ActionSheet
        open={Boolean(menu)}
        onClose={() => setMenu(undefined)}
        label={menu?.path ?? "File"}
        rows={
          menu
            ? [
                { label: menu.area === "conflicts" ? "Resolve" : "Show changes", icon: menu.area === "conflicts" ? GitMerge : SearchCheck, onPress: () => open(menu.area, menu.path) },
                ...(relativeOf(menu.path) ? [{ label: "Open file", icon: FileText, onPress: () => onOpenFile(relativeOf(menu.path) ?? "") }] : []),
                ...swipes(menu.area, menu.path).filter(({ label }) => label !== "Resolve").toReversed(),
              ]
            : []
        }
      />
      <ActionSheet
        open={sheet === "more"}
        onClose={() => setSheet(undefined)}
        label="Git"
        rows={[
          { label: "Fetch all remotes", icon: CloudDownload, onPress: fetch },
          { label: "Amend the last commit", icon: Pencil, onPress: () => setSheet("amend") },
          { label: "Undo a Git action", icon: Undo2, onPress: go("GitUndo") },
          { label: "Stashes", icon: Archive, onPress: go("GitStashes") },
          { label: "Tags", icon: Tag, onPress: go("GitTags") },
          { label: "Remotes", icon: Globe, onPress: go("GitRemotes") },
          { label: "Rebase", icon: ListOrdered, onPress: () => navigation.navigate("GitRebase", { project, onto: base || undefined }) },
          { label: "Reset", icon: RotateCcw, onPress: () => setSheet("reset") },
          { label: "Bisect", icon: SearchCheck, onPress: go("GitBisect") },
          { label: "Worktrees", icon: FolderGit2, onPress: go("GitWorktrees") },
          { label: "Submodules and LFS", icon: Package, onPress: go("GitSubmodules") },
          { label: "Force push", icon: TriangleAlert, danger: true, onPress: () => git.ask({ preview: { kind: "forcePush" } }) },
        ]}
      />
      <NameSheet
        open={sheet === "amend"}
        onClose={() => setSheet(undefined)}
        title="Amend the last commit"
        confirm="Continue"
        fields={[{ name: "message", label: "New message", hint: "Left empty, the message stays as it is.", optional: true, multiline: true }]}
        toggle={{ label: "Stage all changed files", on: false }}
        onConfirm={({ message }, stageAll) => git.ask({ preview: { kind: "amend", stageAll }, message })}
      />
      <ResetSheet open={sheet === "reset"} onClose={() => setSheet(undefined)} target="HEAD~1" name="the commit before the last" git={git} />
      <ConfirmSheet
        open={Boolean(discarding)}
        onClose={() => setDiscarding(undefined)}
        title={words?.title ?? ""}
        body={words?.what}
        confirm={words?.confirm ?? ""}
        danger
        onConfirm={() => discarding && git.runOrThrow(async (access) => { await access.gitDiscard(discarding.path, discarding.untracked); return { said: words?.done ?? "" }; }, { name: "discard" })}
      />
    </KeyboardPage>
  );
}

/** What is written about the changes, and the buttons that commit them. */
function CommitBox({ git, status, scope, query }: { git: Git; status: ReturnType<typeof repoStatus>; scope: WorkingDiffScope; query: string }) {
  const [message, setMessage] = useState("");
  const choice = commitChoice(status, scope, query);
  const busy = Boolean(git.busy);
  const can = choice.possible && !choice.conflicts && !busy && Boolean(message.trim());
  const commit = async (push: boolean) => {
    let made = false;
    await git.run(
      async (access) => {
        await access.gitCommit(message.trim(), { selection: choice.selection });
        made = true;
        if (!push) return { said: "Committed." };
        try {
          await pushBranch(access);
          return { said: "Committed and pushed." };
        } catch (error) {
          throw new Error(`Your commit is saved, but it wasn’t pushed. ${error instanceof Error ? error.message : String(error)}`);
        }
      },
      { name: push ? "commitPush" : "commit" },
    );
    if (made) setMessage("");
  };
  if (!choice.possible && !choice.conflicts && !choice.problem) return null;
  return (
    <View className="gap-2 border-t-[0.5px] border-charcoal-border px-3 pt-2.5">
      {choice.problem ? <Text size="meta" tone={choice.conflicts ? "waiting" : "muted"} className="px-1">{choice.problem}</Text> : null}
      <TextField multiline label="Commit message" value={message} onChangeText={setMessage} editable={!busy} className="max-h-32" />
      <ButtonPair>
        <Button size="lg" label={choice.label} busy={git.busy === "commit"} disabled={!can} onPress={() => void commit(false)} />
        <Button size="lg" variant="primary" label="Commit and push" accessibilityLabel={choice.pushLabel} busy={git.busy === "commitPush"} disabled={!can} onPress={() => void commit(true)} />
      </ButtonPair>
    </View>
  );
}
