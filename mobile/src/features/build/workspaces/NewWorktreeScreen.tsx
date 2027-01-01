import { branchRefLabel } from "@misty-ui/shared/review";
import type { WorktreeSetup } from "@misty/core/workspaces/workspaceRequests";
import {
  branchProblem,
  suggestedWorktreeBase,
  worktreeFolderName,
} from "@misty/core/workspaces/worktreeNames";
import {
  BottomSheet,
  Button,
  ButtonPair,
  ChoiceGroup,
  ConfirmSheet,
  Field,
  FormBody,
  GroupRow,
  Notice,
  RowGroup,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Folder, GitBranch } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useAsked, useDoing } from "@/state/asked";
import { askWorkspaces } from "@/state/workspaceStore";
import { AskedPage, useWorkspace } from "@/features/build/repository/AskedPage";
import type { Pages } from "@/app/shell/pages";
import { BranchChoiceSheet } from "./BranchSheet";
import { PlacePicker, placeOf, trailText, type Trail } from "./PlacePicker";

/** Makes another checkout of a repository on its computer, on a branch of its own. */
export function NewWorktreeScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "NewWorktree">) {
  const { workspaceId, branch: named, base: from, issue } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const defaults = useAsked(computer?.id, "workspaces.worktree.defaults", {
    workspace: workspaceId,
  });
  const branches = useAsked(computer?.id, "git.branches", { workspace: workspaceId });
  const [mode, setMode] = useState<"new" | "existing">("new");
  const [typed, setTyped] = useState<string>();
  const [existing, setExisting] = useState("");
  const [picked, setPicked] = useState(from);
  const [trail, setTrail] = useState<Trail>([]);
  const [sheet, setSheet] = useState<"base" | "existing" | "folder">();
  const [made, setMade] = useState<{ id: string; setup: WorktreeSetup }>();
  const [asking, setAsking] = useState(false);
  const { doing, problem, run } = useDoing();
  const { answer } = defaults;
  const close = () => setSheet(undefined);

  const start = named === undefined ? (answer?.prefix ?? "") : `${answer?.prefix ?? ""}${named}`;
  const branch = mode === "new" ? (typed ?? start).trim() : existing;
  const base =
    picked ??
    (answer?.startFromRemote && branches.answer ? suggestedWorktreeBase(branches.answer) : "");
  const place = placeOf(trail);
  const wrong = mode === "new" ? branchProblem(branch) : undefined;
  const ready = Boolean(branch) && !branch.endsWith("/") && !wrong && (answer?.beside || place);
  const show = (id: string, said?: string) =>
    navigation.replace("Workspace", { id, problem: said });
  const make = () =>
    void run("make", async () => {
      if (!computer) return;
      const { workspace, setup, setupProblem } = await askWorkspaces(
        computer.id,
        "workspaces.worktree",
        {
          workspace: workspaceId,
          branch,
          ...(mode === "existing" ? { existing: true } : base ? { base } : {}),
          ...(place ? { place } : {}),
          issue,
        },
      );
      if (!setup)
        return show(
          workspace.id,
          setupProblem && `The worktree is ready, but its setup failed: ${setupProblem}`,
        );
      setMade({ id: workspace.id, setup });
      setAsking(true);
    });
  return (
    <>
      <AskedPage
        title="New worktree"
        line={where}
        onBack={navigation.goBack}
        label="Reading the repository"
        computer={computer}
        asked={defaults}
      >
        {({ beside }) => (
          <FormBody
            contentStyle={{ paddingBottom: 18, gap: 16 }}
            footClassName="px-3"
            foot={
              <>
                {problem ? <Notice tone="error" message={problem} /> : null}
                <ButtonPair>
                  <Button
                    size="lg"
                    variant="quiet"
                    label="Cancel"
                    disabled={Boolean(doing)}
                    onPress={navigation.goBack}
                  />
                  <Button
                    size="lg"
                    variant="primary"
                    label="Create worktree"
                    busy={Boolean(doing)}
                    disabled={!ready || Boolean(made)}
                    onPress={make}
                  />
                </ButtonPair>
              </>
            }
          >
            <View className="px-3 pt-3">
              <ChoiceGroup
                label="Branch"
                value={mode}
                options={[
                  { value: "new", label: "New branch" },
                  { value: "existing", label: "Existing branch" },
                ]}
                onChange={setMode}
              />
            </View>
            {mode === "new" ? (
              <View className="px-3">
                <Field
                  autoFocus={!named}
                  label="Branch name"
                  error={wrong}
                  value={typed ?? start}
                  onChangeText={setTyped}
                  autoCapitalize="none"
                  autoCorrect={false}
                  spellCheck={false}
                  returnKeyType="done"
                />
              </View>
            ) : null}
            <RowGroup
              note={
                ready
                  ? `Its folder is named ${worktreeFolderName(branch)}.`
                  : beside
                    ? undefined
                    : "Misty isn’t allowed in the folder that holds this repository, so pick another one."
              }
            >
              {mode === "new" ? (
                <GroupRow
                  icon={GitBranch}
                  label="Start from"
                  value={
                    base ? branchRefLabel(base) : (branches.answer?.current ?? "This checkout")
                  }
                  onPress={() => setSheet("base")}
                />
              ) : (
                <GroupRow
                  icon={GitBranch}
                  label="Branch"
                  value={existing || "Pick one"}
                  onPress={() => setSheet("existing")}
                />
              )}
              <GroupRow
                icon={Folder}
                label="Folder"
                value={
                  trail.length ? trailText(trail) : beside ? "Beside the repository" : "Pick one"
                }
                onPress={() => setSheet("folder")}
              />
            </RowGroup>
          </FormBody>
        )}
      </AskedPage>
      <BranchChoiceSheet
        workspaceId={workspaceId}
        open={sheet === "base"}
        onClose={close}
        mode="base"
        value={base}
        onPick={setPicked}
      />
      <BranchChoiceSheet
        workspaceId={workspaceId}
        open={sheet === "existing"}
        onClose={close}
        mode="existing"
        value={existing}
        onPick={setExisting}
      />
      <BottomSheet
        full
        open={sheet === "folder"}
        onClose={close}
        title="Put it in"
        footer={
          <ButtonPair className="px-3 pt-2">
            <Button
              size="lg"
              variant="quiet"
              label={answer?.beside ? "Beside the repository" : "Cancel"}
              onPress={() => {
                if (answer?.beside) setTrail([]);
                close();
              }}
            />
            <Button
              size="lg"
              variant="primary"
              label="Use this folder"
              disabled={!place}
              onPress={close}
            />
          </ButtonPair>
        }
      >
        {computer ? <PlacePicker computer={computer} trail={trail} onChange={setTrail} /> : null}
      </BottomSheet>
      <ConfirmSheet
        open={asking}
        // Run or not, the worktree is there.
        onClose={() => {
          setAsking(false);
          if (made) show(made.id);
        }}
        title="Run its setup?"
        body={`The worktree is ready. ${made?.setup.file ?? ""} asks to run this in it on ${computer?.name ?? "its computer"}. Misty runs it in later worktrees too, until it changes.`}
        confirm="Run setup"
        cancel="Skip"
        onConfirm={async () => {
          if (made && computer)
            await askWorkspaces(computer.id, "workspaces.setup", {
              workspace: made.id,
              sha256: made.setup.sha256,
            });
        }}
      >
        <Text mono selectable size="meta" className="rounded-lg bg-row-hover px-3 py-2.5">
          {made?.setup.command}
        </Text>
      </ConfirmSheet>
    </>
  );
}
