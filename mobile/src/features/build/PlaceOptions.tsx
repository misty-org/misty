import {
  folderPlace,
  machineSizes,
  machineState,
  type MachineSizeInfo,
} from "@misty/agent-kit/build/machines";
import { formatBytes } from "@misty/core/files/fileKinds";
import { diskPathOf } from "@misty/core/project/remoteFolder";
import { branchProblem, suggestedWorktreeBase } from "@misty/core/workspaces/worktreeNames";
import { branchRefLabel } from "@misty-ui/shared/review";
import {
  ActionSheet,
  ChoiceGroup,
  Field,
  GroupRow,
  Icon,
  Notice,
  OptionRow,
  RowGroup,
  SectionHeading,
} from "@misty-ui/mobile";
import { Cpu, Folder, FolderGit2, GitBranch, Monitor } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useAsked } from "@/state/asked";
import { useLoaded } from "@/state/loaded";
import type { Computer, Workspace } from "@/state/types";
import { BranchChoiceSheet, BranchSheet } from "@/features/build/workspaces/BranchSheet";
import { findFolder } from "@/features/build/workspaces/projects";
import { OWN_COMPUTER_LINE, placeName, sizeName } from "./chat_work/machineWords";
import { mainWorkspace, type StartPlace } from "./startPlace";

/** What was picked in the sheet so far. What is left out follows the folder. */
export type PickedPlace = Partial<StartPlace> & { mode?: "new" | "existing" };

const sizeLine = (info: MachineSizeInfo) =>
  `${info.cpus} CPUs, ${formatBytes(info.memory_mib * 1024 * 1024)} of memory`;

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
  const usual = useLoaded(online && workspace ? `${online} ${workspace.id}` : "", async () =>
    folderPlace(
      diskPathOf(await findFolder(await mainWorkspace(online ?? "", workspace?.id ?? ""))),
      online,
    ),
  );
  // Any chat's answer says whether this computer can run one at all.
  const machine = useLoaded(online ?? "", async () => {
    const [state, { sizes }] = await Promise.all([
      machineState({ conversation: "new" }, online),
      machineSizes(online),
    ]);
    return { available: state.available, reason: state.reason, sizes };
  });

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
  const noMachine =
    noTree ??
    (machine.problem && !machine.answer
      ? machine.problem
      : machine.answer?.available === false
        ? machine.answer.reason || "This computer can’t run one"
        : undefined);

  const place = picked.place ?? usual.answer?.place ?? "folder";
  const existing = picked.mode === "existing";
  const branch = picked.branch ?? "";
  const at: StartPlace = {
    place,
    size: picked.size ?? usual.answer?.size,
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
      ? !picked.place && usual.loading && !usual.answer
        ? "Misty is still reading where this folder’s chats work. Try again in a moment."
        : undefined
      : ((place === "machine" ? noMachine : noTree) ??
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
    noMachine,
    sizes: machine.answer?.sizes ?? [],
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
  const { at, wrong, away, noTree, noMachine, sizes, prefix, current } = start;
  const [sheet, setSheet] = useState<"base" | "existing" | "switch" | "size">();
  const close = () => setSheet(undefined);
  const put = (next: PickedPlace) => onPick({ ...picked, ...next });
  const mode = picked.mode ?? "new";
  const mine = at.place !== "folder";
  return (
    <View className="gap-2">
      <View accessibilityRole="radiogroup" accessibilityLabel="Where it works">
        <SectionHeading title="Where it works" />
        <OptionRow
          label={placeName.folder}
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
          label={placeName.worktree}
          line={noTree ?? "In a copy of its own, on a branch of its own"}
          mark={<Icon icon={FolderGit2} color="cream-muted" />}
          disabled={Boolean(noTree)}
          selected={at.place === "worktree"}
          onPress={() => put({ place: "worktree" })}
        />
        <OptionRow
          label={placeName.machine}
          line={noMachine ?? OWN_COMPUTER_LINE}
          mark={<Icon icon={Monitor} color="cream-muted" />}
          disabled={Boolean(noMachine)}
          selected={at.place === "machine"}
          onPress={() => put({ place: "machine" })}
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
          {at.place === "machine" && at.size ? (
            <GroupRow
              icon={Cpu}
              label="Size"
              value={sizeName[at.size]}
              acts
              onPress={() => setSheet("size")}
            />
          ) : null}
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
      <ActionSheet
        open={sheet === "size"}
        onClose={close}
        label="Size"
        rows={sizes
          .filter((info) => info.fits)
          .map((info) => ({
            label: sizeName[info.size],
            detail: sizeLine(info),
            selected: info.size === at.size,
            onPress: () => put({ size: info.size }),
          }))}
      />
    </View>
  );
}
