import { Button, notify, PaneLoading } from "@misty-ui/desktop";
import { DesktopSettingsRow as Row } from "@/features/settings";
import {
  ChatAvatar,
  unblockPerson,
  useBlocked,
  useMemberPicture,
  type BlockedPerson,
} from "@/features/spaces";
import { avatarOutline } from "@/shared/lib/avatarDecoration";

function BlockedFace({ person }: { person: BlockedPerson }) {
  const picture = useMemberPicture(person.user_id, person.avatar_version ?? 0);
  return (
    <ChatAvatar
      id={person.user_id}
      name={person.username}
      size="xs"
      src={picture ?? undefined}
      outline={avatarOutline(person.avatar_decoration)}
    />
  );
}

export function BlockedSection() {
  const blocked = useBlocked();
  if (!blocked.data)
    return (
      <PaneLoading
        label="Loading blocked people"
        row
        error={blocked.error ? "Blocked people couldn't load." : null}
        onRetry={() => void blocked.reload({ force: true })}
      />
    );
  if (!blocked.data.length) return <Row label="Nobody is blocked">{null}</Row>;
  return (
    <>
      {blocked.data.map((person) => (
        <Row key={person.user_id} label={person.username} leading={<BlockedFace person={person} />}>
          <Button
            size="sm"
            onClick={() =>
              void unblockPerson(person.user_id).catch(() =>
                notify({ message: "They couldn't be unblocked. Try again.", tone: "error" }),
              )
            }
          >
            Unblock
          </Button>
        </Row>
      ))}
    </>
  );
}
