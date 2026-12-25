import { accountClosingMessage } from "@misty/work/account/account_limit_messages";
import { ConfirmSheet, GroupRow, Icon, Notice, Press, RowGroup, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ChevronRight, CreditCard, LogOut, Mic, Volume2 } from "lucide-react-native";
import { useEffect, useState } from "react";
import { Linking, View } from "react-native";
import { useAttempt } from "@/account/use_attempt";
import { showingNames } from "@/account/words";
import { CallSoundSheet } from "@/calls/CallSoundSheet";
import { PersonAvatar } from "@/chats/PersonAvatar";
import { client, useAccount, useMe } from "@/model/account_store";
import { useDoNotDisturb } from "@/model/do_not_disturb";
import { useNotices } from "@/model/notice_store";
import { usePresenceLock } from "@/model/presence_lock";
import { alertsMessage, useServerAlerts } from "@/model/server_alerts";
import { mistyCloud } from "@/model/servers";
import { forgetComputers } from "@/places/sign_out";
import type { Pages } from "@/shell/pages";
import { settingsPages, type SettingsPageName } from "@/shell/settings_pages";
import { phoneWord } from "@/shell/this_phone";
import { MicrophoneSheet } from "./MicrophoneSheet";
import { appVersion, notifyForNames, themeNames } from "./names";
import { SettingsPage } from "./SettingsPage";

/** The person's account and the app's settings. It lists only what exists, as the desktop's does. */
export function SettingsScreen({ navigation }: NativeStackScreenProps<Pages, "Settings">) {
  const me = useMe();
  const notifyFor = useNotices((state) => state.spaces);
  const quiet = useDoNotDisturb((state) => state.on);
  const alerts = useServerAlerts((state) => state.alerts);
  const { status, theme, push, computers, loadComputers, forget, server, others } = useAccount();
  const { busy, problem, attempt } = useAttempt();
  const [leaving, setLeaving] = useState(false);
  const [adjusting, setAdjusting] = useState(false);
  const [testing, setTesting] = useState(false);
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
        <PersonAvatar id={me.id} name={me.username} picture={me.picture} outline={me.outline} size="lg" />
        <View className="min-w-0 flex-1">
          <Text oneLine size="page" tone="bright" weight="semibold">{me.username}</Text>
          <Text oneLine size="meta" tone="muted">{me.email}</Text>
        </View>
        <Icon icon={ChevronRight} size="detail" color="cream-muted" />
      </Press>
      {me.deleteAt ? (
        <Notice className="mx-3" message={accountClosingMessage(new Date(me.deleteAt).toISOString())} action={{ label: "Export", onPress: () => navigation.navigate("Profile", { exporting: true }) }} />
      ) : null}
      {alerts.length ? <Notice className="mx-3" message={alertsMessage(alerts)} /> : null}
      {problem ? <Notice tone="error" className="mx-3" message={problem} /> : null}
      <RowGroup>
        {row("Status", showingNames[status.showing])}
        {row("Accounts", others.length ? `${others.length + 1}` : undefined)}
        {row("Security")}
        {row("DeviceTrust")}
        {row("Computers", !computers ? undefined : computers.length ? `${online} online` : "None")}
        {server === mistyCloud ? (
          <GroupRow acts label="Plan and billing" line="On Misty’s website" icon={CreditCard} busy={busy} onPress={() => void attempt(async () => Linking.openURL(await client.websitePage("/settings/subscription")))} />
        ) : null}
      </RowGroup>
      <RowGroup>
        {row("Notifications", push !== "granted" ? "Off" : quiet ? "Do not disturb" : notifyForNames[notifyFor])}
        <GroupRow acts label="Calls" icon={Volume2} onPress={() => setAdjusting(true)} />
        <GroupRow acts label="Test microphone" icon={Mic} onPress={() => setTesting(true)} />
        {row("Appearance", themeNames[theme])}
        {row("Diffs")}
        {row("Blocked")}
      </RowGroup>
      <RowGroup>
        {row("Calendar")}
        {row("Memory")}
        {row("Extensions")}
        {row("EditorAi")}
        {row("StorageAccounts")}
        {row("Usage")}
        {row("Storage")}
      </RowGroup>
      <RowGroup>
        {row("About", appVersion)}
        <GroupRow label="Sign out" icon={LogOut} acts onPress={() => setLeaving(true)} />
      </RowGroup>
      <CallSoundSheet open={adjusting} onClose={() => setAdjusting(false)} />
      <MicrophoneSheet open={testing} onClose={() => setTesting(false)} />
      <ConfirmSheet
        open={leaving}
        onClose={() => setLeaving(false)}
        title="Sign out of Misty?"
        body={`Your agents keep running on your computers. File changes they don't have yet are kept on this ${phoneWord}.`}
        confirm="Sign out"
        danger
        onConfirm={async () => {
          // It needs the sign-in to send the last changes to the computers.
          await forgetComputers("keep");
          await client.signOut();
          usePresenceLock.getState().reset();
          // The sheet goes first, so the welcome page isn't raised under it.
          setTimeout(() => forget(), 250);
        }}
      />
    </SettingsPage>
  );
}
