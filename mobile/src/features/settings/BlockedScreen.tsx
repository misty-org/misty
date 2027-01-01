import { Button, EmptyState, GroupRow, Notice, PaneLoading, RowGroup } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { PersonAvatar } from "@/features/spaces/chats/PersonAvatar";
import { useAttempt, useLoad } from "@/features/account/useAttempt";
import { client, useAccount } from "@/state/accountStore";
import type { Pages } from "@/app/shell/pages";
import { SettingsPage } from "./SettingsPage";

/** The people who can't write to this person, and whose messages are hidden from them. */
export function BlockedScreen({ navigation }: NativeStackScreenProps<Pages, "Blocked">) {
  const { blocked, loadBlocked } = useAccount();
  const { problem, retry } = useLoad(loadBlocked);
  const { busy, problem: refused, attempt } = useAttempt();
  const [id, setId] = useState<string>();
  const unblock = (person: string) => {
    setId(person);
    void attempt(async () => {
      await client.unblock(person);
      useAccount.setState((state) => ({
        blocked: state.blocked?.filter((item) => item.id !== person),
      }));
    });
  };
  return (
    <SettingsPage title="Blocked people" onBack={navigation.goBack}>
      {refused ? <Notice tone="error" className="mx-3" message={refused} /> : null}
      {!blocked ? (
        <PaneLoading label="Loading blocked people" problem={problem} onRetry={retry} />
      ) : blocked.length ? (
        <RowGroup>
          {blocked.map((person) => (
            <GroupRow
              key={person.id}
              label={person.username}
              face={
                <PersonAvatar
                  id={person.id}
                  name={person.username}
                  picture={person.picture}
                  size="sm"
                />
              }
              end={
                <Button
                  label="Unblock"
                  accessibilityHint={person.username}
                  busy={busy && id === person.id}
                  disabled={busy}
                  onPress={() => unblock(person.id)}
                />
              }
            />
          ))}
        </RowGroup>
      ) : (
        <EmptyState title="Nobody is blocked" />
      )}
    </SettingsPage>
  );
}
