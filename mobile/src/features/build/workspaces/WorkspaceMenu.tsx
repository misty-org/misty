import { MAX_WORKSPACE_NAME } from "@misty/core/workspaces/workspaceList";
import type { ListedRepository } from "@misty/core/workspaces/workspaceRequests";
import { ActionSheet, afterSheet, ConfirmSheet, TextField } from "@misty-ui/mobile";
import { EyeOff, FolderInput, Pencil, Pin, PinOff, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { currentSpaceId, useChats } from "@/state/chatStore";
import { askWorkspaces, moveWorkspaceToSpace, renameWorkspace } from "@/state/workspaceStore";
import type { Workspace } from "@/state/types";

/** Naming a workspace, moving it to another Space, pinning its repository, and taking it off the list. */
export function WorkspaceMenu({
  workspace,
  repository,
  open,
  onClose,
  onProblem,
  onGone,
}: {
  workspace?: Workspace;
  /** Given when the workspace is this repository's main checkout. */
  repository?: ListedRepository;
  open: boolean;
  onClose: () => void;
  onProblem: (work: () => Promise<unknown>) => void;
  /** It was taken off the list, moved to another Space, or deleted. */
  onGone?: () => void;
}) {
  const spaces = useChats((state) => state.spaces);
  const [step, setStep] = useState<"rename" | "move" | "archive" | "delete">();
  const [name, setName] = useState("");
  // What a sheet says stays while it leaves.
  const [held, setHeld] = useState({ workspace, repository });
  if (open && (held.workspace !== workspace || held.repository !== repository))
    setHeld({ workspace, repository });
  const on = held.workspace;
  if (!on) return null;
  const pinned = held.repository?.pinned;
  const canMove = spaces.length > 1 || (!on.spaceId && spaces.length > 0);
  const change = (what: Parameters<typeof askWorkspaces<"workspaces.change">>[2]["change"]) =>
    askWorkspaces(on.computerId, "workspaces.change", { workspace: on.id, change: what });
  const along =
    (held.repository?.checkouts.filter((item) => item.workspace && item.workspace !== on.id)
      .length ?? 0) > 0
      ? " Its other worktrees go along."
      : "";
  const close = () => setStep(undefined);
  return (
    <>
      <ActionSheet
        open={open}
        onClose={onClose}
        label={on.name}
        rows={[
          {
            label: "Rename",
            icon: Pencil,
            onPress: () =>
              afterSheet(() => {
                setName(on.name);
                setStep("rename");
              }),
          },
          ...(canMove
            ? [
                {
                  label: "Move to Space",
                  icon: FolderInput,
                  onPress: () => afterSheet(() => setStep("move")),
                },
              ]
            : []),
          ...(held.repository
            ? [
                {
                  label: pinned ? "Unpin" : "Pin to the top",
                  icon: pinned ? PinOff : Pin,
                  onPress: () => onProblem(() => change({ pinned: !pinned })),
                },
              ]
            : []),
          {
            label: "Remove from the list",
            icon: EyeOff,
            onPress: () => afterSheet(() => setStep("archive")),
          },
          {
            label: "Delete workspace",
            icon: Trash2,
            danger: true,
            onPress: () => afterSheet(() => setStep("delete")),
          },
        ]}
      />
      <ActionSheet
        open={step === "move"}
        onClose={close}
        title="Move to Space"
        rows={spaces.map((space) => ({
          label: space.name,
          selected: space.id === on.spaceId,
          onPress: () => {
            if (space.id === on.spaceId) return;
            onProblem(async () => {
              await moveWorkspaceToSpace(on, space.id);
              if (space.id !== currentSpaceId()) onGone?.();
            });
          },
        }))}
      />
      <ConfirmSheet
        open={step === "rename"}
        onClose={close}
        title="Rename workspace"
        confirm="Rename"
        disabled={!name.trim() || name.trim() === on.name}
        onConfirm={() => renameWorkspace(on, name.trim())}
      >
        {(submit) => (
          <TextField
            label="Name"
            value={name}
            onChangeText={setName}
            maxLength={MAX_WORKSPACE_NAME}
            autoFocus
            autoCorrect={false}
            returnKeyType="done"
            submitBehavior="submit"
            onSubmitEditing={submit}
          />
        )}
      </ConfirmSheet>
      <ConfirmSheet
        open={step === "archive"}
        onClose={close}
        title={`Remove ${on.name} from the list?`}
        body={`You can put it back from the list of workspaces.${along} Files on disk are not deleted.`}
        confirm="Remove"
        onConfirm={async () => {
          await change({ archived: true });
          onGone?.();
        }}
      />
      <ConfirmSheet
        open={step === "delete"}
        onClose={close}
        title={`Delete ${on.name}?`}
        body={`The workspace is gone from all your devices.${along} Files on disk are not deleted.`}
        confirm="Delete"
        danger
        onConfirm={async () => {
          await change({ deleted: true });
          onGone?.();
        }}
      />
    </>
  );
}
