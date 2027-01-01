import {
  createSharedWorkspaceAccessApi,
  inviteKindLabel,
  inviteTargetDisplay,
  memberCountLabel,
  parseInviteList,
  toSharedInviteTarget,
  transferExpiryLabel,
  type QueuedInviteTarget,
  type SharedWorkspaceAccess,
} from "@misty/live/spaces/sharedWorkspaceAccess";
import {
  memberOf,
  type SharedAccessScope,
  type SharedWorkspace,
} from "@misty/live/spaces/sharedWorkspaces";
import {
  Badge,
  BottomSheet,
  Button,
  ChoiceGroup,
  Field,
  GroupRow,
  Icon,
  IconButton,
  Notice,
  PaneLoading,
  PropertyChip,
  RowGroup,
  SectionHeading,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import { Plus, X } from "lucide-react-native";
import { useCallback, useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { Face } from "@/features/spaces/chats/Face";
import { me as currentMe } from "@/state/chatStore";
import { ownerServer } from "@/state/ownerServer";
import { reasonOf } from "@/state/reason";
import { useShared } from "@/state/sharedStore";
import { useSpace } from "@/state/spaceStore";
import { useTasks } from "@/state/taskStore";
import { say } from "@/features/settings/notices/passing";
import { nameTo, usePersonOf } from "./people";

const accessApi = createSharedWorkspaceAccessApi(ownerServer);

function inviteActionLabel(count: number): string {
  if (count <= 0) return "Invite";
  if (count === 1) return "Invite 1 person";
  return `Invite ${count} people`;
}

/** View and manage who can access a shared workspace: scope, batch invites, and teams. */
export function SharedAccessSheet({
  open,
  onClose,
  workspace,
}: {
  open: boolean;
  onClose: () => void;
  workspace: SharedWorkspace;
}) {
  const space = useSpace(workspace.space_id)?.space;
  const allTeams = useTasks((state) => state.teams);
  const teams = useMemo(
    () => allTeams.filter((team) => team.space_id === workspace.space_id && !team.archived_at),
    [allTeams, workspace.space_id],
  );
  const personOf = usePersonOf();

  const [access, setAccess] = useState<SharedWorkspaceAccess | null>(null);
  const [loadProblem, setLoadProblem] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [draft, setDraft] = useState("");
  const [queued, setQueued] = useState<QueuedInviteTarget[]>([]);
  const [inviteProblem, setInviteProblem] = useState<string>();

  const reload = useCallback(async () => {
    setLoadProblem(undefined);
    try {
      setAccess(await accessApi.getAccess(workspace.space_id, workspace.id));
    } catch (reason) {
      setLoadProblem(reasonOf(reason));
    }
  }, [workspace.id, workspace.space_id]);

  useEffect(() => {
    if (!open) return;
    setDraft("");
    setQueued([]);
    setInviteProblem(undefined);
    void reload();
  }, [open, reload]);

  const queueDraft = (raw: string): QueuedInviteTarget[] | null => {
    const { targets, error } = parseInviteList(raw, { allowGitHub: true });
    if (error) {
      setInviteProblem(error);
      return null;
    }
    if (!targets.length) return queued;
    const seen = new Set(queued.map((item) => item.key));
    const next = [...queued];
    for (const item of targets) {
      if (!seen.has(item.key)) {
        seen.add(item.key);
        next.push(item);
      }
    }
    setQueued(next);
    setDraft("");
    setInviteProblem(undefined);
    return next;
  };

  const changeScope = async (scope: SharedAccessScope) => {
    if (!access || scope === access.access_scope || busy) return;
    setBusy(true);
    try {
      const updated = await accessApi.setScope(workspace.space_id, workspace.id, {
        access_scope: scope,
      });
      setAccess(updated);
      void useShared.getState().load(workspace.space_id);
      say({
        id: `shared-access-scope-${workspace.id}`,
        message:
          scope === "restricted"
            ? "Access narrowed to invited people and teams"
            : `Everyone in ${space?.name || "this Space"} now has access`,
      });
    } catch (reason) {
      say({ id: `shared-access-err-${Date.now()}`, tone: "error", message: reasonOf(reason) });
    } finally {
      setBusy(false);
    }
  };

  const sendInvites = async () => {
    if (busy) return;
    const list = draft.trim() ? queueDraft(draft) : queued;
    if (!list || !list.length) return;
    setBusy(true);
    setInviteProblem(undefined);
    try {
      const result = await accessApi.batchInvite(
        workspace.space_id,
        workspace.id,
        list.map(toSharedInviteTarget),
      );
      setAccess(result.access);
      void useShared.getState().load(workspace.space_id);
      const ok = result.results.filter(
        (item) => item.outcome === "added" || item.outcome === "invited",
      ).length;
      const failed = result.results.filter((item) => item.outcome === "error");
      const failedIds = new Set(failed.map((item) => item.identifier.toLowerCase()));
      setQueued(list.filter((item) => failedIds.has(item.identifier.toLowerCase())));
      if (failed.length) {
        setInviteProblem(failed.map((item) => `${item.identifier}: ${item.error}`).join(" "));
      }
      if (ok > 0) {
        say({
          id: `shared-access-invite-${workspace.id}`,
          message: ok === 1 ? "Access updated for 1 person" : `Access updated for ${ok} people`,
        });
      }
    } catch (reason) {
      setInviteProblem(reasonOf(reason));
    } finally {
      setBusy(false);
    }
  };

  const toggleTeam = async (teamId: string, on: boolean) => {
    if (!access || busy) return;
    setBusy(true);
    try {
      if (on && access.access_scope === "space") {
        const teamIds = [...new Set([...access.teams.map((item) => item.team_id), teamId])];
        setAccess(
          await accessApi.setScope(workspace.space_id, workspace.id, {
            access_scope: "restricted",
            team_ids: teamIds,
          }),
        );
      } else if (on) {
        setAccess(await accessApi.addTeam(workspace.space_id, workspace.id, teamId));
      } else {
        setAccess(await accessApi.removeTeam(workspace.space_id, workspace.id, teamId));
      }
      void useShared.getState().load(workspace.space_id);
    } catch (reason) {
      say({ id: `shared-access-team-err-${Date.now()}`, tone: "error", message: reasonOf(reason) });
    } finally {
      setBusy(false);
    }
  };

  const removeMember = async (memberUserId: string) => {
    if (busy) return;
    setBusy(true);
    try {
      setAccess(await accessApi.removeMember(workspace.space_id, workspace.id, memberUserId));
      void useShared.getState().load(workspace.space_id);
    } catch (reason) {
      say({
        id: `shared-access-member-err-${Date.now()}`,
        tone: "error",
        message: reasonOf(reason),
      });
    } finally {
      setBusy(false);
    }
  };

  const cancelInvite = async (inviteId: string) => {
    if (busy) return;
    setBusy(true);
    try {
      setAccess(await accessApi.cancelInvite(workspace.space_id, workspace.id, inviteId));
      void useShared.getState().load(workspace.space_id);
    } catch (reason) {
      say({
        id: `shared-access-cancel-err-${Date.now()}`,
        tone: "error",
        message: reasonOf(reason),
      });
    } finally {
      setBusy(false);
    }
  };

  const attachedTeams = new Set(access?.teams.map((item) => item.team_id) ?? []);
  const mine = memberOf(workspace, currentMe);
  const toggleQuestionSharing = async (allow: boolean) => {
    if (busy) return;
    setBusy(true);
    const notice = `shared-access-questions-${workspace.id}`;
    try {
      const updated = await useShared.getState().setQuestionSharing(workspace, allow);
      say({
        id: notice,
        message: allow
          ? "Teammates can now answer plain questions from your agent"
          : "Only you can answer questions from your agent",
        action: {
          label: "Undo",
          onPress: () =>
            void useShared
              .getState()
              .setQuestionSharing(updated, !allow)
              .catch((reason: unknown) =>
                say({ id: notice, tone: "error", message: reasonOf(reason) }),
              ),
        },
      });
    } catch (reason) {
      say({ id: notice, tone: "error", message: reasonOf(reason) });
    } finally {
      setBusy(false);
    }
  };
  const queuedCount = queued.length + (draft.trim() ? 1 : 0);
  const hasGitHub = queued.some((item) => item.kind === "github_handle" || item.ambiguous);
  const now = Date.now();

  return (
    <BottomSheet
      open={open}
      onClose={busy ? () => {} : onClose}
      title="Workspace access"
      full
      footer={
        <View className="px-3 pt-3">
          <Button size="lg" variant="primary" label="Done" disabled={busy} onPress={onClose} />
        </View>
      }
    >
      {!access ? (
        <View className="py-8">
          <PaneLoading label="Loading access" problem={loadProblem} onRetry={() => void reload()} />
        </View>
      ) : (
        <View className="gap-5 pb-4">
          {mine && !workspace.archived_at ? (
            <View className="gap-1">
              <SectionHeading title="Your agent’s questions" />
              <RowGroup note="Off by default. Permission requests, plans, and secrets always stay with you.">
                <SwitchRow
                  label="Let teammates answer plain questions from my agent"
                  line="Teammates’ answers are outside text and never grant permissions."
                  on={Boolean(mine.allow_teammate_answers)}
                  disabled={busy}
                  onChange={(checked) => void toggleQuestionSharing(checked)}
                />
              </RowGroup>
            </View>
          ) : null}
          <View className="gap-2 px-3">
            <ChoiceGroup
              label="Workspace access scope"
              value={access.access_scope}
              options={[
                { value: "space", label: "Everyone in Space" },
                { value: "restricted", label: "Invited & teams" },
              ]}
              onChange={(next) => {
                if (access.can_manage) void changeScope(next);
              }}
            />
            <Text size="meta" tone="muted" className="px-1">
              {access.access_scope === "restricted"
                ? "Only the owner, invited people, and members of chosen teams can open or queue work here."
                : `Everyone in ${space?.name || "this Space"} can read chats and join this workspace.`}
            </Text>
          </View>

          {access.can_manage ? (
            <View className="gap-2.5 px-3">
              <Field
                label="Invite people"
                placeholder="Email, @username, or github:handle"
                autoCapitalize="none"
                autoCorrect={false}
                returnKeyType="done"
                value={draft}
                error={inviteProblem}
                onChangeText={(value) => {
                  setDraft(value);
                  setInviteProblem(undefined);
                }}
                onSubmitEditing={() => {
                  if (draft.trim()) queueDraft(draft);
                }}
                end={
                  <IconButton
                    label="Add to invite queue"
                    icon={Plus}
                    disabled={busy || !draft.trim()}
                    onPress={() => queueDraft(draft)}
                  />
                }
              />
              {queued.length ? (
                <View className="flex-row flex-wrap gap-1.5">
                  {queued.map((item) => (
                    <PropertyChip
                      key={item.key}
                      label={`Remove ${item.display}`}
                      value={`${item.display}, ${inviteKindLabel(item.kind)}`}
                      mark={<Icon icon={X} size="detail" color="cream-muted" />}
                      onPress={() =>
                        setQueued((nowList) => nowList.filter((entry) => entry.key !== item.key))
                      }
                    />
                  ))}
                </View>
              ) : null}
              {hasGitHub ? (
                <Text size="meta" tone="muted" className="px-1">
                  People invited by GitHub handle may not receive an email notification.
                </Text>
              ) : null}
              <Button
                size="lg"
                variant="primary"
                label={inviteActionLabel(queuedCount)}
                busy={busy}
                disabled={queuedCount === 0}
                onPress={() => void sendInvites()}
              />
            </View>
          ) : null}

          {teams.length || access.teams.length ? (
            <View className="gap-1">
              <SectionHeading title="Teams" count={access.teams.length || undefined} />
              <RowGroup
                note={
                  access.access_scope === "space"
                    ? "Turning on a team narrows access to that team and any invited people."
                    : "Every member of an enabled team gets access automatically."
                }
              >
                {(access.can_manage
                  ? teams
                  : access.teams.map((item) => ({
                      id: item.team_id,
                      name: item.name,
                      key: item.key,
                      member_count: item.member_count,
                    }))
                ).map((team) => {
                  const attached = attachedTeams.has(team.id);
                  const isOwnerTeam = access.owner_team_id === team.id;
                  return access.can_manage ? (
                    <SwitchRow
                      key={team.id}
                      label={team.name}
                      line={
                        isOwnerTeam
                          ? `${memberCountLabel(team.member_count)}, owner`
                          : memberCountLabel(team.member_count)
                      }
                      on={attached || isOwnerTeam}
                      disabled={busy || isOwnerTeam}
                      onChange={(checked) => void toggleTeam(team.id, checked)}
                    />
                  ) : (
                    <GroupRow
                      key={team.id}
                      label={team.name}
                      line={memberCountLabel(team.member_count)}
                      end={
                        <Badge
                          label={isOwnerTeam ? "Owner" : team.key}
                          tone={isOwnerTeam ? "blue" : undefined}
                        />
                      }
                    />
                  );
                })}
              </RowGroup>
            </View>
          ) : null}

          <View className="gap-1">
            <SectionHeading title="People with access" count={access.members.length} />
            <RowGroup>
              {access.members.map((member) => {
                const person = personOf(member.user_id);
                const label =
                  person.name !== "Someone" ? nameTo(person) : member.username || "Someone";
                return (
                  <GroupRow
                    key={member.user_id}
                    face={<Face person={person} size="sm" />}
                    label={label}
                    line={member.is_owner ? "Owner" : "Member"}
                    end={
                      member.is_owner ? (
                        <Badge label="Owner" tone="blue" />
                      ) : access.can_manage ? (
                        <IconButton
                          label={`Remove ${label}`}
                          icon={X}
                          disabled={busy}
                          onPress={() => void removeMember(member.user_id)}
                        />
                      ) : undefined
                    }
                  />
                );
              })}
            </RowGroup>
          </View>

          {access.invites.length ? (
            <View className="gap-1">
              <SectionHeading title="Pending invites" count={access.invites.length} />
              <RowGroup>
                {access.invites.map((invite) => (
                  <GroupRow
                    key={invite.id}
                    label={inviteTargetDisplay(invite)}
                    line={`${inviteKindLabel(invite.identifier_kind)}, ${transferExpiryLabel(invite.expires_at, now)}`}
                    end={
                      access.can_manage ? (
                        <Button
                          size="sm"
                          variant="quiet"
                          label="Cancel"
                          disabled={busy}
                          onPress={() => void cancelInvite(invite.id)}
                        />
                      ) : undefined
                    }
                  />
                ))}
              </RowGroup>
            </View>
          ) : null}

          {loadProblem ? <Notice tone="error" message={loadProblem} className="mx-3" /> : null}
        </View>
      )}
    </BottomSheet>
  );
}
