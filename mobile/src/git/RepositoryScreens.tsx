import { relativeTime } from "@misty/work/git/forge_words";
import type { ProjectGitLostCommit, ProjectGitWorktreeItem } from "@misty/work/project/project_access";
import { ActionSheet, Badge, Button, EmptyState, Field, GroupRow, IconButton, Notice, PaneLoading, RowGroup, SectionHeading, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { Copy, FolderGit2, GitBranch, Package, Plus, RotateCcw, Trash2, Undo2 } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import type { Pages } from "@/shell/pages";
import { GitPage } from "./GitPage";
import { NameSheet } from "./NameSheet";
import { useProjectRead } from "./project_reads";
import { useGit } from "./use_git";

/** Finds the commit that broke something, by trying ones in between. */
export function BisectScreen({ route, navigation }: NativeStackScreenProps<Pages, "GitBisect">) {
  const { project } = route.params;
  const git = useGit(project);
  const read = useProjectRead(project, "bisect", (access) => access.gitBisectStatus());
  const [bad, setBad] = useState("HEAD");
  const [good, setGood] = useState("");
  const bisect = read.answer;
  const busy = Boolean(git.busy);
  const mark = (verdict: "good" | "bad" | "skip") => void git.run(async (access) => ({ said: (await access.gitBisectMark(verdict)).message ?? `Marked the commit ${verdict}.` }), { name: verdict, changesFiles: true });
  const start = () => git.ask({ preview: { kind: "bisectStart", bad: bad.trim(), good: good.trim() } });
  return (
    <GitPage project={project} git={git} title="Bisect" label="Reading the bisect" reading={read}>
      <ScrollView contentContainerClassName="gap-3 p-3 pb-10" keyboardShouldPersistTaps="handled">
        {bisect?.active ? (
          <>
            <View className="gap-2 rounded-xl bg-row-hover p-3">
              <Badge label={bisect.culprit ? "Found" : "In progress"} tone={bisect.culprit ? "green" : "amber"} />
              {bisect.message ? <Text accessibilityLiveRegion="polite">{bisect.message}</Text> : null}
              {!bisect.culprit && bisect.currentSha ? <Text size="meta" tone="muted">{`${bisect.currentSha.slice(0, 7)} ${bisect.currentSubject ?? ""}`}</Text> : null}
            </View>
            {bisect.culprit ? (
              <Button size="lg" label="Show the commit" onPress={() => bisect.culprit && navigation.navigate("ProjectCommit", { project, sha: bisect.culprit })} />
            ) : (
              <>
                <Text size="meta" tone="muted" className="px-1">Try the project as it is now, then say how it went.</Text>
                <View className="flex-row gap-2">
                  <Button size="lg" className="flex-1" label="Bad" busy={git.busy === "bad"} disabled={busy} onPress={() => mark("bad")} />
                  <Button size="lg" className="flex-1" label="Skip" busy={git.busy === "skip"} disabled={busy} onPress={() => mark("skip")} />
                  <Button size="lg" className="flex-1" label="Good" busy={git.busy === "good"} disabled={busy} onPress={() => mark("good")} />
                </View>
              </>
            )}
            <Button size="lg" variant="quiet" label="End bisect" busy={git.busy === "end"} disabled={busy} onPress={() => void git.run(async (access) => { await access.gitBisectReset(); return { said: "Ended the bisect." }; }, { name: "end", changesFiles: true })} />
          </>
        ) : (
          <>
            <Text tone="muted" className="px-1">Name a commit that is broken and an older one that worked. Git opens commits in between until it finds the one that broke it.</Text>
            <Field label="Bad commit" value={bad} autoCapitalize="none" autoCorrect={false} onChangeText={setBad} />
            <Field label="Good commit" hint="A tag, a branch or a commit hash." value={good} autoCapitalize="none" autoCorrect={false} onChangeText={setGood} />
            <Button size="lg" variant="primary" label="Start bisect" disabled={busy || !bad.trim() || !good.trim()} onPress={start} />
          </>
        )}
      </ScrollView>
    </GitPage>
  );
}

export function WorktreesScreen({ route }: NativeStackScreenProps<Pages, "GitWorktrees">) {
  const { project } = route.params;
  const git = useGit(project);
  const read = useProjectRead(project, "worktrees", (access) => access.gitWorktreeList());
  const [adding, setAdding] = useState(false);
  const [picked, setPicked] = useState<ProjectGitWorktreeItem>();
  const [held, setHeld] = useState<ProjectGitWorktreeItem>();
  if (picked && picked !== held) setHeld(picked);
  return (
    <GitPage project={project} git={git} title="Worktrees" label="Reading the worktrees" reading={read} actions={<IconButton label="Add worktree" icon={Plus} onPress={() => setAdding(true)} />}>
      <ScrollView contentContainerClassName="pt-3 pb-10">
        <RowGroup note="Each worktree is another folder with its own branch of this repository.">
          {read.answer?.map((tree) => (
            <GroupRow key={tree.path} acts icon={FolderGit2} label={tree.branch ?? (tree.detached ? "No branch" : tree.path)} line={tree.path} end={tree.main ? <Badge label="Main" tone="blue" /> : undefined} spoken={tree.main ? "Main" : undefined} disabled={Boolean(git.busy)} onPress={() => setPicked(tree)} />
          ))}
        </RowGroup>
      </ScrollView>
      <ActionSheet
        open={Boolean(picked)}
        onClose={() => setPicked(undefined)}
        label={held?.branch ?? held?.path ?? "Worktree"}
        rows={
          held
            ? [
                { label: "Copy path", icon: Copy, onPress: () => void Clipboard.setStringAsync(held.path) },
                ...(held.main ? [] : [{ label: "Remove", icon: Trash2, danger: true, onPress: () => git.ask({ preview: { kind: "worktreeRemove" as const, path: held.path } }) }]),
              ]
            : []
        }
      />
      <NameSheet
        open={adding}
        onClose={() => setAdding(false)}
        title="Add worktree"
        confirm="Continue"
        fields={[{ name: "path", label: "Folder", hint: "Such as .worktrees/feature. A folder outside the project has to be linked on its computer first." }, { name: "branch", label: "Branch" }]}
        toggle={{ label: "Create the branch", on: true }}
        onConfirm={({ path, branch }, createBranch) => git.ask({ preview: { kind: "worktreeAdd", path, branch, createBranch } })}
      />
    </GitPage>
  );
}

export function SubmodulesScreen({ route }: NativeStackScreenProps<Pages, "GitSubmodules">) {
  const { project } = route.params;
  const git = useGit(project);
  const read = useProjectRead(project, "submodules", async (access) => {
    const [submodules, lfs] = await Promise.all([access.gitSubmodulesList(), access.gitLfsStatus()]);
    return { submodules, lfs };
  });
  const [tracking, setTracking] = useState(false);
  const { submodules = [], lfs } = read.answer ?? {};
  const busy = Boolean(git.busy);
  return (
    <GitPage project={project} git={git} title="Submodules and LFS" label="Reading the submodules" reading={read}>
      <ScrollView contentContainerClassName="pb-10">
        <SectionHeading title="Submodules" count={submodules.length} />
        {submodules.length ? (
          <View className="gap-2">
            <RowGroup>
              {submodules.map((each) => <GroupRow key={each.path} icon={Package} label={each.path} line={`${each.sha.slice(0, 7)}${each.describe ? ` (${each.describe})` : ""}`} end={<Badge label={each.status} tone={each.status === "clean" ? undefined : "amber"} />} />)}
            </RowGroup>
            <Button size="lg" className="mx-3" label="Get and update them" busy={git.busy === "submodules"} disabled={busy} onPress={() => void git.run(async (access) => ({ said: (await access.gitSubmodulesUpdate(true)) || "Updated the submodules." }), { name: "submodules", changesFiles: true })} />
          </View>
        ) : (
          <Text tone="muted" className="px-4 py-2">No submodules in this repository.</Text>
        )}
        <SectionHeading title="Git LFS" />
        {!lfs?.installed ? (
          <Notice message={lfs?.installHint ?? "Git LFS isn’t installed on this computer."} className="mx-3" />
        ) : (
          <View className="gap-2">
            <RowGroup note="Large files are kept apart from the repository.">
              <GroupRow label="Files" value={String(lfs.files.length)} />
              {lfs.trackedPatterns.map((pattern) => <GroupRow key={pattern} label={pattern} value="Tracked" />)}
              <GroupRow acts icon={Plus} label="Track a pattern" disabled={busy} onPress={() => setTracking(true)} />
            </RowGroup>
            <Button size="lg" className="mx-3" label="Get the large files" busy={git.busy === "lfs"} disabled={busy} onPress={() => void git.run(async (access) => ({ said: (await access.gitLfsPull()) || "Got the large files." }), { name: "lfs" })} />
          </View>
        )}
      </ScrollView>
      <NameSheet
        open={tracking}
        onClose={() => setTracking(false)}
        title="Track with LFS"
        confirm="Track"
        fields={[{ name: "pattern", label: "Pattern", hint: "Such as *.psd or assets/**." }]}
        onConfirm={({ pattern }) => git.runOrThrow(async (access) => ({ said: (await access.gitLfsTrack(pattern)) || `Tracking ${pattern}.` }))}
      />
    </GitPage>
  );
}

/** What Git actions can still be taken back, and commits no branch has anymore. */
export function UndoScreen({ route, navigation }: NativeStackScreenProps<Pages, "GitUndo">) {
  const { project } = route.params;
  const git = useGit(project);
  const read = useProjectRead(project, "recovery", (access) => access.gitRecoveryList());
  // Finding them reads the whole repository, so it waits until it is asked for.
  const [looking, setLooking] = useState(false);
  const lost = useProjectRead(project, looking ? "lost" : undefined, (access) => access.gitLostCommits(60));
  const [picked, setPicked] = useState<ProjectGitLostCommit>();
  const [held, setHeld] = useState<ProjectGitLostCommit>();
  if (picked && picked !== held) setHeld(picked);
  const [naming, setNaming] = useState(false);
  return (
    <GitPage project={project} git={git} title="Undo" label="Reading what can be undone" reading={read}>
      <ScrollView contentContainerClassName="pb-10">
        <SectionHeading title="Git actions" count={read.answer?.length} />
        {read.answer?.length ? (
          <RowGroup note="Undo takes back one action and keeps the work you did after it. You see what it will do first.">
            {read.answer.map((point) => (
              <GroupRow key={point.id} acts icon={Undo2} label={point.action} line={[point.branch, point.headOid.slice(0, 7), relativeTime(new Date(point.createdAtMs).toISOString())].filter(Boolean).join(" · ")} disabled={Boolean(git.busy)} onPress={() => git.ask({ preview: { kind: "undo", id: point.id } })} />
            ))}
          </RowGroup>
        ) : (
          <Text tone="muted" className="px-4 py-2">Nothing to undo yet.</Text>
        )}
        <SectionHeading title="Lost commits" count={lost.answer?.length} />
        {!looking ? (
          <View className="gap-2 px-3">
            <Text tone="muted" className="px-1">Commits no branch points at anymore, such as after a reset or a deleted branch.</Text>
            <Button size="lg" label="Look for lost commits" onPress={() => setLooking(true)} />
          </View>
        ) : lost.answer?.length ? (
          <RowGroup>
            {lost.answer.map((commit) => (
              <GroupRow key={commit.sha} acts icon={commit.source === "dangling" ? RotateCcw : GitBranch} label={commit.subject} line={[commit.shortSha, commit.reflogAction ?? commit.author, relativeTime(commit.dateIso)].filter(Boolean).join(" · ")} disabled={Boolean(git.busy)} onPress={() => setPicked(commit)} />
            ))}
          </RowGroup>
        ) : lost.answer ? (
          <EmptyState title="No lost commits" />
        ) : (
          <View className="h-32"><PaneLoading label="Looking for lost commits" problem={lost.problem} onRetry={() => void lost.reload()} /></View>
        )}
      </ScrollView>
      <ActionSheet
        open={Boolean(picked)}
        onClose={() => setPicked(undefined)}
        label={held?.subject ?? "Commit"}
        rows={
          held
            ? [
                { label: "Recover it on a new branch", icon: GitBranch, onPress: () => setNaming(true) },
                { label: "Show the commit", icon: RotateCcw, onPress: () => navigation.navigate("ProjectCommit", { project, sha: held.sha }) },
              ]
            : []
        }
      />
      <NameSheet
        open={naming}
        onClose={() => setNaming(false)}
        title="Recover this commit"
        confirm="Create branch"
        fields={[{ name: "branch", label: "Branch name", value: held && `recover/${held.shortSha}`, optional: true }]}
        onConfirm={({ branch }) =>
          held &&
          git.runOrThrow(async (access) => {
            const result = await access.gitRecoverCommit(held.sha, branch || `recover/${held.shortSha}`);
            return { said: result.outcome ?? `Recovered ${held.shortSha}.`, result };
          })
        }
      />
    </GitPage>
  );
}
