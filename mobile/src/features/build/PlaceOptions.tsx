import { branchProblem, suggestedWorktreeBase } from "@misty/core/workspaces/worktreeNames";
import { branchRefLabel } from "@misty-ui/shared/review";
import {
  ChoiceGroup,
  Field,
  GroupRow,
  Icon,
  Notice,
  OptionRow,
  RowGroup,
  SectionHeading,
} from "@misty-ui/mobile";
import { Folder, FolderGit2, GitBranch } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useAsked } from "@/state/asked";
import type { Computer, Workspace } from "@/state/types";
import { BranchChoiceSheet, BranchSheet } from "@/features/build/workspaces/BranchSheet";
import type { StartPlace } from "./startPlace";

/** What was picked in the sheet so far. What is left out follows the folder. */
export type PickedPlace = Partial<StartPlace> & { mode?: "new" | "existing" };

/** Where a new conversation can work, as its computer says, and what is picked. */
export function useStartPlace(
  open: boolean,
  workspace: Workspace | undefined,
  computer: Computer | undefined,
  picked: PickedPlace,
) {
  const online = open && computer?.online ? computer.id : undefined;
  const about = workspace ? { workspace: workspace.id } : undefined;
  const defaults = useAsked(online, "workspaces.worktree.defaults", about);
  const branches = useAsked(online, "git.branches", about);

  const away = computer?.online
    ? undefined
    : `${computer?.name ?? "Its computer"} has to be on for this`;
  const noTree =
    away ??
    (defaults.problem && !defaults.answer
      ? defaults.problem
      : defaults.answer?.beside === false
        ? "Misty isn’t allowed in the folder that holds this repository. Make the worktree on the workspace’s page."
        : undefined);

  const place = picked.place ?? (defaults.answer?.usual ? "worktree" : "folder");
  const existing = picked.mode === "existing";
  const branch = picked.branch ?? "";
  const at: StartPlace = {
    place,
    ...(existing ? { existing: picked.existing } : {}),
    branch,
    base:
      picked.base ??
      (defaults.answer?.startFromRemote && branches.answer
        ? suggestedWorktreeBase(branches.answer) || undefined
        : undefined),
  };
  /** Why it can't start like this. */
  const wrong =
    place === "folder"
      ? !picked.place && defaults.loading && !defaults.answer
        ? "Misty is still reading where this folder’s chats work. Try again in a moment."
        : undefined
      : (noTree ??
        (existing
          ? picked.existing
            ? undefined
            : "Pick a branch."
          : branch.endsWith("/")
            ? "Finish the branch’s name."
            : branchProblem(branch)));
  return {
    at,
    wrong,
    away: Boolean(away),
    noTree,
    prefix: defaults.answer?.prefix ?? "",
    current: branches.answer?.current ?? undefined,
  };
}

/** Picks where a new conversation's commands run, and the branch it works on. */
export function PlaceOptions({
  workspace,
  picked,
  onPick,
  start,
}: {
  workspace: Workspace;
  picked: PickedPlace;
  onPick: (picked: PickedPlace) => void;
  start: ReturnType<typeof useStartPlace>;
}) {
  const { at, wrong, away, noTree, prefix, current } = start;
  const [sheet, setSheet] = useState<"base" | "existing" | "switch">();
  const close = () => setSheet(undefined);
  const put = (next: PickedPlace) => onPick({ ...picked, ...next });
  const mode = picked.mode ?? "new";
  const mine = at.place !== "folder";
  return (
    <View className="gap-2">
      <View accessibilityRole="radiogroup" accessibilityLabel="Where it works">
        <SectionHeading title="Where it works" />
        <OptionRow
          label="This folder"
          line={
            away
              ? "In the folder as it is, once its computer is back"
              : "In the folder as it is, with what is changed there"
          }
          mark={<Icon icon={Folder} color="cream-muted" />}
          selected={at.place === "folder"}
          onPress={() => put({ place: "folder" })}
        />
        <OptionRow
          label="A worktree"
          line={noTree ?? "In a copy of its own, on a branch of its own"}
          mark={<Icon icon={FolderGit2} color="cream-muted" />}
          disabled={Boolean(noTree)}
          selected={at.place === "worktree"}
          onPress={() => put({ place: "worktree" })}
        />
      </View>
      {mine ? (
        <>
          <View className="px-3">
            <ChoiceGroup
              label="Branch"
              value={mode}
              options={[
                { value: "new", label: "New branch" },
                { value: "existing", label: "Existing branch" },
              ]}
              onChange={(next) => put({ mode: next })}
            />
          </View>
          {mode === "new" ? (
            <View className="px-3">
              <Field
                label="Branch name"
                hint="Leave it empty to name it after your message."
                placeholder={`${prefix}name`}
                error={at.branch ? branchProblem(at.branch) : undefined}
                value={at.branch}
                onChangeText={(branch) => put({ branch })}
                autoCapitalize="none"
                autoCorrect={false}
                spellCheck={false}
                returnKeyType="done"
              />
            </View>
          ) : null}
        </>
      ) : null}
      {mine || current ? (
        <RowGroup>
          {!mine ? (
            <GroupRow
              icon={GitBranch}
              label="Branch"
              value={current}
              onPress={() => setSheet("switch")}
            />
          ) : mode === "new" ? (
            <GroupRow
              icon={GitBranch}
              label="Start from"
              value={at.base ? branchRefLabel(at.base) : (current ?? "This checkout")}
              onPress={() => setSheet("base")}
            />
          ) : (
            <GroupRow
              icon={GitBranch}
              label="Branch"
              value={at.existing || "Pick one"}
              onPress={() => setSheet("existing")}
            />
          )}
        </RowGroup>
      ) : null}
      {mine && wrong ? <Notice message={wrong} className="mx-3" /> : null}
      <BranchSheet workspaceId={workspace.id} open={sheet === "switch"} onClose={close} />
      <BranchChoiceSheet
        workspaceId={workspace.id}
        open={sheet === "base"}
        onClose={close}
        mode="base"
        value={at.base ?? ""}
        onPick={(base) => put({ base })}
      />
      <BranchChoiceSheet
        workspaceId={workspace.id}
        open={sheet === "existing"}
        onClose={close}
        mode="existing"
        value={at.existing ?? ""}
        onPick={(existing) => put({ existing })}
      />
    </View>
  );
}
