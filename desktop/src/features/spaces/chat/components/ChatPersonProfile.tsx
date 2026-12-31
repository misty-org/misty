import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Ban, CircleOff, Clock, Flag, MessageCircle, X } from "lucide-react";
import {
  Badge,
  Button,
  FramedBar,
  IconButton,
  notify,
  PersonProfile,
  PersonProfileSection,
  PresenceFace,
  RoleDot,
  RoleName,
  Text,
  type MemberPresence,
} from "@misty-ui/desktop";
import { accountAPI } from "@/features/account";
import { spacesAPI } from "@/features/spaces/api/api";
import { conversationPath } from "@/features/spaces/chat/chatRoute";
import { reloadSpaceConversations } from "@/features/spaces/chat/spaceConversationsResource";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { blockPerson, unblockPerson, useBlockedIds } from "@/features/spaces/members/blocks";
import { useMemberBanner, useMemberPicture } from "@/features/spaces/members/memberPictures";
import {
  memberColor,
  memberRoles,
  useSpaceCan,
  useSpaceRoles,
} from "@/features/spaces/roles/useSpaceRoles";
import { useAccountPresence } from "@/shared/lib/accountPresence";
import { avatarOutline } from "@/shared/lib/avatarDecoration";
import { ChatAvatar } from "./ChatAvatar";
import {
  ChatPersonProfileDialogs,
  convertImageToSquarePng,
  PersonSpaceProfileSections,
} from "./ChatPersonProfileDialogs";

const joinedFormat = new Intl.DateTimeFormat(undefined, {
  month: "long",
  day: "numeric",
  year: "numeric",
});

export function ChatPersonProfileHeader(props: { onClose(): void }) {
  return (
    <FramedBar
      start={
        <Text as="h2" size="control" weight="semibold" tone="bright" className="min-w-0">
          Profile
        </Text>
      }
    >
      <IconButton label="Close profile" onClick={props.onClose}>
        <X />
      </IconButton>
    </FramedBar>
  );
}

export function ChatPersonProfile(props: {
  spaceId: string;
  userId: string;
  fallbackName?: string;
  currentUserId?: string;
  onClose(): void;
}) {
  const { spaceId, userId, fallbackName, currentUserId, onClose } = props;
  const navigate = useNavigate();
  const member = useSpacesStore((state) =>
    state.membersBySpace[spaceId]?.find((item) => item.user_id === userId),
  );
  const viewers = useSpacesStore((state) => state.presenceBySpace[spaceId]);
  const roles = useSpaceRoles(spaceId);
  const canStartDirect = useSpaceCan(spaceId, "direct.start");
  const canBan = useSpaceCan(spaceId, "members.ban");
  const canTimeout = useSpaceCan(spaceId, "members.timeout");
  const blockedIds = useBlockedIds();
  const accountPresence = useAccountPresence((state) => state.byUser[userId]);
  const customStatus = useAccountPresence((state) =>
    userId === currentUserId
      ? state.myCustom || state.customByUser[userId]
      : state.customByUser[userId],
  );
  const activity = useAccountPresence((state) =>
    userId === currentUserId
      ? state.myActivity || state.activityByUser[userId]
      : state.activityByUser[userId],
  );
  const picture = useMemberPicture(
    userId,
    member?.avatar_version ?? 0,
    member?.portrait_slot,
    spaceId,
    member?.space_avatar_version ?? 0,
  );
  const banner = useMemberBanner(spaceId, userId, member?.banner_version ?? 0);

  const [messaging, setMessaging] = useState(false);
  const [blocking, setBlocking] = useState(false);
  const [confirmBlock, setConfirmBlock] = useState(false);
  const [reportOpen, setReportOpen] = useState(false);
  const [banOpen, setBanOpen] = useState(false);
  const [timeoutOpen, setTimeoutOpen] = useState(false);
  const [privateNote, setPrivateNote] = useState("");
  const [savedNote, setSavedNote] = useState("");
  const [spaceNickname, setSpaceNickname] = useState(member?.nickname ?? "");
  const [uploadingSpaceAvatar, setUploadingSpaceAvatar] = useState(false);

  const isMe = Boolean(currentUserId && userId === currentUserId);
  const isOwnerTarget = member?.role === "owner";
  const isTimedOut = Boolean(
    member?.timed_out_until && new Date(member.timed_out_until).getTime() > Date.now(),
  );
  const isBlocked = blockedIds.has(userId);
  const displayName = member?.name || fallbackName || "Former member";
  const handleText = useMemo(() => {
    if (!member) return "No longer in this Space";
    const parts: string[] = [];
    if (member.username && member.username !== member.name) parts.push(`@${member.username}`);
    if (member.pronouns) parts.push(member.pronouns);
    return parts.join(" — ") || undefined;
  }, [member]);

  useEffect(() => {
    setSpaceNickname(member?.nickname ?? "");
  }, [member?.nickname, spaceId, userId]);

  useEffect(() => {
    if (isMe) {
      setPrivateNote("");
      setSavedNote("");
      return;
    }
    let active = true;
    void accountAPI
      .getPersonNote(userId)
      .then((note) => {
        if (active) {
          setPrivateNote(note);
          setSavedNote(note);
        }
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [isMe, userId]);

  const savePrivateNote = async () => {
    const trimmed = privateNote.trim();
    if (trimmed === savedNote) return;
    const prev = savedNote;
    try {
      const next = await accountAPI.setPersonNote(userId, trimmed);
      setPrivateNote(next);
      setSavedNote(next);
      notify({
        message: "Note saved.",
        action: {
          label: "Undo",
          onSelect: () => {
            void accountAPI
              .setPersonNote(userId, prev)
              .then((restored) => {
                setPrivateNote(restored);
                setSavedNote(restored);
              })
              .catch(() => undefined);
          },
        },
      });
    } catch {
      notify({ message: "Could not save note.", tone: "error" });
    }
  };

  const saveSpaceNickname = async () => {
    const trimmed = spaceNickname.trim();
    const prev = member?.nickname ?? "";
    if (trimmed === prev) return;
    try {
      await spacesAPI.updateSpaceProfile(spaceId, trimmed);
      await useSpacesStore
        .getState()
        .loadMembers(spaceId)
        .catch(() => undefined);
      notify({
        message: trimmed ? "Space name updated." : "Space name cleared.",
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .updateSpaceProfile(spaceId, prev)
              .then(() => useSpacesStore.getState().loadMembers(spaceId))
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      setSpaceNickname(prev);
      notify({
        message: error instanceof Error ? error.message : "Could not update Space name.",
        tone: "error",
      });
    }
  };

  const handleSpaceAvatarFile = async (file: File | undefined) => {
    if (!file || uploadingSpaceAvatar) return;
    setUploadingSpaceAvatar(true);
    try {
      const png = await convertImageToSquarePng(file);
      await spacesAPI.uploadSpaceMemberAvatar(spaceId, png);
      await useSpacesStore
        .getState()
        .loadMembers(spaceId)
        .catch(() => undefined);
      notify({ message: "Space picture updated." });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not update Space picture.",
        tone: "error",
      });
    } finally {
      setUploadingSpaceAvatar(false);
    }
  };
  const color = member ? memberColor(member, roles) : undefined;
  const assignedRoles = useMemo(
    () => (member ? memberRoles(member, roles).filter((role) => !role.is_default) : []),
    [member, roles],
  );
  const presence: MemberPresence = useMemo(() => {
    if (!member) return "offline";
    if (accountPresence) return accountPresence;
    const here = viewers?.some((viewer) => viewer.user_id === userId);
    return here || isMe ? "online" : "offline";
  }, [member, accountPresence, viewers, userId, isMe]);

  const joinedLabel = useMemo(() => {
    if (!member?.joined_at) return "";
    const parsed = new Date(member.joined_at);
    return Number.isNaN(parsed.getTime()) ? "" : joinedFormat.format(parsed);
  }, [member?.joined_at]);

  const startDirect = async () => {
    if (messaging) return;
    setMessaging(true);
    try {
      const conversation = await spacesAPI.createConversation(spaceId, "", {
        audience: "direct",
        userId,
      });
      await reloadSpaceConversations(spaceId).catch(() => undefined);
      onClose();
      navigate(conversationPath(spaceId, conversation));
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not open direct message.",
        tone: "error",
      });
    } finally {
      setMessaging(false);
    }
  };

  const runUnblock = async () => {
    if (blocking) return;
    setBlocking(true);
    try {
      await unblockPerson(userId);
      notify({ message: `Unblocked ${displayName}.` });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not unblock person.",
        tone: "error",
      });
    } finally {
      setBlocking(false);
    }
  };

  const runBlock = async () => {
    if (blocking) return;
    setBlocking(true);
    try {
      await blockPerson(userId);
      setConfirmBlock(false);
      notify({
        message: `Blocked ${displayName}.`,
        action: {
          label: "Undo",
          onSelect: () => void unblockPerson(userId).catch(() => undefined),
        },
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not block person.",
        tone: "error",
      });
    } finally {
      setBlocking(false);
    }
  };

  return (
    <>
      <PersonProfile
        banner={banner}
        face={
          <PresenceFace presence={presence} face="xl">
            <ChatAvatar
              id={userId}
              name={displayName}
              src={picture ?? undefined}
              size="xl"
              outline={avatarOutline(member?.avatar_decoration)}
            />
          </PresenceFace>
        }
        name={
          <RoleName color={color} weight="semibold">
            {displayName}
          </RoleName>
        }
        handle={handleText}
        line={
          presence !== "offline"
            ? [customStatus, activity].filter(Boolean).join(" — ") || undefined
            : undefined
        }
        actions={
          !isMe ? (
            <>
              {member && canStartDirect && !isBlocked ? (
                <Button
                  type="button"
                  variant="primary"
                  icon={MessageCircle}
                  disabled={messaging}
                  onClick={() => void startDirect()}
                >
                  Message
                </Button>
              ) : null}
              {isBlocked ? (
                <Button
                  type="button"
                  variant="secondary"
                  icon={CircleOff}
                  disabled={blocking}
                  onClick={() => void runUnblock()}
                >
                  Unblock
                </Button>
              ) : (
                <Button
                  type="button"
                  variant="secondary"
                  icon={Ban}
                  disabled={blocking}
                  onClick={() => setConfirmBlock(true)}
                >
                  Block
                </Button>
              )}
              {member ? (
                <Button
                  type="button"
                  variant="quiet"
                  icon={Flag}
                  onClick={() => setReportOpen(true)}
                >
                  Report
                </Button>
              ) : null}
              {member && !isOwnerTarget && canTimeout ? (
                isTimedOut ? (
                  <Button
                    type="button"
                    variant="quiet"
                    icon={Clock}
                    onClick={() =>
                      void spacesAPI
                        .setMemberTimeout(spaceId, userId, { duration_seconds: 0 })
                        .then(() => useSpacesStore.getState().loadMembers(spaceId))
                        .then(() => notify({ message: `Removed timeout for ${displayName}.` }))
                        .catch(() => notify({ message: "Could not clear timeout.", tone: "error" }))
                    }
                  >
                    End timeout
                  </Button>
                ) : (
                  <Button
                    type="button"
                    variant="quiet"
                    icon={Clock}
                    onClick={() => setTimeoutOpen(true)}
                  >
                    Time out
                  </Button>
                )
              ) : null}
              {member && !isOwnerTarget && canBan ? (
                <Button type="button" variant="quiet" icon={Ban} onClick={() => setBanOpen(true)}>
                  Ban
                </Button>
              ) : null}
            </>
          ) : undefined
        }
      >
        {member?.role === "owner" || assignedRoles.length > 0 ? (
          <PersonProfileSection title="Roles">
            <div className="flex flex-wrap gap-1.5">
              {member?.role === "owner" ? <Badge>Owner</Badge> : null}
              {assignedRoles.map((role) => (
                <Badge key={role.id} className="inline-flex items-center gap-1.5">
                  <RoleDot color={role.color} />
                  {role.icon ? <span aria-hidden="true">{role.icon}</span> : null}
                  {role.name}
                </Badge>
              ))}
            </div>
          </PersonProfileSection>
        ) : null}
        {member?.about_me ? (
          <PersonProfileSection title="About">
            <Text size="meta" tone="default" wrap className="whitespace-pre-wrap">
              {member.about_me}
            </Text>
          </PersonProfileSection>
        ) : null}
        {isTimedOut && member?.timed_out_until ? (
          <PersonProfileSection title="Moderation">
            <Badge tone="amber">
              {`Timed out until ${new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }).format(new Date(member.timed_out_until))}`}
            </Badge>
          </PersonProfileSection>
        ) : null}
        {joinedLabel ? (
          <PersonProfileSection title="Joined Space">
            <Text size="meta" tone="default">
              {joinedLabel}
            </Text>
          </PersonProfileSection>
        ) : null}
        <PersonSpaceProfileSections
          spaceId={spaceId}
          isMe={isMe}
          member={member}
          displayName={displayName}
          spaceNickname={spaceNickname}
          setSpaceNickname={setSpaceNickname}
          saveSpaceNickname={saveSpaceNickname}
          uploadingSpaceAvatar={uploadingSpaceAvatar}
          handleSpaceAvatarFile={handleSpaceAvatarFile}
          privateNote={privateNote}
          setPrivateNote={setPrivateNote}
          savePrivateNote={savePrivateNote}
        />
      </PersonProfile>

      <ChatPersonProfileDialogs
        spaceId={spaceId}
        userId={userId}
        displayName={displayName}
        confirmBlock={confirmBlock}
        setConfirmBlock={setConfirmBlock}
        runBlock={runBlock}
        reportOpen={reportOpen}
        setReportOpen={setReportOpen}
        banOpen={banOpen}
        setBanOpen={setBanOpen}
        timeoutOpen={timeoutOpen}
        setTimeoutOpen={setTimeoutOpen}
        onClose={onClose}
      />
    </>
  );
}
