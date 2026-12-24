import { relativeTime } from "@misty/work/git/forge_words";
import type { ProjectGitBlameLine } from "@misty/work/project/project_access";
import { splitPatch } from "@misty/work/project/git_patch";
import { resolveBlocks } from "@misty/ui/review";
import { Button, CommitRow, EmptyState, PaneLoading, Press, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useMemo } from "react";
import { FlatList, View } from "react-native";
import { projectAt } from "@/editor/projects";
import { ResolveConflict } from "@/repository/ConflictScreen";
import { FileChanges } from "@/repository/DiffScreen";
import type { Pages } from "@/shell/pages";
import { GitPage } from "./GitPage";
import { useProjectRead } from "./project_reads";
import { useGit } from "./use_git";

const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);

/** The commits that changed one file. */
export function FileHistoryScreen({ route, navigation }: NativeStackScreenProps<Pages, "FileHistory">) {
  const { project, relative } = route.params;
  const git = useGit(project);
  const read = useProjectRead(project, `file history ${relative}`, (access) => access.gitFileHistory(relative, 100));
  return (
    <GitPage project={project} git={git} bar={false} title={nameOf(relative)} line="History" label="Reading the file’s history" reading={read}>
      <FlatList
        data={read.answer}
        keyExtractor={(commit) => commit.sha}
        contentContainerClassName="grow pb-10"
        ListEmptyComponent={<EmptyState title="No Git history for this file yet" />}
        renderItem={({ item }) => <CommitRow commit={item} when={relativeTime(item.dateIso)} onPress={(sha) => navigation.navigate("ProjectCommit", { project, sha })} />}
      />
    </GitPage>
  );
}

type Blamed = ProjectGitBlameLine & { text: string; first: boolean };

/** Who last changed each line of a file, as it is in the last commit and on the disk. */
export function BlameScreen({ route, navigation }: NativeStackScreenProps<Pages, "Blame">) {
  const { project, relative, line = 1 } = route.params;
  const git = useGit(project);
  const read = useProjectRead(project, `blame ${relative}`, async (access) => {
    const [lines, file] = await Promise.all([access.gitFileBlame(relative), access.readFile(relative)]);
    return { lines, text: file.text ?? "" };
  });
  const rows = useMemo((): Blamed[] => {
    const texts = read.answer?.text.split(/\r?\n/) ?? [];
    return (read.answer?.lines ?? []).map((each, index, all) => ({ ...each, text: texts[each.line - 1] ?? "", first: all[index - 1]?.sha !== each.sha }));
  }, [read.answer]);
  return (
    <GitPage project={project} git={git} bar={false} title={nameOf(relative)} line="Who changed what" label="Reading who changed what" reading={read}>
      <FlatList
        data={rows}
        keyExtractor={(row) => String(row.line)}
        contentContainerClassName="grow pb-10"
        initialNumToRender={Math.min(rows.length, Math.max(40, line + 20))}
        ListEmptyComponent={<EmptyState title="This file has no lines to show" />}
        renderItem={({ item: row }) => {
          const uncommitted = /^0+$/.test(row.sha);
          const when = row.authorTime ? relativeTime(new Date(row.authorTime * 1000).toISOString()) : "";
          return (
            <Press
              scrolls
              disabled={uncommitted}
              wash="bg-row-active"
              accessibilityLabel={`Line ${row.line}: ${row.text.trim() || "empty"}. ${uncommitted ? "Not committed yet" : `${row.author}, ${when}, ${row.summary}`}`}
              className={row.first ? "border-t-[0.5px] border-charcoal-border px-3 pt-1.5" : "px-3"}
              onPress={() => navigation.navigate("ProjectCommit", { project, sha: row.sha })}
            >
              {row.first ? <Text size="caption" tone="muted" oneLine>{uncommitted ? "Not committed yet" : `${row.author} · ${when} · ${row.summary}`}</Text> : null}
              <View className="flex-row gap-2">
                <Text mono size="micro" tone="muted" className="min-w-7 pt-[2px] text-right tabular-nums">{row.line}</Text>
                <Text mono size="caption" className="min-w-0 flex-1">{row.text.replaceAll("\t", "  ") || " "}</Text>
              </View>
            </Press>
          );
        }}
      />
    </GitPage>
  );
}

/** One file's changes in a project, not committed yet or in a commit. */
export function ProjectDiffScreen({ route, navigation }: NativeStackScreenProps<Pages, "ProjectDiff">) {
  const { project, path, source } = route.params;
  const git = useGit(project);
  const name = source.kind === "commit" ? `commit ${source.sha} ${source.parent}` : `review ${source.scope}`;
  const read = useProjectRead(project, `${name} files`, async (access) =>
    splitPatch(source.kind === "commit" ? await access.gitCommitDiff(source.sha, source.parent > 1 ? source.parent : null) : (await access.gitReview(source.scope)).patch),
  );
  const files = read.answer ?? [];
  const file = files.find((each) => each.path === path);
  const inputs = useMemo(() => (file?.patch ? [{ path: file.path, patch: file.patch, previousPath: file.previousPath ?? undefined }] : []), [file]);
  const staged = source.kind === "working" && source.scope === "staged";
  const stage = async () => {
    const at = files.findIndex((each) => each.path === path);
    const next = files[at + 1] ?? files[at - 1];
    // Once it is staged, the next file takes its place, so a review goes on.
    const ok = await git.run(async (access) => { await (staged ? access.gitUnstage([path]) : access.gitStage([path])); return { said: "" }; }, { name: "stage" });
    if (!ok) return;
    if (next) navigation.setParams({ path: next.path });
    else navigation.goBack();
  };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <FileChanges
        key={path}
        path={path}
        file={file}
        files={files}
        inputs={inputs}
        previousPath={file?.previousPath ?? undefined}
        onBack={navigation.goBack}
        onGo={(next) => navigation.setParams({ path: next })}
        problem={git.said?.error ? git.said.text : undefined}
        waiting={read.answer ? undefined : <PaneLoading label="Reading the changes" problem={read.problem} onRetry={() => void read.reload()} />}
        nothing={file ? "No text preview available" : "This file isn’t changed anymore"}
        action={source.kind === "working" && source.scope !== "base" && source.scope !== "all" && file ? <Button label={staged ? "Unstage" : "Stage"} busy={git.busy === "stage"} disabled={Boolean(git.busy)} onPress={() => void stage()} /> : undefined}
      />
    </View>
  );
}

/** Picks what a file keeps where two sides changed the same lines, then stages it. */
export function ProjectConflictScreen({ route, navigation }: NativeStackScreenProps<Pages, "ProjectConflict">) {
  const { project, path } = route.params;
  const git = useGit(project);
  const read = useProjectRead(project, `conflict ${path}`, async (access) => ({ file: await access.gitConflict(path) }));
  const file = read.answer?.file;
  return (
    <GitPage project={project} git={git} bar={false} title={nameOf(path)} line={path.slice(0, Math.max(0, path.lastIndexOf("/"))) || undefined} label="Reading the conflict" reading={read}>
      {file ? (
        <ResolveConflict
          key={file.revision}
          file={file}
          onResolve={async (resolution, choices) => {
            await git.runOrThrow(
              async () => {
                const access = projectAt(project);
                let { revision } = file;
                if (resolution === "mark_resolved" && file.text !== null && choices.length) {
                  const content = resolveBlocks(file.text, choices);
                  const saved = content === undefined ? undefined : await access.gitResolveConflict(path, revision, { action: "save", content });
                  if (!saved || saved.text !== content) throw new Error("This file changed since you opened it. Look at it again.");
                  revision = saved.revision;
                }
                await access.gitResolveConflict(path, revision, { action: resolution });
                return { said: `Resolved ${nameOf(path)}.` };
              },
              { name: "resolve", changesFiles: true },
            );
            navigation.goBack();
          }}
        />
      ) : (
        <EmptyState title="This file has no conflict anymore" />
      )}
    </GitPage>
  );
}
