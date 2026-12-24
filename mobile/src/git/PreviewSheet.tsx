import { gitActionWords, type GitActionRequest } from "@misty/work/project/git_actions";
import type { ProjectGitActionPreview, ProjectGitPreviewRequest } from "@misty/work/project/project_access";
import { ChoiceRow, ConfirmSheet, Icon, PaneLoading, RowGroup, SwitchRow, Text } from "@misty/ui-native";
import { ShieldCheck, TriangleAlert } from "lucide-react-native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { projectAt } from "@/editor/projects";
import { reasonOf } from "@/model/reason";
import type { Git } from "./use_git";

/** Shows what a Git action will do before it runs. */
export function PreviewSheet({ project, git }: { project: string; git: Git }) {
  const { request } = git;
  // The sheet keeps what it was opened for while it leaves.
  const [held, setHeld] = useState<GitActionRequest>();
  if (request && request !== held) setHeld(request);
  const [shown, setShown] = useState<{ of: GitActionRequest; preview?: ProjectGitActionPreview; problem?: string }>();
  const [tries, setTries] = useState(0);
  useEffect(() => {
    if (!request) return;
    let wanted = true;
    projectAt(project)
      .gitPreviewAction(request.preview)
      .then(
        (preview) => wanted && setShown({ of: request, preview }),
        (error: unknown) => wanted && setShown({ of: request, problem: reasonOf(error) }),
      );
    return () => {
      wanted = false;
    };
  }, [project, request, tries]);
  if (!held) return null;
  const words = gitActionWords(held.preview);
  // While another choice is looked up, the last answer stays, but it can't be agreed to.
  const current = shown?.of === held;
  const { preview, problem } = shown ?? {};
  return (
    <ConfirmSheet
      open={Boolean(request)}
      onClose={() => git.ask(undefined)}
      title={preview?.title ?? words.confirm}
      confirm={words.confirm}
      danger={words.danger}
      disabled={!current || !preview || Boolean(problem || preview.blocked)}
      onConfirm={() => preview && git.confirm(held, preview)}
    >
      {!shown || (problem && current) ? (
        <View className="h-32"><PaneLoading label="Checking what will change" problem={problem} onRetry={() => { setShown(undefined); setTries((count) => count + 1); }} /></View>
      ) : preview ? (
        <>
          {preview.summary ? <Text className="px-1">{preview.summary}</Text> : null}
          <Options preview={held.preview} onChange={(next) => git.ask({ ...held, preview: next })} />
          {preview.blocked ? <Text tone="danger" accessibilityRole="alert" className="px-1">{preview.blocked}</Text> : null}
          {preview.warnings.map((warning) => (
            <View key={warning} className="flex-row gap-2 px-1">
              <Icon icon={TriangleAlert} color="tone-amber" />
              <Text size="meta" className="min-w-0 flex-1">{warning}</Text>
            </View>
          ))}
          {preview.affectedCommits.length ? (
            <View className="gap-1.5">
              <Text size="meta" tone="muted" weight="medium" className="px-1">{`Commits (${preview.affectedCommits.length})`}</Text>
              <View className="gap-1 rounded-xl bg-row-hover px-3 py-2">
                {preview.affectedCommits.map((line, index) => <Text key={index} size="meta" numberOfLines={2}>{line}</Text>)}
              </View>
            </View>
          ) : null}
          {preview.createsRecoveryPoint && !preview.blocked ? (
            <View className="flex-row gap-2 px-1">
              <Icon icon={ShieldCheck} color="tone-green" />
              <Text size="meta" tone="muted" className="min-w-0 flex-1">You can undo this afterwards.</Text>
            </View>
          ) : null}
        </>
      ) : null}
    </ConfirmSheet>
  );
}

/** Choices that change what the preview says. */
function Options({ preview, onChange }: { preview: ProjectGitPreviewRequest; onChange: (preview: ProjectGitPreviewRequest) => void }) {
  if (preview.kind === "merge") {
    const style = preview.squash ? "squash" : preview.noFf ? "commit" : "auto";
    const pick = (next: typeof style) => onChange({ ...preview, noFf: next === "commit", squash: next === "squash" });
    return (
      <View className="-mx-3">
        <RowGroup>
          <ChoiceRow label="Fast-forward if possible" selected={style === "auto"} onPress={() => pick("auto")} />
          <ChoiceRow label="Merge commit" selected={style === "commit"} onPress={() => pick("commit")} />
          <ChoiceRow label="Squash" selected={style === "squash"} onPress={() => pick("squash")} />
        </RowGroup>
      </View>
    );
  }
  if (preview.kind === "deleteBranch" || preview.kind === "worktreeRemove")
    return (
      <View className="-mx-3">
        <RowGroup>
          <SwitchRow
            label={preview.kind === "deleteBranch" ? "Delete it even if its commits aren’t merged" : "Remove it even with uncommitted changes"}
            on={preview.force ?? false}
            onChange={(force) => onChange({ ...preview, force })}
          />
        </RowGroup>
      </View>
    );
  return null;
}
