import { useCallback, useEffect, useState } from "react";
import { Check, Copy, Link2, Plus, RefreshCw, Trash2, UserMinus, UserPlus, X } from "lucide-react";
import {
  EmptyState,
  ErrorState,
  IconButton,
  LargeTitleHeader,
  ListRow,
  MenuItem,
  MenuSeparator,
  PaneLoading,
  PersonRow,
  RowActions,
  RowGroupSection,
  SectionHeading,
  StackPage,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import {
  MemberFace,
  loadSpaceMembers,
  refreshSpaceResource,
  spaceCan,
  spaceRequest,
  spacesAPI,
  useSpaceResource,
  useSpacesStore,
  type Space,
  type SpaceMember,
} from "@/features/spaces";
import { openMobilePlace } from "@/mobile/shell/mobile_navigation";
import { SpaceInviteDialog } from "./SpaceDialogs";

type SpaceJoinRequest = {
  user_id: string;
  name: string;
  avatar_version: number;
  invited_by_user_id: string;
  invited_by_name: string;
  created_at: string;
};

type InvitationItem = Awaited<
  ReturnType<typeof spacesAPI.pendingInvitations>
>["invitations"][number];

const joinRequestsPath = (spaceId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/join-requests`;
const invitationsPath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/invitations`;

const errorLine = (cause: unknown) => (cause instanceof Error ? cause.message : String(cause));

export function SpacePeopleSettingsPage({ space }: { space: Space }) {
  const { user } = useAuth();
  const members = useSpacesStore((state) => state.membersBySpace[space.id]);
  const [membersError, setMembersError] = useState("");
  const [requests, setRequests] = useState<SpaceJoinRequest[] | null>(null);
  const [deciding, setDeciding] = useState<string | null>(null);
  const [inviteOpen, setInviteOpen] = useState(false);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  const canInvite = spaceCan(space, "space.invite");
  const canRemove = spaceCan(space, "members.remove");
  const canApprove = spaceCan(space, "administrator") || canRemove;

  const reloadMembers = useCallback(() => {
    setMembersError("");
    void loadSpaceMembers(space.id).catch((cause: unknown) =>
      setMembersError(cause instanceof Error ? cause.message : "Couldn’t load members."),
    );
  }, [space.id]);

  const loadRequests = useCallback(() => {
    if (!canApprove) return;
    void spaceRequest<{ requests?: SpaceJoinRequest[] } | undefined>(joinRequestsPath(space.id))
      .then((result) => setRequests(Array.isArray(result?.requests) ? result.requests : []))
      .catch(() => setRequests([]));
  }, [canApprove, space.id]);

  useEffect(() => {
    if (!members) reloadMembers();
  }, [members, reloadMembers]);

  useEffect(() => {
    loadRequests();
  }, [loadRequests]);

  const decide = async (request: SpaceJoinRequest, approve: boolean) => {
    if (deciding) return;
    setDeciding(request.user_id);
    try {
      await spaceRequest(`${joinRequestsPath(space.id)}/${encodeURIComponent(request.user_id)}`, {
        method: "POST",
        body: JSON.stringify({ approve }),
      });
      setRequests((current) => (current ?? []).filter((item) => item.user_id !== request.user_id));
      if (approve) reloadMembers();
      notify({
        message: approve ? `${request.name} joined the Space.` : `Declined ${request.name}.`,
      });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn’t update join request.",
        tone: "error",
      });
    } finally {
      setDeciding(null);
    }
  };

  const removeMember = (member: SpaceMember) => {
    void confirm({
      title: `Remove ${member.name}?`,
      what: "They lose access to this Space and its projects right away.",
      onConfirm: async () => {
        await spacesAPI.removeMember(space.id, member.user_id);
        reloadMembers();
        notify({ message: `Removed ${member.name}.` });
      },
    });
  };

  return (
    <StackPage>
      <LargeTitleHeader
        title="People"
        actions={
          canInvite ? (
            <IconButton label="Invite people" onClick={() => setInviteOpen(true)}>
              <UserPlus />
            </IconButton>
          ) : undefined
        }
      />
      <div className="flex flex-col gap-4 px-2 pb-8">
        {canApprove && requests && requests.length > 0 ? (
          <section aria-label="Join requests">
            <SectionHeading title={`Join requests (${requests.length})`} />
            {requests.map((request) => (
              <PersonRow
                key={request.user_id}
                name={request.name}
                line={request.invited_by_name ? `Invited by ${request.invited_by_name}` : undefined}
                face={
                  <MemberFace spaceId={space.id} userId={request.user_id} name={request.name} />
                }
                actions={
                  <div className="flex items-center gap-1">
                    <IconButton
                      label={`Decline ${request.name}`}
                      disabled={deciding === request.user_id}
                      onClick={() => void decide(request, false)}
                    >
                      <X />
                    </IconButton>
                    <IconButton
                      label={`Approve ${request.name}`}
                      disabled={deciding === request.user_id}
                      onClick={() => void decide(request, true)}
                    >
                      <Check />
                    </IconButton>
                  </div>
                }
              />
            ))}
          </section>
        ) : null}

        <section aria-label="Members">
          <SectionHeading title={members ? `Members (${members.length})` : "Members"} />
          {membersError && !members ? (
            <ErrorState
              inline
              title="Members couldn’t load"
              line={membersError}
              action={{ label: "Try again", variant: "secondary", onClick: reloadMembers }}
            />
          ) : !members ? (
            <PaneLoading label="Loading members" inline />
          ) : !members.length ? (
            <EmptyState inline title="No members yet" />
          ) : (
            members.map((member) => {
              const isSelf = member.user_id === user?.id;
              const removable = canRemove && !isSelf && member.role !== "owner";
              return (
                <PersonRow
                  key={member.user_id}
                  name={member.name}
                  line={member.role === "owner" ? "Owner" : undefined}
                  face={
                    <MemberFace spaceId={space.id} userId={member.user_id} name={member.name} />
                  }
                  onOpen={() =>
                    openMobilePlace(
                      { kind: "person", spaceId: space.id, userId: member.user_id },
                      true,
                    )
                  }
                  menu={
                    removable ? (
                      <MenuItem
                        icon={UserMinus}
                        label="Remove from Space"
                        danger
                        onSelect={() => removeMember(member)}
                      />
                    ) : undefined
                  }
                />
              );
            })
          )}
        </section>
      </div>
      <SpaceInviteDialog space={space} open={inviteOpen} onOpenChange={setInviteOpen} />
      {confirmDialog}
    </StackPage>
  );
}

function invitationLabel(invitation: InvitationItem): string {
  return invitation.invited_user_name || invitation.invited_email;
}

export function SpaceInvitationsSettingsPage({ space }: { space: Space }) {
  const [inviteOpen, setInviteOpen] = useState(false);
  const path = invitationsPath(space.id);
  const load = useCallback(
    () => spacesAPI.pendingInvitations(space.id).then((result) => result.invitations),
    [space.id],
  );
  const invitations = useSpaceResource<InvitationItem[]>(path, load);

  const reload = () => void refreshSpaceResource(path, load).catch(() => undefined);

  const resend = async (invitation: InvitationItem) => {
    try {
      await spacesAPI.resendInvitation(space.id, invitation.id);
      reload();
      notify({ message: `Resent invitation to ${invitationLabel(invitation)}.` });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn’t resend invitation.",
        tone: "error",
      });
    }
  };

  const revoke = async (invitation: InvitationItem) => {
    try {
      await spacesAPI.revokeInvitation(space.id, invitation.id);
      reload();
      notify({ message: `Revoked invitation for ${invitationLabel(invitation)}.` });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn’t revoke invitation.",
        tone: "error",
      });
    }
  };

  return (
    <StackPage>
      <LargeTitleHeader
        title="Invitations"
        actions={
          <IconButton label="Invite people" onClick={() => setInviteOpen(true)}>
            <Plus />
          </IconButton>
        }
      />
      <div className="px-2 pb-8">
        {invitations.error && !invitations.data ? (
          <ErrorState
            inline
            title="Invitations couldn’t load"
            line={errorLine(invitations.error)}
            action={{ label: "Try again", variant: "secondary", onClick: reload }}
          />
        ) : !invitations.data ? (
          <PaneLoading label="Loading invitations" inline />
        ) : !invitations.data.length ? (
          <EmptyState
            inline
            icon={Link2}
            title="No pending invitations"
            action={{
              label: "Invite people",
              variant: "secondary",
              onClick: () => setInviteOpen(true),
            }}
          />
        ) : (
          <RowGroupSection title={`Pending (${invitations.data.length})`}>
            {invitations.data.map((invitation) => (
              <ListRow
                key={invitation.id}
                label={invitationLabel(invitation)}
                description={invitation.invited_email}
                menu={
                  <RowActions label={`${invitationLabel(invitation)} actions`}>
                    {invitation.link ? (
                      <MenuItem
                        icon={Copy}
                        label="Copy invite link"
                        onSelect={() => {
                          void navigator.clipboard
                            ?.writeText(invitation.link!)
                            .catch(() => undefined);
                          notify({ message: "Invite link copied." });
                        }}
                      />
                    ) : null}
                    <MenuItem
                      icon={RefreshCw}
                      label="Resend invitation"
                      onSelect={() => void resend(invitation)}
                    />
                    <MenuSeparator />
                    <MenuItem
                      icon={Trash2}
                      label="Revoke invitation"
                      danger
                      onSelect={() => void revoke(invitation)}
                    />
                  </RowActions>
                }
              />
            ))}
          </RowGroupSection>
        )}
      </div>
      <SpaceInviteDialog space={space} open={inviteOpen} onOpenChange={setInviteOpen} />
    </StackPage>
  );
}
