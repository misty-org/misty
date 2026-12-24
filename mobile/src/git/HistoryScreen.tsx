import { relativeTime } from "@misty/work/git/forge_words";
import { commitGraphRows, type CommitGraphEntry } from "@misty/ui/review";
import type { ProjectGitCommitSummary } from "@misty/work/project/project_access";
import { ActionSheet, Button, ChangedFileRow, ChoiceGroup, CommitRow, EmptyState, graphWidth, IconButton, Notice, PaneLoading, Press, SearchField, SectionHeading, Spinner, Text, keyboardDismissMode } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { Cherry, Copy, Ellipsis, GitBranch, GitBranchPlus, GitCompare, Hash, History, ListOrdered, RefreshCw, RotateCcw, Sparkles, Tag, Undo2 } from "lucide-react-native";
import { useEffect, useMemo, useRef, useState } from "react";
import { FlatList, ScrollView, View } from "react-native";
import { askAgent } from "@/editor/ask_agent";
import { projectAt, useWorkspaceAt } from "@/editor/projects";
import { reasonOf } from "@/model/reason";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { GitPage } from "./GitPage";
import { NameSheet } from "./NameSheet";
import { useProjectRead } from "./project_reads";
import { useGit, type Git } from "./use_git";

const pageSize = 60;
type Shown = "all" | "head";

/** Every branch's commits, and what can start from one. */
export function HistoryScreen({ route, navigation }: NativeStackScreenProps<Pages, "GitHistory">) {
  const { project } = route.params;
  const git = useGit(project);
  const [scope, setScope] = useState<Shown>("all");
  const [query, setQuery] = useState("");
  const [search, setSearch] = useState("");
  const [older, setOlder] = useState<{ after: readonly ProjectGitCommitSummary[]; commits: ProjectGitCommitSummary[]; ended: boolean }>();
  const [reading, setReading] = useState(false);
  const [problem, setProblem] = useState<string>();
  const [picked, setPicked] = useState<CommitGraphEntry>();
  const busy = useRef(false);
  // Searching reads the whole history, so wait until the person stops typing.
  useEffect(() => {
    const timer = setTimeout(() => setSearch(query.trim()), 250);
    return () => clearTimeout(timer);
  }, [query]);
  const all = scope === "all";
  const first = useProjectRead(project, `commits ${scope} ${search}`, (access) => access.gitCommits({ limit: pageSize, all, search: search || null }));
  // Older pages belong to the first one they were read after.
  const more = older && older.after === first.answer ? older : undefined;
  const commits = useMemo(() => [...(first.answer ?? []), ...(more?.commits ?? [])], [first.answer, more]);
  const ended = more ? more.ended : (first.answer?.length ?? 0) < pageSize;
  const rows = useMemo(() => commitGraphRows(commits), [commits]);
  const width = useMemo(() => graphWidth(rows), [rows]);
  const read = async () => {
    if (busy.current || ended || !first.answer) return;
    busy.current = true;
    setReading(true);
    setProblem(undefined);
    const after = first.answer;
    try {
      const page = await projectAt(project).gitCommits({ limit: pageSize, offset: commits.length, all, search: search || null });
      const known = new Set(commits.map((commit) => commit.sha));
      setOlder({ after, commits: [...(more?.commits ?? []), ...page.filter((commit) => !known.has(commit.sha))], ended: page.length < pageSize });
    } catch (error) {
      setProblem(reasonOf(error));
    } finally {
      busy.current = false;
      setReading(false);
    }
  };
  return (
    <GitPage
      project={project}
      git={git}
      title="History"
      label="Reading the commits"
      reading={search || !all ? undefined : first}
      actions={
        <>
          <IconButton label="Fetch all remotes" icon={RefreshCw} disabled={Boolean(git.busy)} onPress={() => void git.run(async (access) => { await access.gitFetch(null, true); return { said: "Fetched all remotes." }; }, { name: "fetch" })} />
          <IconButton label="Undo a Git action" icon={History} onPress={() => navigation.navigate("GitUndo", { project })} />
        </>
      }
    >
      <View className="gap-2 px-3 pt-2 pb-1">
        <SearchField label="Search all commits" value={query} onChangeText={setQuery} />
        <ChoiceGroup<Shown> label="Which commits to show" value={scope} options={[{ value: "all", label: "All branches" }, { value: "head", label: "This branch" }]} onChange={setScope} />
      </View>
      <FlatList
        data={commits}
        keyExtractor={(commit) => commit.sha}
        contentContainerClassName="grow pb-10"
        keyboardDismissMode={keyboardDismissMode}
        keyboardShouldPersistTaps="handled"
        onEndReached={problem ? undefined : () => void read()}
        onEndReachedThreshold={0.6}
        ListEmptyComponent={first.answer ? <EmptyState title={search ? "No matching commits" : "No commits yet"} line={search ? "Try a message, author, branch or commit hash." : undefined} /> : <PaneLoading label="Searching the commits" problem={first.problem} onRetry={() => void first.reload()} />}
        ListFooterComponent={
          reading ? (
            <View className="items-center p-4"><Spinner label="Reading older commits" /></View>
          ) : problem ? (
            <Press className="items-center p-4" accessibilityLabel={`${problem} Try again`} onPress={() => void read()}><Text size="meta" tone="danger" className="text-center">{`${problem} Tap to try again.`}</Text></Press>
          ) : undefined
        }
        renderItem={({ item, index }) => (
          <CommitRow
            commit={item}
            // A search leaves out commits in between, so lanes would join the wrong ones.
            lanes={search ? undefined : rows[index]}
            width={width}
            when={relativeTime(item.dateIso)}
            onPress={(sha) => navigation.navigate("ProjectCommit", { project, sha })}
            onLongPress={setPicked}
          />
        )}
      />
      <CommitActions project={project} git={git} commit={picked} onClose={() => setPicked(undefined)} />
    </GitPage>
  );
}

/** What can be done with one commit. */
export function CommitActions({ project, git, commit, onClose }: { project: string; git: Git; commit?: CommitGraphEntry; onClose: () => void }) {
  const workspace = useWorkspaceAt(project);
  const [held, setHeld] = useState(commit);
  if (commit && commit !== held) setHeld(commit);
  const [making, setMaking] = useState<"branch" | "tag" | "reset" | "rebase">();
  if (!held) return null;
  const { sha, shortSha } = held;
  return (
    <>
      <ActionSheet
        open={Boolean(commit)}
        onClose={onClose}
        label={held.subject}
        rows={[
          { label: "Create branch here", icon: GitBranchPlus, onPress: () => setMaking("branch") },
          { label: "Create tag here", icon: Tag, onPress: () => setMaking("tag") },
          { label: "Cherry-pick", icon: Cherry, onPress: () => git.ask({ preview: { kind: "cherryPick", sha } }) },
          { label: "Revert", icon: Undo2, onPress: () => git.ask({ preview: { kind: "revert", sha } }) },
          { label: "Rebase this branch onto it", icon: ListOrdered, onPress: () => setMaking("rebase") },
          { label: "Reset this branch to it", icon: RotateCcw, onPress: () => setMaking("reset") },
          { label: "Copy commit hash", icon: Hash, onPress: () => void Clipboard.setStringAsync(sha) },
          { label: "Copy commit message", icon: Copy, onPress: () => void Clipboard.setStringAsync([held.subject, held.body].filter(Boolean).join("\n\n")) },
          ...(workspace ? [{ label: "Explain with an agent", icon: Sparkles, onPress: () => askAgent(workspace.id, `Explain what commit ${shortSha} (“${held.subject}”) changes and why.`) }] : []),
        ]}
      />
      <NameSheet
        open={making === "branch"}
        onClose={() => setMaking(undefined)}
        title={`New branch at ${shortSha}`}
        confirm="Create branch"
        fields={[{ name: "name", label: "Branch name" }]}
        toggle={{ label: "Switch to it", on: true }}
        onConfirm={({ name }, on) => git.runOrThrow(async (access) => { await access.gitBranchCreate(name, sha, on); return { said: `Created branch ${name}.` }; }, { changesFiles: on })}
      />
      <NameSheet
        open={making === "tag"}
        onClose={() => setMaking(undefined)}
        title={`New tag at ${shortSha}`}
        confirm="Create tag"
        fields={[{ name: "name", label: "Tag name" }, { name: "message", label: "Message", hint: "Left empty, it is a lightweight tag.", optional: true }]}
        onConfirm={({ name, message }) => git.runOrThrow(async (access) => { await access.gitTagCreate(name, sha, message || null); return { said: `Created tag ${name}.` }; })}
      />
      <ResetSheet open={making === "reset"} onClose={() => setMaking(undefined)} target={sha} name={shortSha} git={git} />
      <RebaseLink open={making === "rebase"} project={project} onto={sha} onDone={() => setMaking(undefined)} />
    </>
  );
}

function RebaseLink({ open, project, onto, onDone }: { open: boolean; project: string; onto: string; onDone: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  useEffect(() => {
    if (!open) return;
    onDone();
    navigation.navigate("GitRebase", { project, onto });
  }, [navigation, onDone, onto, open, project]);
  return null;
}

/** How much of the work since a commit stays when a branch goes back to it. */
export function ResetSheet({ open, onClose, target, name, git }: { open: boolean; onClose: () => void; target: string; name: string; git: Git }) {
  const reset = (mode: "soft" | "mixed" | "hard") => git.ask({ preview: { kind: "reset", target, mode } });
  return (
    <ActionSheet
      open={open}
      onClose={onClose}
      label={`Reset to ${name}`}
      rows={[
        { label: "Soft", detail: "Keeps changes staged", onPress: () => reset("soft") },
        { label: "Mixed", detail: "Keeps changes unstaged", onPress: () => reset("mixed") },
        { label: "Hard", detail: "Discards changes", danger: true, onPress: () => reset("hard") },
      ]}
    />
  );
}

export function ProjectCommitScreen({ route, navigation }: NativeStackScreenProps<Pages, "ProjectCommit">) {
  const { project, sha } = route.params;
  const git = useGit(project);
  const [parent, setParent] = useState(1);
  const [menu, setMenu] = useState(false);
  const read = useProjectRead(project, `commit ${sha} ${parent}`, (access) => access.gitCommitDetails(sha, parent > 1 ? parent : null));
  const commit = read.answer;
  const [choosing, setChoosing] = useState(false);
  return (
    <GitPage
      project={project}
      git={git}
      bar={false}
      title={commit?.shortSha ?? sha.slice(0, 7)}
      line={commit ? `${commit.author} · ${relativeTime(commit.dateIso)}` : undefined}
      label="Reading the commit"
      reading={read}
      actions={commit ? <IconButton label="Commit actions" icon={Ellipsis} onPress={() => setMenu(true)} /> : undefined}
    >
      {commit ? (
        <ScrollView className="flex-1" contentContainerClassName="pb-10">
          <View className="gap-2 px-4 pt-4 pb-1">
            <Text selectable size="page" tone="bright" weight="semibold">{commit.subject}</Text>
            {commit.body?.trim() ? <Text selectable>{commit.body.trim()}</Text> : null}
          </View>
          <View className="flex-row flex-wrap gap-1 px-2">
            {commit.parentIds.map((id) => <IconedLink key={id} label={`Parent ${id.slice(0, 7)}`} onPress={() => navigation.push("ProjectCommit", { project, sha: id })} />)}
            {commit.parentIds.length > 1 ? <IconedLink label={`Compared with parent ${parent}`} onPress={() => setChoosing(true)} /> : null}
          </View>
          <SectionHeading title="Files" count={commit.files.length} />
          {commit.files.map((file) => (
            <ChangedFileRow key={file.path} path={file.path} status={file.status} added={file.added} removed={file.removed} onPress={() => navigation.navigate("ProjectDiff", { project, path: file.path, source: { kind: "commit", sha, parent } })} />
          ))}
          {commit.files.length ? null : <Notice message="This commit changes no files." className="mx-3" />}
        </ScrollView>
      ) : null}
      <CommitActions project={project} git={git} commit={menu ? commit : undefined} onClose={() => setMenu(false)} />
      <ActionSheet open={choosing} onClose={() => setChoosing(false)} label="Compare with" rows={(commit?.parentIds ?? []).map((id, index) => ({ label: `Parent ${index + 1}`, detail: id.slice(0, 7), icon: GitCompare, selected: parent === index + 1, onPress: () => setParent(index + 1) }))} />
    </GitPage>
  );
}

function IconedLink({ label, onPress }: { label: string; onPress: () => void }) {
  return <Button size="sm" variant="quiet" icon={GitBranch} label={label} onPress={onPress} />;
}
