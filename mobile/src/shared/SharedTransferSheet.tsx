import {
  createSharedWorkspaceAccessApi,
  memberCountLabel,
  transferExpiryLabel,
  type SharedWorkspaceTransfer,
} from "@misty/work/spaces/shared_workspace_access";
import type { SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import {
  BottomSheet,
  Button,
  ButtonPair,
  ChoiceGroup,
  ChoiceRow,
  Field,
  GroupRow,
  Notice,
  PaneLoading,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty/ui-native";
import { useCallback, useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { Face } from "@/chats/Face";
import { me } from "@/model/chat_store";
import { ownerServer } from "@/model/owner_server";
import { reasonOf } from "@/model/reason";
import { useShared } from "@/model/shared_store";
import { useSpace } from "@/model/space_store";
import { useTasks } from "@/model/task_store";
import { say } from "@/notices/passing";
import { nameTo, usePersonOf } from "./people";

const accessApi = createSharedWorkspaceAccessApi(ownerServer);

type DestinationKind = "person" | "team";

/** Start or respond to an ownership handoff for a shared workspace. */
export function SharedTransferSheet({
  open,
  onClose,
  workspace,
  canCreate = true,
  onChanged,
}: {
  open: boolean;
  onClose: () => void;
  workspace: SharedWorkspace;
  /** Whether the viewer can initiate a new transfer when none is pending. */
  canCreate?: boolean;
  onChanged?: () => void;
}) {
  const spaceRecord = useSpace(workspace.space_id);
  const allTeams = useTasks((state) => state.teams);
  const personOf = usePersonOf();

  const members = useMemo(
    () =>
      (spaceRecord?.members ?? []).filter(
        (member) => !(workspace.created_by === member.user_id && !workspace.owner_team_id),
      ),
    [spaceRecord?.members, workspace.created_by, workspace.owner_team_id],
  );
  const teams = useMemo(
    () =>
      allTeams.filter(
        (team) =>
          team.space_id === workspace.space_id &&
          !team.archived_at &&
          team.id !== workspace.owner_team_id,
      ),
    [allTeams, workspace.owner_team_id, workspace.space_id],
  );

  const [transfers, setTransfers] = useState<SharedWorkspaceTransfer[] | null>(null);
  const [loadProblem, setLoadProblem] = useState<string>();
  const [kind, setKind] = useState<DestinationKind>("person");
  const [pickedUserId, setPickedUserId] = useState("");
  const [pickedTeamId, setPickedTeamId] = useState("");
  const [message, setMessage] = useState("");
  const [step, setStep] = useState<"pick" | "review">("pick");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();

  const reload = useCallback(async () => {
    setLoadProblem(undefined);
    try {
      setTransfers(await accessApi.listWorkspaceTransfers(workspace.space_id, workspace.id));
    } catch (reason) {
      setLoadProblem(reasonOf(reason));
    }
  }, [workspace.id, workspace.space_id]);

  useEffect(() => {
    if (!open) return;
    setStep("pick");
    setKind("person");
    setPickedUserId("");
    setPickedTeamId("");
    setMessage("");
    setProblem(undefined);
    void reload();
  }, [open, reload]);

  const pending = transfers?.find((item) => item.status === "pending");
  const chosenMember = members.find((item) => item.user_id === pickedUserId);
  const chosenTeam = teams.find((item) => item.id === pickedTeamId);
  const hasSelection = kind === "person" ? Boolean(chosenMember) : Boolean(chosenTeam);
  const destinationName =
    kind === "person"
      ? chosenMember?.name || "Chosen person"
      : chosenTeam?.name || "Chosen team";

  const sendRequest = async () => {
    if (!hasSelection || busy) return;
    setBusy(true);
    setProblem(undefined);
    try {
      await accessApi.createTransfer(workspace.space_id, workspace.id, {
        ...(kind === "person" ? { to_user_id: pickedUserId } : { to_team_id: pickedTeamId }),
        ...(message.trim() ? { message: message.trim() } : {}),
      });
      say({ id: `transfer-sent-${workspace.id}`, message: `Transfer request sent to ${destinationName}` });
      void useShared.getState().load(workspace.space_id);
      void useShared.getState().loadSpaceTransfers(workspace.space_id);
      onChanged?.();
      onClose();
    } catch (reason) {
      setProblem(reasonOf(reason));
    } finally {
      setBusy(false);
    }
  };

  const respond = async (action: "accept" | "decline" | "cancel") => {
    if (!pending || busy) return;
    setBusy(true);
    setProblem(undefined);
    try {
      if (action === "accept") {
        await accessApi.acceptTransfer(workspace.space_id, pending.id);
        say({ id: `transfer-accept-${pending.id}`, message: `Ownership of “${workspace.name}” transferred` });
      } else if (action === "decline") {
        await accessApi.declineTransfer(workspace.space_id, pending.id);
        say({ id: `transfer-decline-${pending.id}`, message: "Transfer request declined" });
      } else {
        await accessApi.cancelTransfer(workspace.space_id, pending.id);
        say({ id: `transfer-cancel-${pending.id}`, message: "Transfer request canceled" });
      }
      void useShared.getState().load(workspace.space_id);
      void useShared.getState().loadSpaceTransfers(workspace.space_id);
      onChanged?.();
      onClose();
    } catch (reason) {
      setProblem(reasonOf(reason));
    } finally {
      setBusy(false);
    }
  };

  const pendingFrom = pending
    ? pending.from_user_id === me
      ? "You"
      : nameTo(personOf(pending.from_user_id)) !== "Someone"
        ? nameTo(personOf(pending.from_user_id))
        : pending.from_username || "Someone"
    : "";
  const pendingTarget = pending
    ? pending.to_team_id
      ? pending.to_team_name || "the chosen team"
      : pending.to_user_id === me
        ? "you"
        : nameTo(personOf(pending.to_user_id ?? "")) !== "Someone"
          ? nameTo(personOf(pending.to_user_id ?? ""))
          : pending.to_username || "the recipient"
    : "";
  const now = Date.now();

  const footer = !transfers ? null : pending ? (
    pending.can_accept ? (
      <ButtonPair className="px-3 pt-3">
        <Button
          size="lg"
          variant="secondary"
          label="Decline"
          disabled={busy}
          onPress={() => void respond("decline")}
        />
        <Button
          size="lg"
          variant="primary"
          label="Accept"
          busy={busy}
          onPress={() => void respond("accept")}
        />
      </ButtonPair>
    ) : pending.can_cancel ? (
      <ButtonPair className="px-3 pt-3">
        <Button size="lg" variant="quiet" label="Close" disabled={busy} onPress={onClose} />
        <Button
          size="lg"
          variant="danger"
          label="Cancel request"
          busy={busy}
          onPress={() => void respond("cancel")}
        />
      </ButtonPair>
    ) : (
      <View className="px-3 pt-3">
        <Button size="lg" variant="primary" label="Done" onPress={onClose} />
      </View>
    )
  ) : !canCreate ? (
    <View className="px-3 pt-3">
      <Button size="lg" variant="primary" label="Done" onPress={onClose} />
    </View>
  ) : step === "pick" ? (
    <ButtonPair className="px-3 pt-3">
      <Button size="lg" variant="quiet" label="Cancel" disabled={busy} onPress={onClose} />
      <Button
        size="lg"
        variant="primary"
        label="Review"
        disabled={busy || !hasSelection}
        onPress={() => setStep("review")}
      />
    </ButtonPair>
  ) : (
    <ButtonPair className="px-3 pt-3">
      <Button
        size="lg"
        variant="quiet"
        label="Back"
        disabled={busy}
        onPress={() => setStep("pick")}
      />
      <Button
        size="lg"
        variant="primary"
        label="Send request"
        busy={busy}
        onPress={() => void sendRequest()}
      />
    </ButtonPair>
  );

  return (
    <BottomSheet
      open={open}
      onClose={busy ? () => {} : onClose}
      title={
        pending
          ? "Pending transfer"
          : step === "review"
            ? "Review transfer"
            : "Transfer ownership"
      }
      full
      footer={footer}
    >
      {!transfers ? (
        <View className="py-8">
          <PaneLoading label="Loading transfer status" problem={loadProblem} onRetry={() => void reload()} />
        </View>
      ) : pending ? (
        <View className="gap-4 pb-4">
          <RowGroup>
            <GroupRow
              label="Requested by"
              value={pendingFrom}
            />
            <GroupRow
              label="New owner"
              value={pendingTarget}
            />
            <GroupRow
              label="Acceptance window"
              value={transferExpiryLabel(pending.expires_at, now)}
            />
            <GroupRow
              label="What moves"
              line={`Conversation history, shared branch ${workspace.branch}, and setup steps.`}
            />
            <GroupRow
              label="Access changes"
              line={`Once accepted, access narrows to ${pendingTarget}. People outside lose access until re-invited.`}
            />
            {pending.message ? (
              <GroupRow label="Note" line={pending.message} />
            ) : null}
          </RowGroup>
          {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        </View>
      ) : !canCreate ? (
        <View className="px-4 py-6">
          <Text size="meta" tone="muted">
            There is no pending ownership transfer for this workspace.
          </Text>
        </View>
      ) : step === "pick" ? (
        <View className="gap-5 pb-4">
          <View className="gap-2 px-3">
            <ChoiceGroup
              label="Transfer destination"
              value={kind}
              options={[
                { value: "person", label: "Person" },
                { value: "team", label: "Team" },
              ]}
              onChange={(next) => {
                setKind(next);
                setProblem(undefined);
              }}
            />
          </View>

          {kind === "person" ? (
            <View className="gap-1">
              <SectionHeading title="Space members" count={members.length || undefined} />
              {members.length ? (
                <RowGroup>
                  {members.map((member) => {
                    const person = personOf(member.user_id);
                    return (
                      <ChoiceRow
                        key={member.user_id}
                        face={<Face person={person} size="sm" />}
                        label={member.user_id === me ? `${member.name} (You)` : member.name}
                        line={member.role === "owner" ? "Space owner" : "Space member"}
                        selected={pickedUserId === member.user_id}
                        onPress={() => setPickedUserId(member.user_id)}
                      />
                    );
                  })}
                </RowGroup>
              ) : (
                <Text size="meta" tone="muted" className="px-4">
                  No other members in this Space are available.
                </Text>
              )}
            </View>
          ) : (
            <View className="gap-1">
              <SectionHeading title="Space teams" count={teams.length || undefined} />
              {teams.length ? (
                <RowGroup>
                  {teams.map((team) => (
                    <ChoiceRow
                      key={team.id}
                      label={team.name}
                      line={
                        team.private
                          ? `${memberCountLabel(team.member_count)}, private team`
                          : memberCountLabel(team.member_count)
                      }
                      selected={pickedTeamId === team.id}
                      onPress={() => setPickedTeamId(team.id)}
                    />
                  ))}
                </RowGroup>
              ) : (
                <Text size="meta" tone="muted" className="px-4">
                  No other active teams in this Space are available.
                </Text>
              )}
            </View>
          )}

          <View className="px-3">
            <Field
              label="Note"
              hint="Optional context for the new owner."
              placeholder="Add next steps or branch notes"
              maxLength={500}
              value={message}
              onChangeText={setMessage}
            />
          </View>
          {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        </View>
      ) : (
        <View className="gap-4 pb-4">
          <RowGroup>
            <GroupRow
              label="New owner"
              value={
                kind === "team" && chosenTeam
                  ? `${chosenTeam.name}, ${memberCountLabel(chosenTeam.member_count)}`
                  : destinationName
              }
            />
            <GroupRow
              label="What moves"
              line={`Conversation history, shared branch ${workspace.branch} (from ${workspace.base_branch}), and setup steps.`}
            />
            <GroupRow
              label="Access changes"
              line={
                kind === "team"
                  ? `Once accepted, everyone in ${destinationName} can open this workspace. People outside that team lose access until re-invited.`
                  : `Once accepted, access narrows to ${destinationName}. Other people and teams lose access until re-invited.`
              }
            />
            <GroupRow
              label="Local folders"
              line="Folders and uncommitted changes stay untouched on each person’s computer."
            />
            <GroupRow
              label="Acceptance window"
              line="Expires in 7 days. The workspace stays editable until accepted."
            />
            {message.trim() ? <GroupRow label="Note" line={message.trim()} /> : null}
          </RowGroup>
          {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        </View>
      )}
    </BottomSheet>
  );
}
