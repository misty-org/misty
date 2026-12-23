import { useEffect, useState } from "react";
import { Ban, Undo2 } from "lucide-react";
import {
  BackButton,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  MenuItem,
  PaneLoading,
  PersonProfile,
  PersonProfileSection,
  PresenceFace,
  PropertyList,
  notify,
  useStack,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import {
  ChatAvatar,
  blockPerson,
  loadSpaceMembers,
  unblockPerson,
  useBlockedIds,
  useMemberPicture,
  useSpacesStore,
} from "@/features/spaces";
import { useAccountPresence } from "@/shared/lib/account_presence";
import { avatarOutline } from "@/shared/lib/avatar_decoration";

const joinedFormat = new Intl.DateTimeFormat(undefined, {
  month: "long",
  day: "numeric",
  year: "numeric",
});

const failed = () => notify({ message: "That didn’t go through. Try again.", tone: "error" });

export function PersonScreen({ spaceId, userId }: { spaceId: string; userId: string }) {
  const stack = useStack();
  const { user } = useAuth();
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const member = members?.find((item) => item.user_id === userId);
  const [loadError, setLoadError] = useState("");
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (members) return;
    let current = true;
    void loadSpaceMembers(spaceId)
      .then(() => {
        if (current && !useSpacesStore.getState().membersBySpace[spaceId])
          setLoadError("The Space’s people couldn’t load.");
      })
      .catch((error: unknown) => {
        if (current)
          setLoadError(
            error instanceof Error ? error.message : "The Space’s people couldn’t load.",
          );
      });
    return () => {
      current = false;
    };
  }, [members, spaceId, attempt]);
  const presence = useAccountPresence((state) => state.byUser[userId]);
  const custom = useAccountPresence((state) => state.customByUser[userId]);
  const picture = useMemberPicture(userId, member?.avatar_version ?? 0, member?.portrait_slot);
  const blocked = useBlockedIds().has(userId);
  const me = user?.id === userId;
  const bar = (
    <FramedBar start={stack?.canGoBack ? <BackButton onClick={stack.pop} /> : undefined} />
  );
  if (!member)
    return (
      <FramedPage toolbar={bar}>
        {members ? (
          <EmptyState title="Profile isn’t available" />
        ) : loadError ? (
          <ErrorState
            title="Profile couldn’t load"
            line={loadError}
            action={{
              label: "Try again",
              variant: "secondary",
              onClick: () => {
                setLoadError("");
                setAttempt((count) => count + 1);
              },
            }}
          />
        ) : (
          <PaneLoading label="Loading the profile" />
        )}
      </FramedPage>
    );
  return (
    <FramedPage toolbar={bar}>
      <PersonProfile
        label="Profile"
        name={member.name}
        line={presence && presence !== "offline" ? custom || undefined : undefined}
        face={
          <PresenceFace presence={me ? (presence ?? "online") : (presence ?? "offline")} face="xl">
            <ChatAvatar
              id={userId}
              name={member.name}
              size="xl"
              src={picture ?? undefined}
              outline={avatarOutline(member.avatar_decoration)}
            />
          </PresenceFace>
        }
        menu={
          me ? undefined : blocked ? (
            <MenuItem
              icon={<Undo2 />}
              label="Unblock"
              onSelect={() => void unblockPerson(userId).catch(failed)}
            />
          ) : (
            <MenuItem
              icon={<Ban />}
              label="Block"
              onSelect={() => void blockPerson(userId).catch(failed)}
            />
          )
        }
      >
        <PersonProfileSection>
          <PropertyList
            layout="grouped"
            items={[{ label: "Joined", value: joinedFormat.format(new Date(member.joined_at)) }]}
          />
        </PersonProfileSection>
      </PersonProfile>
    </FramedPage>
  );
}
