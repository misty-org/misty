import { GroupRow, RowGroup } from "@misty-ui/mobile";
import { PersonAvatar } from "@/features/spaces/chats/PersonAvatar";
import type { SavedAccount } from "@/state/accountSaved";
import { mistyCloud, serverName } from "@/state/servers";

/** Who it is, and on which server when it isn't Misty's own. */
export const accountLine = ({ account, server }: SavedAccount) =>
  server === mistyCloud ? account.email : `${account.email} · ${serverName(server)}`;

/** The accounts this phone is signed in to but doesn't have open. */
export function OtherAccounts({
  accounts,
  opening,
  onPress,
}: {
  accounts: readonly SavedAccount[];
  /** The one that is being opened. */ opening?: string;
  onPress: (saved: SavedAccount) => void;
}) {
  if (!accounts.length) return null;
  return (
    <RowGroup>
      {accounts.map((saved) => {
        const { id, username, picture, outline } = saved.account;
        return (
          <GroupRow
            key={id}
            acts
            face={
              <PersonAvatar id={id} name={username} picture={picture} outline={outline} size="sm" />
            }
            label={username}
            line={accountLine(saved)}
            lines={1}
            busy={opening === id}
            disabled={Boolean(opening)}
            onPress={() => onPress(saved)}
          />
        );
      })}
    </RowGroup>
  );
}
