import { formatForgeError, prStateLabel } from "@misty/core/git/forgeWords";
import type { ForgePullRequest } from "@misty/core/git/repositoryTypes";
import {
  stackFailure,
  stackMatches,
  stackPending,
  stackUnread,
} from "@misty/core/git/stackReview";
import { isOfflineError } from "@misty/core/project/remoteProjectError";
import {
  allowsSinglePullRequestMerge,
  mayChangeStack,
  mergeChoices,
  mergeMethodLabels,
  pullRequestStackMergeScope,
  stackBlockers,
  stackPermission,
  stackRebaseScope,
  stackWords,
  type GitHubPRMergeMethod,
  type PullRequestStack,
  type StackAction,
} from "@misty-ui/shared/review";
import {
  Button,
  ChoiceGroup,
  ConfirmSheet,
  GroupRow,
  Notice,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import { Clock, GitMerge, GitPullRequestArrow } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { projectChanged, useProjectRead } from "@/features/build/workspaces/projectReads";
import { useAsked } from "@/state/asked";
import { requirePresenceStepUp } from "@/state/presenceLock";
import { useWorkspace } from "./AskedPage";
import { providerOf } from "./forgeItem";
import { forgeAt, targetOf } from "./reviewStore";

/** The pull requests that build on each other with this one, and whether it can still merge alone. */
export function useStack(folder: string | undefined, pull: ForgePullRequest | undefined) {
  const github =
    pull?.headSha && providerOf(pull) === "GitHub"
      ? { number: pull.number, url: pull.url, headSha: pull.headSha }
      : undefined;
  const read = useProjectRead(
    folder ?? "",
    folder && github ? `stack ${github.url} ${github.headSha}` : undefined,
    async () => ({
      stack: github && folder ? await forgeAt(folder).readPullRequestStack(targetOf(github)) : null,
    }),
  );
  const stack = read.answer?.stack;
  // Merging one out of a stack can break the others, so it waits until this is known.
  const problem = stack && pull && !stackMatches(stack, pull) ? stackUnread : read.problem;
  const single = allowsSinglePullRequestMerge({
    supportsStackActions: Boolean(github),
    hasStack: Boolean(stack),
    stackPending: stack === undefined,
    stackError: problem ?? null,
  });
  return { github: Boolean(github), stack, problem, single, reload: read.reload };
}

type Props = {
  folder: string;
  workspaceId: string;
  pull: ForgePullRequest;
  stack: PullRequestStack;
  onOpen: (number: number) => void;
  onMerged: () => void;
};

export function StackSection({ folder, workspaceId, pull, stack, onOpen, onMerged }: Props) {
  const { number, autoMerge } = pull;
  const [asking, setAsking] = useState<{ action: StackAction; open: boolean }>();
  const [said, setSaid] = useState<{ text: string; bad?: boolean }>();
  const { position, layers, blocker } = pullRequestStackMergeScope(stack, number);
  const rebase = stackRebaseScope(stack, number, autoMerge);
  const armed = autoMerge === true && stack.layers[position - 1]?.state === "open";
  const ask = (action: StackAction) => setAsking({ action, open: true });
  const close = () => setAsking((now) => now && { ...now, open: false });

  const change = async (action: StackAction, method: GitHubPRMergeMethod | null) => {
    if (action === "rebase")
      await requirePresenceStepUp("Confirm rewriting the branches of this stack");
    const { headSha } = pull;
    if (!headSha) return;
    const forge = forgeAt(folder);
    const target = targetOf({ number, url: pull.url, headSha });
    setSaid(undefined);
    try {
      if (action === "rebase") {
        const done = await forge.rebasePullRequestStack(target, stack);
        if (done !== "rebased" && done !== "unchanged") throw new Error("");
        setSaid({
          text:
            done === "rebased"
              ? `Rebased stack #${stack.number} onto ${stack.base}.`
              : `Stack #${stack.number} was already up to date.`,
        });
      } else {
        const done =
          action === "merge" && method
            ? await forge.mergePullRequestStack(target, stack, method)
            : await forge.autoMergePullRequestStack(target, stack, method, action === "enable");
        if (done === "merged") onMerged();
        else if (done === "enabled" || done === "disabled")
          setSaid({ text: `Stack auto-merge ${done} through #${number}.` });
        else setSaid({ text: stackPending, bad: true });
      }
    } catch (error) {
      // What GitHub did isn't known, so the sheet closes and nothing is tried again before it is read.
      setSaid({
        text: isOfflineError(error)
          ? formatForgeError(error, "")
          : stackFailure(formatForgeError(error, ""), action === "rebase"),
        bad: true,
      });
    } finally {
      projectChanged(folder);
    }
  };
  return (
    <View className="gap-2">
      <SectionHeading title={`Stack #${stack.number}`} count={stack.layers.length} />
      <RowGroup
        note={
          armed
            ? `Auto-merge is enabled through #${number} into ${stack.base}.`
            : blocker
              ? stackBlockers[blocker]
              : `Into ${stack.base} from ${layers.map((layer) => `#${layer.number}`).join(", ")}`
        }
      >
        {[...stack.layers].reverse().map((layer) => (
          <GroupRow
            key={layer.number}
            label={`#${layer.number} ${layer.title || layer.headBranch}`}
            line={layer.number === number ? "This pull request" : undefined}
            value={prStateLabel({
              state: layer.state,
              isDraft: layer.isDraft && layer.state === "open",
            })}
            onPress={layer.number === number ? undefined : () => onOpen(layer.number)}
          />
        ))}
      </RowGroup>
      <View className="gap-2 px-3">
        {rebase?.blocker ? (
          <Text size="meta" tone="muted" className="px-1">
            {rebase.blocker}
          </Text>
        ) : null}
        {said ? <Notice tone={said.bad ? "error" : "default"} message={said.text} /> : null}
        {pull.state.toLowerCase() === "open" ? (
          <View className="flex-row flex-wrap justify-end gap-2">
            {rebase ? (
              <Button
                icon={GitPullRequestArrow}
                label="Rebase stack"
                disabled={Boolean(rebase.blocker)}
                onPress={() => ask("rebase")}
              />
            ) : null}
            {armed ? (
              <Button label="Cancel stack auto-merge" onPress={() => ask("disable")} />
            ) : (
              <>
                {autoMerge === false ? (
                  <Button
                    icon={Clock}
                    label={`Auto-merge through #${number}`}
                    disabled={Boolean(blocker)}
                    onPress={() => ask("enable")}
                  />
                ) : null}
                <Button
                  icon={GitMerge}
                  variant="primary"
                  label={`Merge through #${number}`}
                  disabled={Boolean(blocker)}
                  onPress={() => ask("merge")}
                />
              </>
            )}
          </View>
        ) : null}
      </View>
      {asking ? (
        <ChangeStack
          key={asking.action}
          open={asking.open}
          onClose={close}
          action={asking.action}
          stack={stack}
          layers={asking.action === "rebase" ? (rebase?.layers ?? []) : layers}
          pull={pull}
          workspaceId={workspaceId}
          onConfirm={(method) => change(asking.action, method)}
        />
      ) : null}
    </View>
  );
}

function ChangeStack({
  open,
  onClose,
  action,
  stack,
  layers,
  pull,
  workspaceId,
  onConfirm,
}: {
  open: boolean;
  onClose: () => void;
  action: StackAction;
  stack: PullRequestStack;
  layers: PullRequestStack["layers"];
  pull: ForgePullRequest;
  workspaceId: string;
  onConfirm: (method: GitHubPRMergeMethod | null) => Promise<void>;
}) {
  const { computer } = useWorkspace(workspaceId);
  const options = useAsked(
    computer?.id,
    "pulls.merge.options",
    open ? { workspace: workspaceId } : undefined,
  );
  const [choice, setChoice] = useState<GitHubPRMergeMethod>();
  const { methods, selected, unavailable } = mergeChoices(options.answer, choice);
  const needsMethod = action === "merge" || action === "enable";
  const words = stackWords(action, stack, pull.number, pull.url.replace(/\/pull\/\d+$/, ""));
  const may = mayChangeStack(options.answer);
  const why = !options.answer
    ? options.problem && stackPermission.unread
    : !may
      ? stackPermission.none
      : needsMethod && unavailable
        ? stackPermission.noMethod
        : undefined;
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title={words.title}
      body={words.body}
      confirm={words.confirm}
      danger={action === "rebase"}
      disabled={!options.answer || Boolean(why)}
      onConfirm={() => onConfirm(needsMethod ? selected : null)}
    >
      {words.warning ? (
        <Text size="meta" tone="waiting" className="px-1">
          {words.warning}
        </Text>
      ) : null}
      <View className="gap-2 px-1">
        {layers.map((layer) => (
          <View key={layer.number}>
            <Text weight="medium">{`#${layer.number} ${layer.title}`}</Text>
            <Text
              size="meta"
              tone="muted"
            >{`${layer.headBranch} at ${action === "rebase" ? layer.headSha : layer.headSha.slice(0, 12)}`}</Text>
          </View>
        ))}
      </View>
      {why ? (
        <Text size="meta" tone="waiting" className="px-1">
          {why}
        </Text>
      ) : !options.answer ? (
        <Text size="meta" tone="muted" className="px-1">
          Checking stack permissions
        </Text>
      ) : needsMethod && methods.length > 1 ? (
        <ChoiceGroup
          label="Merge method"
          value={selected}
          options={methods.map((value) => ({ value, label: mergeMethodLabels[value] }))}
          onChange={setChoice}
        />
      ) : null}
    </ConfirmSheet>
  );
}
