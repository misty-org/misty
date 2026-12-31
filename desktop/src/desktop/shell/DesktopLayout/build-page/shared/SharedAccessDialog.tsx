import { useCallback, useEffect, useState, type KeyboardEvent } from "react";
import { X } from "lucide-react";
import {
  Badge,
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ErrorState,
  FieldError,
  IconButton,
  Input,
  notify,
  PaneLoading,
  SettingsRow,
  SettingsSection,
  Surface,
  Switch,
  Text,
  useNow,
} from "@misty-ui/desktop";
import type { Space } from "@/features/spaces";
import { useAuth } from "@/features/account";
import { useSpaceTeams } from "@/features/spaces/tasksBeside";
import { errorText } from "@/shared/lib/format";
import {
  inviteKindLabel,
  inviteTargetDisplay,
  memberCountLabel,
  parseInviteList,
  toSharedInviteTarget,
  transferExpiryLabel,
  type QueuedInviteTarget,
  type SharedWorkspaceAccess,
} from "@misty/work/spaces/sharedWorkspaceAccess";
import {
  memberOf,
  type SharedAccessScope,
  type SharedWorkspace,
} from "@misty/work/spaces/sharedWorkspaces";
import { SharedFace } from "./SharedFaces";
import { setSharedQuestionSharing } from "./sharedActions";
import { useSpacePeople } from "./sharedPeople";
import {
  addSharedAccessTeam,
  cancelSharedWorkspaceInvite,
  loadSharedAccess,
  removeSharedAccessMember,
  removeSharedAccessTeam,
  sendSharedBatchInvites,
  updateSharedAccessScope,
} from "./shareWorkspace";

function inviteActionLabel(count: number): string {
  if (count <= 0) return "Invite";
  if (count === 1) return "Invite 1 person";
  return `Invite ${count} people`;
}

/** Manages who can view and queue turns in a single shared workspace: scope, batch invites, and teams. */
export function SharedAccessDialog({
  space,
  workspace,
  onClose,
}: {
  space: Space;
  workspace: SharedWorkspace;
  onClose(): void;
}) {
  const [access, setAccess] = useState<SharedWorkspaceAccess | null>(null);
  const [loadProblem, setLoadProblem] = useState("");
  const [busy, setBusy] = useState(false);
  const [draft, setDraft] = useState("");
  const [queued, setQueued] = useState<QueuedInviteTarget[]>([]);
  const [inviteProblem, setInviteProblem] = useState("");
  const currentUserId = useAuth().user?.id ?? "";
  const me = currentUserId ? memberOf(workspace, currentUserId) : undefined;
  const people = useSpacePeople(space.id);
  const teams = useSpaceTeams(space.id).filter((team) => !team.archived_at);
  const now = useNow();

  const reload = useCallback(async () => {
    setLoadProblem("");
    try {
      setAccess(await loadSharedAccess(space.id, workspace.id));
    } catch (error) {
      setLoadProblem(errorText(error));
    }
  }, [space.id, workspace.id]);

  useEffect(() => {
    void reload();
  }, [reload]);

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
    setInviteProblem("");
    return next;
  };

  const onDraftKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== "Enter") return;
    event.preventDefault();
    if (!draft.trim() || busy) return;
    queueDraft(draft);
  };

  const sendInvites = async () => {
    if (busy) return;
    const list = draft.trim() ? queueDraft(draft) : queued;
    if (!list || !list.length) return;
    setBusy(true);
    setInviteProblem("");
    try {
      const response = await sendSharedBatchInvites(
        space.id,
        workspace.id,
        list.map(toSharedInviteTarget),
      );
      setAccess(response.access);
      const added = response.results.filter((item) => item.outcome === "added").length;
      const invited = response.results.filter((item) => item.outcome === "invited").length;
      const failed = response.results.filter((item) => item.outcome === "error");
      const failedKeys = new Set(failed.map((item) => item.identifier.toLowerCase()));
      setQueued(list.filter((item) => failedKeys.has(item.identifier.toLowerCase())));
      if (failed.length) {
        setInviteProblem(failed.map((item) => `${item.identifier}: ${item.error}`).join(" "));
      }
      const totalOk = added + invited;
      if (totalOk > 0) {
        notify({
          message:
            totalOk === 1 ? "Access updated for 1 person" : `Access updated for ${totalOk} people`,
        });
      }
    } catch (error) {
      setInviteProblem(errorText(error));
    } finally {
      setBusy(false);
    }
  };

  const changeScope = async (scope: SharedAccessScope) => {
    if (!access || scope === access.access_scope || busy) return;
    setBusy(true);
    try {
      const updated = await updateSharedAccessScope(space.id, workspace.id, scope);
      setAccess(updated);
      notify({
        message:
          scope === "restricted"
            ? "Access narrowed to invited people and teams"
            : `Everyone in ${space.name} now has access`,
      });
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  const toggleTeam = async (teamId: string, attach: boolean) => {
    if (!access || busy) return;
    setBusy(true);
    try {
      if (attach && access.access_scope === "space") {
        const nextIds = [...new Set([...access.teams.map((item) => item.team_id), teamId])];
        setAccess(await updateSharedAccessScope(space.id, workspace.id, "restricted", nextIds));
      } else if (attach) {
        setAccess(await addSharedAccessTeam(space.id, workspace.id, teamId));
      } else {
        setAccess(await removeSharedAccessTeam(space.id, workspace.id, teamId));
      }
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  const removeMember = async (memberUserId: string) => {
    if (busy) return;
    setBusy(true);
    try {
      setAccess(await removeSharedAccessMember(space.id, workspace.id, memberUserId));
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  const cancelInvite = async (inviteId: string) => {
    if (busy) return;
    setBusy(true);
    try {
      setAccess(await cancelSharedWorkspaceInvite(space.id, workspace.id, inviteId));
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  const attachedTeamIds = new Set(access?.teams.map((team) => team.team_id) ?? []);
  const hasQueuedGitHub = queued.some((item) => item.kind === "github_handle" || item.ambiguous);
  const queuedCount = queued.length + (draft.trim() ? 1 : 0);

  return (
    <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>{`Access to “${workspace.name}”`}</DialogTitle>
          <DialogDescription>
            Choose who in this Space can open chats and queue messages in this shared workspace.
          </DialogDescription>
        </DialogHeader>
        <DialogBody className="grid content-start gap-5">
          {loadProblem ? (
            <ErrorState
              inline
              title="Couldn’t load workspace access"
              line={loadProblem}
              action={{ label: "Try again", onClick: () => void reload() }}
            />
          ) : !access ? (
            <PaneLoading inline label="Loading access" />
          ) : (
            <>
              {me && !workspace.archived_at ? (
                <SettingsSection
                  title="Your agent’s questions"
                  description="Off by default. Permission requests, plans, and secrets always stay with you."
                >
                  <SettingsRow
                    label="Let teammates answer plain questions from my agent"
                    description="Teammates’ answers are treated as outside text and never grant permissions."
                  >
                    <Switch
                      aria-label="Let teammates answer plain questions from my agent"
                      checked={Boolean(me.allow_teammate_answers)}
                      disabled={busy}
                      onCheckedChange={(checked) =>
                        void setSharedQuestionSharing(workspace, checked, true)
                      }
                    />
                  </SettingsRow>
                </SettingsSection>
              ) : null}

              <div className="grid gap-2">
                <Text size="control" weight="medium">
                  Who can access
                </Text>
                <ChoiceGroup
                  label="Workspace access scope"
                  value={access.access_scope}
                  disabled={!access.can_manage || busy}
                  options={[
                    { value: "space", label: `Everyone in ${space.name}` },
                    { value: "restricted", label: "Invited people & teams" },
                  ]}
                  onChange={(next) => void changeScope(next)}
                />
                <Text size="meta" tone="muted" wrap>
                  {access.access_scope === "restricted"
                    ? "Only the owner, invited people, and members of chosen teams can open or queue work here."
                    : `Everyone in ${space.name} can read chats and join this workspace.`}
                </Text>
              </div>

              {access.can_manage ? (
                <div className="grid gap-2.5">
                  <Text size="control" weight="medium">
                    Invite people
                  </Text>
                  <div className="flex items-center gap-2">
                    <Input
                      aria-label="Email, username, or GitHub handle"
                      placeholder="name@example.com, @username, or github:handle"
                      autoComplete="off"
                      disabled={busy}
                      className="min-w-0 flex-1"
                      value={draft}
                      onChange={(event) => {
                        setDraft(event.target.value);
                        setInviteProblem("");
                      }}
                      onKeyDown={onDraftKeyDown}
                    />
                    <Button
                      variant="secondary"
                      disabled={busy || !draft.trim()}
                      onClick={() => queueDraft(draft)}
                    >
                      Add
                    </Button>
                  </div>
                  <FieldError message={inviteProblem || undefined} />
                  {queued.length ? (
                    <ul className="flex flex-wrap gap-1.5" aria-label="Queued invites">
                      {queued.map((item) => (
                        <li key={item.key}>
                          <Surface
                            tone="card"
                            edge="hairline"
                            radius="md"
                            className="inline-flex items-center gap-1 py-0.5 pr-0.5 pl-2"
                          >
                            <Text size="meta">{item.display}</Text>
                            <Badge variant="outline">{inviteKindLabel(item.kind)}</Badge>
                            <IconButton
                              size="sm"
                              variant="quiet"
                              disabled={busy}
                              label={`Remove ${item.display}`}
                              onClick={() =>
                                setQueued((now) => now.filter((entry) => entry.key !== item.key))
                              }
                            >
                              <X />
                            </IconButton>
                          </Surface>
                        </li>
                      ))}
                    </ul>
                  ) : null}
                  {hasQueuedGitHub ? (
                    <Text size="meta" tone="muted" wrap>
                      People invited by GitHub handle may not receive an email notification.
                    </Text>
                  ) : null}
                  <div className="flex justify-end">
                    <Button
                      variant="primary"
                      disabled={busy || queuedCount === 0}
                      onClick={() => void sendInvites()}
                    >
                      {inviteActionLabel(queuedCount)}
                    </Button>
                  </div>
                </div>
              ) : null}

              {teams.length || access.teams.length ? (
                <SettingsSection
                  title="Teams"
                  description={
                    access.access_scope === "space"
                      ? "Picking a team narrows access to that team and any invited people."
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
                    const attached = attachedTeamIds.has(team.id);
                    const isOwnerTeam = access.owner_team_id === team.id;
                    return (
                      <SettingsRow
                        key={team.id}
                        label={team.name}
                        description={memberCountLabel(team.member_count)}
                      >
                        <Badge variant="outline">{team.key}</Badge>
                        {isOwnerTeam ? <Badge tone="blue">Owner</Badge> : null}
                        {access.can_manage ? (
                          <Switch
                            aria-label={`Share with ${team.name}`}
                            checked={attached || isOwnerTeam}
                            disabled={busy || isOwnerTeam}
                            onCheckedChange={(checked) => void toggleTeam(team.id, checked)}
                          />
                        ) : null}
                      </SettingsRow>
                    );
                  })}
                </SettingsSection>
              ) : null}

              <SettingsSection title="People with access">
                {access.members.map((member) => {
                  const known = people.nameOf(member.user_id);
                  const name = known !== "Someone" ? known : member.username || "Someone";
                  return (
                    <SettingsRow
                      key={member.user_id}
                      leading={<SharedFace spaceId={space.id} userId={member.user_id} size="sm" />}
                      label={name}
                      description={member.is_owner ? "Owner" : "Member"}
                    >
                      {member.is_owner ? (
                        <Badge tone="blue">Owner</Badge>
                      ) : access.can_manage ? (
                        <Button
                          variant="quiet"
                          size="sm"
                          disabled={busy}
                          onClick={() => void removeMember(member.user_id)}
                        >
                          Remove
                        </Button>
                      ) : null}
                    </SettingsRow>
                  );
                })}
              </SettingsSection>

              {access.invites.length ? (
                <SettingsSection title="Pending invites">
                  {access.invites.map((invite) => (
                    <SettingsRow
                      key={invite.id}
                      label={inviteTargetDisplay(invite)}
                      description={transferExpiryLabel(invite.expires_at, now)}
                    >
                      <Badge variant="outline">{inviteKindLabel(invite.identifier_kind)}</Badge>
                      {access.can_manage ? (
                        <Button
                          variant="quiet"
                          size="sm"
                          disabled={busy}
                          onClick={() => void cancelInvite(invite.id)}
                        >
                          Cancel
                        </Button>
                      ) : null}
                    </SettingsRow>
                  ))}
                </SettingsSection>
              ) : null}
            </>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" disabled={busy} onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
