import type { ProjectGitUnfinished } from "@misty/work/project/project_access";
import { Button, Notice, PageHeader, PaneLoading, Text } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import type { ReactNode } from "react";
import { View } from "react-native";
import { AskAgentSheet } from "@/editor/ask_agent";
import { useProjectName } from "@/editor/projects";
import type { PagesNavigation } from "@/shell/pages";
import { useProjectRead } from "./project_reads";
import { PreviewSheet } from "./PreviewSheet";
import type { Git } from "./use_git";

type Reading = { answer?: unknown; problem?: string; reload: () => unknown };

/** A page about a project's repository, with what Git said last and what it waits for. */
export function GitPage({
  project,
  title,
  line,
  git,
  actions,
  reading,
  label,
  bar = true,
  children,
}: {
  project: string;
  title: string;
  line?: string;
  git: Git;
  actions?: ReactNode;
  reading?: Reading;
  /** What is being read, for the spinner. */
  label: string;
  /** Left out where stopping a merge would be about something else. */
  bar?: boolean;
  children: ReactNode;
}) {
  const navigation = useNavigation<PagesNavigation>();
  const { where } = useProjectName(project);
  const waits = reading && reading.answer === undefined;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={title} line={line ?? where} onBack={navigation.goBack} actions={actions} />
      <GitNotices project={project} git={git} bar={bar} />
      {waits ? (
        <PaneLoading label={label} problem={reading.problem} onRetry={() => void reading.reload()} />
      ) : (
        <>
          {reading?.problem ? <Notice tone="error" message={reading.problem} className="mx-3 mt-2" action={{ label: "Try again", onPress: () => void reading.reload() }} /> : null}
          {children}
        </>
      )}
      <PreviewSheet project={project} git={git} />
      <AskAgentSheet />
    </View>
  );
}

/** What Git just did, with its Undo, and what is unfinished. */
export function GitNotices({ project, git, bar = true }: { project: string; git: Git; bar?: boolean }) {
  const { said } = git;
  const point = said?.undo;
  return (
    <>
      {bar ? <UnfinishedBar project={project} git={git} /> : null}
      {said ? (
        <View className={`mx-3 mt-2 flex-row flex-wrap items-center gap-2 rounded-xl py-1.5 pr-1.5 pl-3.5 ${said.error ? "bg-danger-wash" : "bg-row-hover"}`} accessibilityLiveRegion="polite">
          <Text size="meta" tone={said.error ? "danger" : "default"} className="min-w-40 flex-1 py-1">{said.text}</Text>
          {point ? <Button size="sm" label="Undo" onPress={() => void git.undo(point)} /> : null}
          <Button size="sm" variant="quiet" label="OK" onPress={git.dismiss} />
        </View>
      ) : null}
    </>
  );
}

const verbs: Record<ProjectGitUnfinished, string> = { merge: "Merging", rebase: "Rebasing", "cherry-pick": "Cherry-picking", revert: "Reverting" };

/** Continue, skip or stop the merge, rebase, cherry-pick or revert Git is waiting on. */
function UnfinishedBar({ project, git }: { project: string; git: Git }) {
  const { answer } = useProjectRead(project, "unfinished", async (access) => {
    const status = await access.gitStatus();
    const rebase = status.unfinished === "rebase" ? await access.gitRebaseStatus() : undefined;
    return { what: status.unfinished, conflicts: status.entries.filter((entry) => entry.conflicted).length, reason: rebase?.pausedReason ?? undefined };
  });
  if (!answer?.what) return null;
  const go = (name: "gitContinue" | "gitRebaseSkip" | "gitStop") =>
    void git.run(
      async (access) => {
        const result = await access[name]();
        return { said: result.outcome ?? "Done.", result };
      },
      { name, changesFiles: true },
    );
  const stopped = Boolean(git.busy);
  return (
    <View className="gap-2 border-b-[0.5px] border-charcoal-border px-3 py-2.5">
      <View className="px-1">
        <Text weight="medium">{verbs[answer.what]}</Text>
        <Text size="meta" tone="muted">{answer.reason ?? (answer.conflicts ? "Resolve conflicts and stage the files to continue." : "Review your staged changes before continuing.")}</Text>
      </View>
      <View className="flex-row flex-wrap justify-end gap-1.5">
        <Button variant="quiet" label="Abort" busy={git.busy === "gitStop"} disabled={stopped} onPress={() => go("gitStop")} />
        {answer.what === "rebase" ? <Button label="Skip" busy={git.busy === "gitRebaseSkip"} disabled={stopped} onPress={() => go("gitRebaseSkip")} /> : null}
        <Button variant="primary" label="Continue" busy={git.busy === "gitContinue"} disabled={stopped || answer.conflicts > 0} onPress={() => go("gitContinue")} />
      </View>
    </View>
  );
}
