import { expiresLine, invitationName, requestLine } from "@misty/live/spaces/invitations";
import type { SpaceMember } from "@misty/live/spaces/memberTypes";
import type { SpaceJoinRequest } from "@misty/live/spaces/securityApi";
import { canManageSpaceLifecycle } from "@misty/live/spaces/spaceLifecycle";
import { memberLine, roleRights, spaceCan, withRole } from "@misty/live/spaces/spaceRights";
import type { SpaceInvitation } from "@misty/live/spaces/spaceTypes";
import {
  ActionSheet,
  afterSheet,
  BottomSheet,
  Button,
  ConfirmSheet,
  GroupRow,
  Icon,
  IconButton,
  Notice,
  OptionRow,
  RoleDot,
  RowGroup,
  SearchField,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { Crown, Link2, Mail, UserMinus, UserPlus, X } from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import { me } from "@/state/chatStore";
import { spaceApi, useSpace, useSpaces, type SpaceRecord } from "@/state/spaceStore";
import type { Pages } from "@/app/shell/pages";
import { InviteSheet } from "./InviteSheet";
import { MemberFace } from "./MemberFace";
import { SpacePage } from "./SpacePage";

/** Who is in a Space, who asked to be, and who is invited. */
export function SpacePeopleScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "SpacePeople">) {
  const { id } = route.params;
  const record = useSpace(id);
  const invites = Boolean(record && spaceCan(record.space, "space.invite"));
  const admits = Boolean(record && spaceCan(record.space, "members.remove"));
  const { change } = useSpaces.getState();
  const { bottom } = useSafeAreaInsets();
  const [query, setQuery] = useState("");
  const [inviting, setInviting] = useState(false);
  const [pending, setPending] = useState<SpaceInvitation[]>([]);
  const [requests, setRequests] = useState<SpaceJoinRequest[]>([]);
  const [unread, setUnread] = useState<string>();
  const [held, setHeld] = useState<SpaceInvitation>();
  const [holding, setHolding] = useState(false);
  const [said, setSaid] = useState<string>();
  const [memberId, setMemberId] = useState<string>();
  const { doing, problem, run } = useDoing();

  const load = useCallback(async () => {
    setUnread(undefined);
    try {
      const [invited, asked] = await Promise.all([
        invites ? spaceApi.pendingInvitations(id) : undefined,
        admits ? spaceApi.joinRequests.list(id) : [],
      ]);
      setPending(invited?.invitations ?? []);
      setRequests(asked);
    } catch (reason) {
      setUnread(reasonOf(reason));
    }
  }, [admits, id, invites]);
  // The Space is read again whenever something in it happens, such as someone asking to join.
  useEffect(() => void load(), [load, record]);

  const decide = (request: SpaceJoinRequest, approve: boolean) =>
    void run(request.user_id, async () => {
      try {
        await change(() => spaceApi.joinRequests.decide(id, request.user_id, approve));
      } catch (reason) {
        throw new Error(
          `${approve ? `${request.name} couldn’t be let in.` : `${request.name}’s request couldn’t be refused.`} ${reasonOf(reason)}`,
        );
      }
      setRequests((now) => now.filter((item) => item.user_id !== request.user_id));
    });
  const newLink = (invitation: SpaceInvitation) =>
    void run(invitation.id, async () => {
      const { link } = await spaceApi.resendInvitation(id, invitation.id);
      if (!link) throw new Error("The server didn’t give a link. Try again.");
      await Clipboard.setStringAsync(link);
      setSaid(
        `A new link for ${invitationName(invitation)} is copied. The old one stopped working.`,
      );
      await load();
    });
  const cancel = (invitation: SpaceInvitation) =>
    void run(invitation.id, async () => {
      await spaceApi.revokeInvitation(id, invitation.id);
      await load();
    });

  const asked = query.trim().toLowerCase();
  return (
    <SpacePage
      spaceId={id}
      title="People"
      onBack={navigation.goBack}
      problem={problem ?? unread}
      actions={() =>
        invites ? (
          <IconButton label="Invite people" icon={UserPlus} onPress={() => setInviting(true)} />
        ) : null
      }
    >
      {(space) => {
        const shown = space.members.filter((member) =>
          `${member.name} ${member.email}`.toLowerCase().includes(asked),
        );
        const member = space.members.find((item) => item.user_id === memberId);
        return (
          <>
            <ScrollView
              className="flex-1"
              keyboardShouldPersistTaps="handled"
              contentContainerClassName="gap-3 pt-3"
              contentContainerStyle={{ paddingBottom: bottom + 18 }}
            >
              {said ? <Notice message={said} className="mx-3" /> : null}
              {requests.length ? (
                <View>
                  <SectionHeading title="Asking to join" count={requests.length} />
                  <RowGroup>
                    {requests.map((request) => (
                      <GroupRow
                        key={request.user_id}
                        face={
                          <MemberFace
                            id={request.user_id}
                            name={request.name}
                            version={request.avatar_version}
                          />
                        }
                        label={request.name}
                        line={requestLine(request)}
                        end={
                          <View className="shrink flex-row flex-wrap gap-1">
                            <Button
                              size="sm"
                              variant="quiet"
                              label="Refuse"
                              disabled={Boolean(doing)}
                              onPress={() => decide(request, false)}
                            />
                            <Button
                              size="sm"
                              variant="primary"
                              label="Approve"
                              busy={doing === request.user_id}
                              disabled={Boolean(doing)}
                              onPress={() => decide(request, true)}
                            />
                          </View>
                        }
                      />
                    ))}
                  </RowGroup>
                </View>
              ) : null}
              {space.members.length > 8 ? (
                <SearchField
                  label="Search people"
                  value={query}
                  onChangeText={setQuery}
                  className="mx-3"
                />
              ) : null}
              <View>
                <SectionHeading title="Members" count={space.members.length} />
                {shown.length ? (
                  <RowGroup>
                    {shown.map((item) => (
                      <GroupRow
                        key={item.user_id}
                        face={<MemberFace id={item.user_id} name={item.name} />}
                        label={item.name}
                        line={memberLine(item, space.roles, item.user_id === me)}
                        lines={1}
                        onPress={() => setMemberId(item.user_id)}
                      />
                    ))}
                  </RowGroup>
                ) : (
                  <Text tone="muted" className="px-6 pt-4 text-center">
                    Nobody matches “{query.trim()}”
                  </Text>
                )}
              </View>
              {invites ? (
                <View>
                  <SectionHeading title="Invitations" count={pending.length || undefined} />
                  {pending.length ? (
                    <RowGroup>
                      {pending.map((invitation) => (
                        <GroupRow
                          key={invitation.id}
                          icon={Mail}
                          label={invitationName(invitation)}
                          line={expiresLine(invitation.expires_at, Date.now())}
                          acts
                          busy={doing === invitation.id}
                          onPress={() => {
                            setHeld(invitation);
                            setHolding(true);
                          }}
                        />
                      ))}
                    </RowGroup>
                  ) : (
                    <Text tone="muted" className="px-4 py-1">
                      No pending invitations
                    </Text>
                  )}
                </View>
              ) : null}
            </ScrollView>
            <InviteSheet
              spaceId={id}
              open={inviting}
              onClose={() => setInviting(false)}
              onInvited={() => void load()}
            />
            <ActionSheet
              open={holding}
              onClose={() => setHolding(false)}
              label={held ? invitationName(held) : "Invitation"}
              rows={
                held
                  ? [
                      { label: "Copy a new link", icon: Link2, onPress: () => newLink(held) },
                      {
                        label: "Cancel invitation",
                        icon: X,
                        danger: true,
                        onPress: () => cancel(held),
                      },
                    ]
                  : []
              }
            />
            <MemberSheets record={space} member={member} onClose={() => setMemberId(undefined)} />
          </>
        );
      }}
    </SpacePage>
  );
}

/** One member: the roles they have, and what else can be done about them. */
function MemberSheets({
  record,
  member,
  onClose,
}: {
  record: SpaceRecord;
  member?: SpaceMember;
  onClose: () => void;
}) {
  const { space, roles, members } = record;
  const { change } = useSpaces.getState();
  const [shown, setShown] = useState(member);
  const [asking, setAsking] = useState<"owner" | "remove">();
  const { doing, problem, setProblem, run } = useDoing();
  if (member && member !== shown) {
    setShown(member);
    if (member.user_id !== shown?.user_id) setProblem(undefined);
  }
  if (!shown) return null;
  const { custom, canRoles, canGive } = roleRights(
    space,
    roles,
    members.find((item) => item.user_id === me)?.role_ids,
  );
  const owner = shown.role === "owner";
  const other = shown.user_id !== me && !owner;
  const given = canRoles && !owner;
  const canOwn = other && canManageSpaceLifecycle(space, "transfer");
  const canRemove = other && spaceCan(space, "members.remove");
  const next = (step: typeof asking) => {
    onClose();
    afterSheet(() => setAsking(step));
  };
  return (
    <>
      <BottomSheet open={Boolean(member)} onClose={onClose} title={shown.name}>
        <Text tone="muted" className="px-4 pb-2">
          {[memberLine(shown, roles, shown.user_id === me), shown.email]
            .filter(Boolean)
            .join(" · ")}
        </Text>
        {problem ? <Notice tone="error" message={problem} className="mx-3 mb-2" /> : null}
        {given && custom.length ? (
          <View className="pb-1">
            <SectionHeading title="Roles" />
            {custom.map((role) => (
              <OptionRow
                key={role.id}
                many
                mark={<RoleDot color={role.color} />}
                label={role.name}
                line={canGive(role) ? undefined : "Only roles below your own can be given"}
                selected={Boolean(shown.role_ids?.includes(role.id))}
                disabled={!canGive(role) || Boolean(doing)}
                onPress={() =>
                  void run(role.id, () =>
                    change(() =>
                      spaceApi.setMemberRoles(
                        space.id,
                        shown.user_id,
                        withRole(shown.role_ids, role.id, !shown.role_ids?.includes(role.id)),
                      ),
                    ),
                  )
                }
              />
            ))}
          </View>
        ) : null}
        {canOwn ? (
          <OptionRow
            mark={<Icon icon={Crown} color="cream-muted" />}
            label="Make owner"
            onPress={() => next("owner")}
          />
        ) : null}
        {canRemove ? (
          <OptionRow
            mark={<Icon icon={UserMinus} color="danger" />}
            label="Remove from Space"
            danger
            onPress={() => next("remove")}
          />
        ) : null}
      </BottomSheet>
      <ConfirmSheet
        open={asking === "owner"}
        onClose={() => setAsking(undefined)}
        title={`Make ${shown.name} the owner?`}
        body={`You stay in ${space.name} as a member.`}
        confirm="Make owner"
        onConfirm={() => change(() => spaceApi.transfer(space.id, shown.user_id))}
      />
      <ConfirmSheet
        open={asking === "remove"}
        onClose={() => setAsking(undefined)}
        title={`Remove ${shown.name}?`}
        body="They lose access now. Their private things here are deleted; what they shared stays."
        confirm="Remove"
        danger
        onConfirm={() => change(() => spaceApi.removeMember(space.id, shown.user_id))}
      />
    </>
  );
}
