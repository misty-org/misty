import { Button, ConfirmSheet, GroupRow, PaneLoading, RowGroup, SectionHeading } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Globe, LogOut, Monitor, Smartphone } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useLoad } from "@/account/use_attempt";
import { activeText, sessionName } from "@/account/words";
import { client, useAccount } from "@/model/account_store";
import type { Session } from "@/model/account_types";
import type { Pages } from "@/shell/pages";
import { SettingsPage } from "./SettingsPage";

const iconOf = ({ platform }: Session) => (platform === "ios" || platform === "android" ? Smartphone : platform === "web" ? Globe : Monitor);

/** Everywhere the account is signed in, with a way to end each. */
export function SessionsScreen({ navigation }: NativeStackScreenProps<Pages, "Sessions">) {
  const { sessions, loadSessions } = useAccount();
  const { problem, retry } = useLoad(loadSessions);
  // Keeps the session drawn while its sheet slides away.
  const [ending, setEnding] = useState<Session>();
  const [asking, setAsking] = useState<"one" | "others">();
  const close = () => setAsking(undefined);
  const here = sessions?.find((item) => item.current);
  const others = sessions?.filter((item) => !item.current).sort((a, b) => b.lastUsedAt - a.lastUsedAt) ?? [];
  const drop = (gone: (item: Session) => boolean) => useAccount.setState((state) => ({ sessions: state.sessions?.filter((item) => !gone(item)) }));
  return (
    <SettingsPage title="Where you're signed in" onBack={navigation.goBack}>
      {!sessions ? (
        <PaneLoading label="Loading where you're signed in" problem={problem} onRetry={retry} />
      ) : (
        <>
          {here ? (
            <RowGroup>
              <GroupRow label={sessionName(here)} line="This phone" icon={iconOf(here)} />
            </RowGroup>
          ) : null}
          {others.length ? (
            <>
              <View className="gap-1">
                <SectionHeading title="Other devices" />
                <RowGroup>
                  {others.map((item) => (
                    <GroupRow
                      key={item.id}
                      label={sessionName(item)}
                      line={activeText(item.lastUsedAt)}
                      icon={iconOf(item)}
                      end={
                        <Button
                          label="Sign out"
                          accessibilityHint={sessionName(item)}
                          onPress={() => {
                            setEnding(item);
                            setAsking("one");
                          }}
                        />
                      }
                    />
                  ))}
                </RowGroup>
              </View>
              <RowGroup>
                <GroupRow label="Sign out everywhere else" icon={LogOut} danger acts onPress={() => setAsking("others")} />
              </RowGroup>
            </>
          ) : null}
        </>
      )}
      <ConfirmSheet
        danger
        open={asking === "one"}
        onClose={close}
        title={`Sign out of ${ending ? sessionName(ending) : "this device"}?`}
        body="It has to sign in again to reach your account."
        confirm="Sign out"
        onConfirm={async () => {
          if (!ending) return;
          await client.endSession(ending.id);
          drop((item) => item.id === ending.id);
        }}
      />
      <ConfirmSheet
        danger
        open={asking === "others"}
        onClose={close}
        title={others.length === 1 ? "Sign out of 1 other device?" : `Sign out of ${others.length} other devices?`}
        body="Every other device has to sign in again to reach your account."
        confirm="Sign out"
        onConfirm={async () => {
          await client.endOtherSessions();
          drop((item) => !item.current);
        }}
      />
    </SettingsPage>
  );
}
