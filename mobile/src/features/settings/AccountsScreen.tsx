import {
  ActionSheet,
  afterSheet,
  ConfirmSheet,
  GroupRow,
  Notice,
  RowGroup,
  SectionHeading,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ArrowLeftRight, LogOut, Plus } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { accountLine, OtherAccounts } from "@/features/account/OtherAccounts";
import { useAttempt } from "@/features/account/useAttempt";
import { PersonAvatar } from "@/features/spaces/chats/PersonAvatar";
import type { SavedAccount } from "@/state/accountSaved";
import { useAccount, useMe } from "@/state/accountStore";
import { openAccount, signOutOther } from "@/state/switchAccount";
import type { Pages } from "@/app/shell/pages";
import { phoneWord } from "@/app/shell/thisPhone";
import { SettingsPage } from "./SettingsPage";

/** The accounts on this phone. One is open at a time, and nothing of the others shows in it. */
export function AccountsScreen({ navigation }: NativeStackScreenProps<Pages, "Accounts">) {
  const me = useMe();
  const { others, server } = useAccount();
  const [opening, setOpening] = useState<string>();
  // It stays drawn while its sheet slides away.
  const [held, setHeld] = useState<SavedAccount>();
  const [sheet, setSheet] = useState<"held" | "leave">();
  const { problem, attempt } = useAttempt();
  const open = (id?: string) => {
    setOpening(id ?? "new");
    void attempt(() => openAccount(id)).then((worked) => !worked && setOpening(undefined));
  };
  return (
    <SettingsPage title="Accounts" onBack={navigation.goBack}>
      {problem ? <Notice tone="error" className="mx-3" message={problem} /> : null}
      <RowGroup>
        <GroupRow
          face={
            <PersonAvatar
              id={me.id}
              name={me.username}
              picture={me.picture}
              outline={me.outline}
              size="sm"
            />
          }
          label={me.username}
          line={accountLine({ account: me, server })}
          lines={1}
          value="Open"
        />
      </RowGroup>
      {others.length ? (
        <View>
          <SectionHeading title="Switch accounts" />
          <OtherAccounts
            accounts={others}
            opening={opening}
            onPress={(saved) => {
              setHeld(saved);
              setSheet("held");
            }}
          />
        </View>
      ) : null}
      <RowGroup note="Misty starts again when you switch. Notifications come only for the account that is open, and a call you’re in ends.">
        <GroupRow
          label="Add another account"
          icon={Plus}
          acts
          busy={opening === "new"}
          disabled={Boolean(opening)}
          onPress={() => open()}
        />
      </RowGroup>
      <ActionSheet
        open={sheet === "held"}
        onClose={() => setSheet(undefined)}
        label={held?.account.username ?? "Account"}
        rows={
          held
            ? [
                {
                  label: `Switch to ${held.account.username}`,
                  icon: ArrowLeftRight,
                  onPress: () => open(held.account.id),
                },
                {
                  label: "Sign out",
                  icon: LogOut,
                  danger: true,
                  onPress: () => afterSheet(() => setSheet("leave")),
                },
              ]
            : []
        }
      />
      <ConfirmSheet
        danger
        open={sheet === "leave"}
        onClose={() => setSheet(undefined)}
        title={`Sign out of ${held?.account.username ?? "this account"}?`}
        body={`What this ${phoneWord} kept for it is removed. File changes its computers don’t have yet are kept.`}
        confirm="Sign out"
        onConfirm={() => held && signOutOther(held.account.id)}
      />
    </SettingsPage>
  );
}
