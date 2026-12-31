import { Ban, Clock, Crown, Link2, LogOut, ShieldCheck, XCircle } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  PaneLoading,
  PersonRow,
  RoleDot,
  RowGroupStack,
  SearchField,
  SettingsSection,
  Text,
  notify,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { memberLine, roleRights, withRole } from "@misty/work/spaces/spaceRights";
import { useAuth } from "@/features/account";
import { useNow } from "@/shared/hooks/useNow";
import { spacesAPI } from "@/features/spaces/api/api";
import type {
  Space,
  SpaceInvitation,
  SpaceMember,
  SpaceRoleDef,
} from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { canManageSpaceLifecycle } from "@misty/work/spaces/spaceLifecycle";
import { spaceCan, useSpaceRoles } from "@/features/spaces/roles/useSpaceRoles";
import { InviteDialog } from "./InviteDialog";
import { JoinRequestsSection, useJoinRequests } from "./JoinRequestsSection";
import { SpaceInviteLinksSection } from "./SpaceOnboardingPages";
import {
  BanMemberDialog,
  TimeoutMemberDialog,
} from "@/features/spaces/moderation/ModerationDialogs";
import { avatarOutline } from "@/shared/lib/avatarDecoration";
import { PersonFace } from "./PersonFace";
import {
  expiresLine,
  invitationName,
  reloadSpaceInvitations,
  useSpaceInvitations,
} from "./spacePeople";

export function SpacePeoplePage({
  space,
  bar,
}: {
  space: Space;
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const { user } = useAuth();
  const members = useSpacesStore((state) => state.membersBySpace[space.id]);
  const roles = useSpaceRoles(space.id);
  const canInvite = spaceCan(space, "space.invite");
  const [query, setQuery] = useState("");
  const [inviting, setInviting] = useState(false);
  const [transferTo, setTransferTo] = useState<SpaceMember | null>(null);
  const [banTarget, setBanTarget] = useState<SpaceMember | null>(null);
  const [timeoutTarget, setTimeoutTarget] = useState<SpaceMember | null>(null);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();
  const joinRequests = useJoinRequests(space);
  const waiting = joinRequests.requests.length > 0;

  useEffect(() => {
    if (!members)
      void useSpacesStore
        .getState()
        .loadMembers(space.id)
        .catch(() => undefined);
  }, [members, space.id]);

  const remove = (member: SpaceMember) =>
    void confirm({
      title: `Remove ${member.name}?`,
      what: "They lose access now. Their private things here are deleted; what they shared stays.",
      confirmLabel: "Remove",
      onConfirm: () => useSpacesStore.getState().removeMember(space.id, member.user_id),
    });

  const needle = query.trim().toLowerCase();
  const filtered = members?.filter(
    (member) =>
      !needle ||
      member.name.toLowerCase().includes(needle) ||
      Boolean(member.username?.toLowerCase().includes(needle)),
  );

  return (
    <>
      {bar?.({
        start: (
          <SearchField
            aria-label="Search people"
            placeholder="Search people"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onClear={() => setQuery("")}
            containerClassName="w-60"
          />
        ),
        actions: canInvite ? (
          <Button variant="primary" onClick={() => setInviting(true)}>
            Invite people
          </Button>
        ) : undefined,
      })}
      <RowGroupStack>
        <JoinRequestsSection
          space={space}
          requests={joinRequests.requests}
          onSettled={joinRequests.settle}
        />
        <SettingsSection title={waiting ? "Members" : undefined} data-space-settings="people">
          {filtered ? (
            filtered.length ? (
              filtered.map((member) => (
                <MemberPerson
                  key={member.user_id}
                  space={space}
                  member={member}
                  myRoleIds={members?.find((item) => item.user_id === user?.id)?.role_ids}
                  roles={roles ?? []}
                  me={member.user_id === user?.id}
                  onRemove={remove}
                  onBan={setBanTarget}
                  onTimeout={setTimeoutTarget}
                  onClearTimeout={(target) => {
                    void spacesAPI
                      .setMemberTimeout(space.id, target.user_id, { duration_seconds: 0 })
                      .then(() => useSpacesStore.getState().loadMembers(space.id))
                      .then(() => notify({ message: `Removed timeout for ${target.name}.` }))
                      .catch(() =>
                        notify({
                          message: `Could not clear timeout for ${target.name}.`,
                          tone: "error",
                        }),
                      );
                  }}
                  onTransfer={setTransferTo}
                />
              ))
            ) : (
              <Text as="p" size="meta" tone="muted" className="px-3 py-2.5">
                No one matches
              </Text>
            )
          ) : (
            <PaneLoading label="Loading members" inline />
          )}
        </SettingsSection>
      </RowGroupStack>
      {canInvite ? <InviteDialog space={space} open={inviting} onOpenChange={setInviting} /> : null}
      <TransferDialog space={space} member={transferTo} onClose={() => setTransferTo(null)} />
      {banTarget ? (
        <BanMemberDialog
          spaceId={space.id}
          userId={banTarget.user_id}
          memberName={banTarget.name}
          open={Boolean(banTarget)}
          onOpenChange={(open) => !open && setBanTarget(null)}
        />
      ) : null}
      {timeoutTarget ? (
        <TimeoutMemberDialog
          spaceId={space.id}
          userId={timeoutTarget.user_id}
          memberName={timeoutTarget.name}
          open={Boolean(timeoutTarget)}
          onOpenChange={(open) => !open && setTimeoutTarget(null)}
        />
      ) : null}
      {confirmDialog}
    </>
  );
}

export function SpaceInvitationsPage({
  space,
  bar,
}: {
  space: Space;
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const canInvite = spaceCan(space, "space.invite");
  const invitations = useSpaceInvitations(space.id, canInvite);
  const [inviting, setInviting] = useState(false);
  const now = useNow();
  const shownInvitations = invitations.data ?? [];

  const cancelInvitation = (invitation: SpaceInvitation) =>
    void spacesAPI
      .revokeInvitation(space.id, invitation.id)
      .then(() => reloadSpaceInvitations(space.id))
      .catch(() =>
        notify({ message: "The invitation couldn't be cancelled. Try again.", tone: "error" }),
      );

  const copyNewLink = (invitation: SpaceInvitation) =>
    void spacesAPI
      .resendInvitation(space.id, invitation.id)
      .then(async (refreshed) => {
        if (refreshed.link) await navigator.clipboard?.writeText(refreshed.link);
        notify({ message: "Invitation link copied" });
        await reloadSpaceInvitations(space.id);
      })
      .catch(() => notify({ message: "A new link couldn't be made. Try again.", tone: "error" }));

  return (
    <>
      {bar?.({
        actions: canInvite ? (
          <Button variant="primary" onClick={() => setInviting(true)}>
            Invite people
          </Button>
        ) : undefined,
      })}
      <RowGroupStack>
        <SpaceInviteLinksSection space={space} />
        <SettingsSection title="Email and username invitations" data-space-settings="invitations">
          {invitations.loading && !invitations.data ? (
            <PaneLoading label="Loading invitations" inline />
          ) : shownInvitations.length ? (
            shownInvitations.map((invitation) => (
              <PersonRow
                key={invitation.id}
                face={
                  <PersonFace
                    id={invitation.invited_user_id ?? invitation.id}
                    name={invitationName(invitation)}
                    noPresence
                  />
                }
                name={invitationName(invitation)}
                line={expiresLine(invitation.expires_at, now)}
                menu={
                  <>
                    {invitation.by_account ? null : (
                      <MenuItem
                        icon={Link2}
                        label="Copy a new link"
                        onSelect={() => copyNewLink(invitation)}
                      />
                    )}
                    <MenuItem
                      icon={XCircle}
                      label="Cancel invitation"
                      onSelect={() => cancelInvitation(invitation)}
                    />
                  </>
                }
              />
            ))
          ) : (
            <Text as="p" size="meta" tone="muted" className="px-3 py-2.5">
              No pending invitations
            </Text>
          )}
        </SettingsSection>
      </RowGroupStack>
      {canInvite ? <InviteDialog space={space} open={inviting} onOpenChange={setInviting} /> : null}
    </>
  );
}

function MemberPerson(props: {
  space: Space;
  member: SpaceMember;
  myRoleIds: string[] | undefined;
  roles: SpaceRoleDef[];
  me: boolean;
  onRemove: (member: SpaceMember) => void;
  onBan: (member: SpaceMember) => void;
  onTimeout: (member: SpaceMember) => void;
  onClearTimeout: (member: SpaceMember) => void;
  onTransfer: (member: SpaceMember) => void;
}) {
  const { space, member, me } = props;
  const owner = member.role === "owner";
  const { custom, canGive } = roleRights(space, props.roles, props.myRoleIds);
  const canRoles = spaceCan(space, "roles.manage") && custom.length > 0;
  const canTransfer =
    !owner && space.role === "owner" && canManageSpaceLifecycle(space, "transfer");
  const canRemove = !owner && !me && spaceCan(space, "members.remove");
  const canBan = !owner && !me && spaceCan(space, "members.ban");
  const canTimeout = !owner && !me && spaceCan(space, "members.timeout");
  const isTimedOut = Boolean(
    member.timed_out_until && new Date(member.timed_out_until).getTime() > Date.now(),
  );

  const toggle = (roleId: string, on: boolean) => {
    const next = withRole(member.role_ids, roleId, on);
    void spacesAPI
      .setMemberRoles(space.id, member.user_id, next)
      .then(() => useSpacesStore.getState().loadMembers(space.id))
      .catch(() =>
        notify({ message: `${member.name}'s roles couldn't be changed.`, tone: "error" }),
      );
  };

  const menu =
    canRoles || canTransfer || canRemove || canBan || canTimeout ? (
      <>
        {canRoles ? (
          <MenuSubmenu icon={ShieldCheck} label="Roles" width="sm">
            {custom.map((role) => (
              <MenuCheckItem
                key={role.id}
                icon={<RoleDot color={role.color} />}
                label={role.name}
                checked={Boolean(member.role_ids?.includes(role.id))}
                disabled={!canGive(role)}
                reason="Only roles below your own can be given"
                onCheckedChange={(on) => toggle(role.id, on)}
              />
            ))}
          </MenuSubmenu>
        ) : null}
        {canRoles && (canTransfer || canRemove || canBan || canTimeout) ? <MenuSeparator /> : null}
        {canTransfer ? (
          <MenuItem icon={Crown} label="Make owner" onSelect={() => props.onTransfer(member)} />
        ) : null}
        {canTimeout ? (
          isTimedOut ? (
            <MenuItem
              icon={Clock}
              label="Remove timeout"
              onSelect={() => props.onClearTimeout(member)}
            />
          ) : (
            <MenuItem icon={Clock} label="Time out" onSelect={() => props.onTimeout(member)} />
          )
        ) : null}
        {canRemove ? (
          <MenuItem
            icon={LogOut}
            label="Remove from Space"
            danger
            onSelect={() => props.onRemove(member)}
          />
        ) : null}
        {canBan ? (
          <MenuItem icon={Ban} label="Ban from Space" danger onSelect={() => props.onBan(member)} />
        ) : null}
      </>
    ) : undefined;

  const baseLine = memberLine(member, props.roles, me);
  const shownLine = isTimedOut ? (baseLine ? `${baseLine}, Timed out` : "Timed out") : baseLine;

  return (
    <PersonRow
      face={
        <PersonFace
          id={member.user_id}
          name={member.name}
          portraitSlot={member.portrait_slot}
          pictureVersion={member.avatar_version}
          outline={avatarOutline(member.avatar_decoration)}
          me={me}
        />
      }
      name={member.name}
      line={shownLine}
      menu={menu}
    />
  );
}

function TransferDialog(props: { space: Space; member: SpaceMember | null; onClose: () => void }) {
  const [busy, setBusy] = useState(false);
  const member = props.member;
  const transfer = async () => {
    if (!member || busy) return;
    setBusy(true);
    try {
      await useSpacesStore.getState().transferOwner(props.space.id, member.user_id);
      props.onClose();
    } catch {
      notify({ message: "Ownership wasn't moved. Try again.", tone: "error" });
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open={Boolean(member)} onOpenChange={(open) => !open && !busy && props.onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`Make ${member?.name ?? ""} the owner?`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Text as="p" size="control" tone="muted" wrap>
            {`You stay in ${props.space.name} as a member.`}
          </Text>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" size="lg" disabled={busy} onClick={props.onClose}>
            Cancel
          </Button>
          <Button variant="primary" size="lg" disabled={busy} onClick={() => void transfer()}>
            Make owner
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
