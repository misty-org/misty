import { useEffect, useState } from "react";
import {
  Button,
  ChoiceGroup,
  ChoiceList,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  notify,
  PaneLoading,
  RowGroup,
  SettingsRow,
  Text,
} from "@misty-ui/desktop";
import { loadSpaceMembers, useSpacesStore, type Space } from "@/features/spaces";
import { useSpaceTeams } from "@/features/spaces/tasksBeside";
import { errorText } from "@/shared/lib/format";
import { memberCountLabel } from "@misty/work/spaces/sharedWorkspaceAccess";
import type { SharedWorkspace } from "@misty/work/spaces/sharedWorkspaces";
import { createSharedTransfer } from "./shareWorkspace";

type DestinationKind = "person" | "team";

/** Hands ownership of a shared workspace to another person or team in the Space, with a review sheet first. */
export function SharedTransferDialog({
  space,
  workspace,
  userId,
  onClose,
  onRequested,
}: {
  space: Space;
  workspace: SharedWorkspace;
  userId: string;
  onClose(): void;
  onRequested?(): void;
}) {
  const members = useSpacesStore((state) => state.membersBySpace[space.id]);
  const teams = useSpaceTeams(space.id).filter(
    (team) => !team.archived_at && team.id !== workspace.owner_team_id,
  );
  const [kind, setKind] = useState<DestinationKind>("person");
  const [pickedUserId, setPickedUserId] = useState("");
  const [pickedTeamId, setPickedTeamId] = useState("");
  const [message, setMessage] = useState("");
  const [step, setStep] = useState<"pick" | "review">("pick");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");

  useEffect(() => {
    if (!members) void loadSpaceMembers(space.id).catch(() => undefined);
  }, [members, space.id]);

  const peopleChoices = (members ?? []).filter(
    (member) => !(workspace.created_by === member.user_id && !workspace.owner_team_id),
  );
  const chosenPerson = peopleChoices.find((member) => member.user_id === pickedUserId);
  const chosenTeam = teams.find((team) => team.id === pickedTeamId);
  const hasSelection = kind === "person" ? Boolean(chosenPerson) : Boolean(chosenTeam);

  const destinationName =
    kind === "person" ? chosenPerson?.name || "Chosen person" : chosenTeam?.name || "Chosen team";

  const sendRequest = async () => {
    if (!hasSelection || busy) return;
    setBusy(true);
    setProblem("");
    try {
      await createSharedTransfer(space.id, workspace.id, {
        ...(kind === "person" ? { to_user_id: pickedUserId } : { to_team_id: pickedTeamId }),
        ...(message.trim() ? { message: message.trim() } : {}),
      });
      notify({ message: `Transfer request sent to ${destinationName}` });
      onRequested?.();
      onClose();
    } catch (error) {
      setProblem(errorText(error));
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>
            {step === "review" ? `Transfer “${workspace.name}”` : `Hand off “${workspace.name}”`}
          </DialogTitle>
          <DialogDescription>
            {step === "review"
              ? "Review what changes once the recipient accepts this transfer request."
              : "Pick a person or team in this Space to take over ownership of this shared workspace."}
          </DialogDescription>
        </DialogHeader>

        {step === "pick" ? (
          <>
            <DialogBody className="grid content-start gap-5">
              <div className="grid gap-2">
                <Text size="control" weight="medium">
                  Transfer to
                </Text>
                <ChoiceGroup
                  label="Transfer destination"
                  value={kind}
                  disabled={busy}
                  options={[
                    { value: "person", label: "Person" },
                    { value: "team", label: "Team" },
                  ]}
                  onChange={(next) => {
                    setKind(next);
                    setProblem("");
                  }}
                />
              </div>

              {kind === "person" ? (
                !members ? (
                  <PaneLoading inline label="Loading Space members" />
                ) : peopleChoices.length ? (
                  <div className="grid gap-2">
                    <Text size="control" weight="medium">
                      Space members
                    </Text>
                    <ChoiceList
                      label="Space members"
                      disabled={busy}
                      options={peopleChoices.map((member) => ({
                        value: member.user_id,
                        label: member.user_id === userId ? `${member.name} (You)` : member.name,
                        description: member.role === "owner" ? "Space owner" : "Space member",
                      }))}
                      selected={pickedUserId ? [pickedUserId] : []}
                      onSelect={setPickedUserId}
                    />
                  </div>
                ) : (
                  <Text size="meta" tone="muted" wrap>
                    No other members in this Space are available for ownership transfer.
                  </Text>
                )
              ) : teams.length ? (
                <div className="grid gap-2">
                  <Text size="control" weight="medium">
                    Space teams
                  </Text>
                  <ChoiceList
                    label="Space teams"
                    disabled={busy}
                    options={teams.map((team) => ({
                      value: team.id,
                      label: team.name,
                      description: team.private
                        ? `${memberCountLabel(team.member_count)}, private team`
                        : memberCountLabel(team.member_count),
                    }))}
                    selected={pickedTeamId ? [pickedTeamId] : []}
                    onSelect={setPickedTeamId}
                  />
                </div>
              ) : (
                <Text size="meta" tone="muted" wrap>
                  No other active teams in this Space are available for ownership transfer.
                </Text>
              )}

              <Field label="Note" hint="Optional context for the new owner.">
                <Input
                  aria-label="Transfer note"
                  placeholder="Add a note about next steps or branch status"
                  maxLength={500}
                  disabled={busy}
                  value={message}
                  onChange={(event) => setMessage(event.target.value)}
                />
              </Field>
              <FieldError message={problem || undefined} />
            </DialogBody>
            <DialogFooter>
              <Button variant="secondary" disabled={busy} onClick={onClose}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={busy || !hasSelection}
                onClick={() => setStep("review")}
              >
                Review
              </Button>
            </DialogFooter>
          </>
        ) : (
          <>
            <DialogBody className="grid content-start gap-4">
              <RowGroup>
                <SettingsRow
                  label="New owner"
                  description={
                    kind === "team" && chosenTeam
                      ? `${chosenTeam.name}, ${memberCountLabel(chosenTeam.member_count)}`
                      : destinationName
                  }
                />
                <SettingsRow
                  label="What moves"
                  description={`Conversation history, shared branch ${workspace.branch} (from ${workspace.base_branch}), and setup steps.`}
                />
                <SettingsRow
                  label="Access changes"
                  description={
                    kind === "team"
                      ? `Once accepted, everyone in ${destinationName} can open this workspace. People outside that team lose access until re-invited.`
                      : `Once accepted, access narrows to ${destinationName}. Other people and teams lose access until re-invited.`
                  }
                />
                <SettingsRow
                  label="Local folders"
                  description="Folders and uncommitted changes stay untouched on each person’s computer."
                />
                <SettingsRow
                  label="Acceptance window"
                  description={
                    kind === "team"
                      ? `An admin of ${destinationName} has 7 days to accept or decline. The workspace stays editable until then.`
                      : `${destinationName} has 7 days to accept or decline. The workspace stays editable until then.`
                  }
                />
                {message.trim() ? <SettingsRow label="Note" description={message.trim()} /> : null}
              </RowGroup>
              <FieldError message={problem || undefined} />
            </DialogBody>
            <DialogFooter>
              <Button variant="secondary" disabled={busy} onClick={() => setStep("pick")}>
                Back
              </Button>
              <Button variant="primary" disabled={busy} onClick={() => void sendRequest()}>
                Send request
              </Button>
            </DialogFooter>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
