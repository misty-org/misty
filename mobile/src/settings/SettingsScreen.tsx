import { Avatar, ConfirmSheet, GroupRow, Icon, Notice, Press, RowGroup, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ChevronRight, LogOut, Volume2 } from "lucide-react-native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { longDate, showingNames } from "@/account/words";
import { CallSoundSheet } from "@/calls/CallSoundSheet";
import { client, useAccount, useMe } from "@/model/account_store";
import { forgetComputers } from "@/places/sign_out";
import type { Pages } from "@/shell/pages";
import { settingsPages, type SettingsPageName } from "@/shell/settings_pages";
import { appVersion, notifyForNames, themeNames } from "./names";
import { SettingsPage } from "./SettingsPage";

/** The person's account and the app's settings. It lists only what exists, as the desktop's does. */
export function SettingsScreen({ navigation }: NativeStackScreenProps<Pages, "Settings">) {
  const me = useMe();
  const { status, theme, notifyFor, push, computers, loadComputers, forget } = useAccount();
  const [leaving, setLeaving] = useState(false);
  const [adjusting, setAdjusting] = useState(false);
  const online = computers?.filter((item) => item.online).length;
  // The number beside Computers is what it was until this comes, so nothing is said if it doesn't.
  useEffect(() => void loadComputers().catch(() => undefined), [loadComputers]);
  const row = (page: SettingsPageName, value?: string) => (
    <GroupRow label={settingsPages[page].label} icon={settingsPages[page].icon} value={value} onPress={() => navigation.navigate(page)} />
  );
  return (
    <SettingsPage title="Settings" onBack={navigation.goBack}>
      <Press
        scrolls
        accessibilityLabel={`Profile, ${me.username}, ${me.email}`}
        wash="rounded-xl bg-row-active"
        className="mx-3 flex-row items-center gap-3 rounded-xl px-2.5 py-2"
        onPress={() => navigation.navigate("Profile")}
      >
        <Avatar id={me.id} name={me.username} picture={me.picture} size="lg" />
        <View className="min-w-0 flex-1">
          <Text oneLine size="page" tone="bright" weight="semibold">{me.username}</Text>
          <Text oneLine size="meta" tone="muted">{me.email}</Text>
        </View>
        <Icon icon={ChevronRight} size="detail" color="cream-muted" />
      </Press>
      {me.deleteAt ? (
        <Notice className="mx-3" message={`This account is closing and is read-only. You can open and export everything until ${longDate(me.deleteAt)}, when it is deleted.`} />
      ) : null}
      <RowGroup>
        {row("Status", showingNames[status.showing])}
        {row("Security")}
        {row("Computers", !computers ? undefined : computers.length ? `${online} online` : "None")}
      </RowGroup>
      <RowGroup>
        {row("Notifications", push === "granted" ? notifyForNames[notifyFor] : "Off")}
        <GroupRow acts label="Calls" icon={Volume2} onPress={() => setAdjusting(true)} />
        {row("Appearance", themeNames[theme])}
        {row("Blocked")}
      </RowGroup>
      <RowGroup>
        {row("Memory")}
        {row("Extensions")}
        {row("Usage")}
      </RowGroup>
      <RowGroup>
        {row("About", appVersion)}
        <GroupRow label="Sign out" icon={LogOut} acts onPress={() => setLeaving(true)} />
      </RowGroup>
      <CallSoundSheet open={adjusting} onClose={() => setAdjusting(false)} />
      <ConfirmSheet
        open={leaving}
        onClose={() => setLeaving(false)}
        title="Sign out of Misty?"
        body="Your agents keep running on your computers. File changes they don't have yet are kept on this phone."
        confirm="Sign out"
        danger
        onConfirm={async () => {
          // It needs the sign-in to send the last changes to the computers.
          await forgetComputers("keep");
          await client.signOut();
          // The sheet goes first, so the welcome page isn't raised under it.
          setTimeout(() => forget(), 250);
        }}
      />
    </SettingsPage>
  );
}
