import { accountClosingMessage } from "@misty/core/account/accountLimitMessages";
import { ConfirmSheet, GroupRow, Icon, Notice, Press, RowGroup, Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Bug, ChevronRight, CreditCard, LogOut, Mic, Volume2 } from "lucide-react-native";
import { useState } from "react";
import { Linking, View } from "react-native";
import { openProblemReportDraft } from "@/features/account/links";
import { useAttempt } from "@/features/account/useAttempt";
import { showingNames } from "@/features/account/words";
import { CallSoundSheet } from "@/features/spaces/calls/CallSoundSheet";
import { PersonAvatar } from "@/features/spaces/chats/PersonAvatar";
import { client, useAccount, useMe } from "@/state/accountStore";
import { useDoNotDisturb } from "@/state/doNotDisturb";
import { useNotices } from "@/state/noticeStore";
import { usePresenceLock } from "@/state/presenceLock";
import { alertsMessage, useServerAlerts } from "@/state/serverAlerts";
import { mistyCloud } from "@/state/servers";
import { AgentRulesButton } from "@/features/account/permissions/AgentRulesButton";
import type { Pages } from "@/app/shell/pages";
import { settingsPages, type SettingsPageName } from "@/app/shell/settingsPages";
import { MicrophoneSheet } from "./MicrophoneSheet";
import { appVersion, notifyForNames, themeNames } from "./names";
import { SettingsPage } from "./SettingsPage";

/** The person's account and the app's settings. It lists only what exists, as the desktop's does. */
export function SettingsScreen({ navigation }: NativeStackScreenProps<Pages, "Settings">) {
  const me = useMe();
  const notifyFor = useNotices((state) => state.spaces);
  const quiet = useDoNotDisturb((state) => state.on);
  const alerts = useServerAlerts((state) => state.alerts);
  const { status, theme, push, forget, server, others } = useAccount();
  const { busy, problem, attempt } = useAttempt();
  const [leaving, setLeaving] = useState(false);
  const [adjusting, setAdjusting] = useState(false);
  const [testing, setTesting] = useState(false);
  const row = (page: SettingsPageName, value?: string) => (
    <GroupRow
      label={settingsPages[page].label}
      icon={settingsPages[page].icon}
      value={value}
      onPress={() => navigation.navigate(page)}
    />
  );
  return (
    <SettingsPage
      title="Settings"
      onBack={navigation.goBack}
      actions={<AgentRulesButton page="settings" />}
    >
      <Press
        scrolls
        accessibilityLabel={`Profile, ${me.username}, ${me.email}`}
        wash="rounded-xl bg-row-active"
        className="mx-3 flex-row items-center gap-3 rounded-xl px-2.5 py-2"
        onPress={() => navigation.navigate("Profile")}
      >
        <PersonAvatar
          id={me.id}
          name={me.username}
          picture={me.picture}
          outline={me.outline}
          size="lg"
        />
        <View className="min-w-0 flex-1">
          <Text oneLine size="page" tone="bright" weight="semibold">
            {me.username}
          </Text>
          <Text oneLine size="meta" tone="muted">
            {me.email}
          </Text>
        </View>
        <Icon icon={ChevronRight} size="detail" color="cream-muted" />
      </Press>
      {me.deleteAt ? (
        <Notice
          className="mx-3"
          message={accountClosingMessage(new Date(me.deleteAt).toISOString())}
          action={{
            label: "Export",
            onPress: () => navigation.navigate("Profile", { exporting: true }),
          }}
        />
      ) : null}
      {alerts.length ? <Notice className="mx-3" message={alertsMessage(alerts)} /> : null}
      {problem ? <Notice tone="error" className="mx-3" message={problem} /> : null}
      <RowGroup>
        {row("Status", showingNames[status.showing])}
        {row("Accounts", others.length ? `${others.length + 1}` : undefined)}
        {row("Security")}
        {server === mistyCloud ? (
          <GroupRow
            acts
            label="Plan and billing"
            line="On Misty’s website"
            icon={CreditCard}
            busy={busy}
            onPress={() =>
              void attempt(async () =>
                Linking.openURL(await client.websitePage("/settings/subscription")),
              )
            }
          />
        ) : null}
      </RowGroup>
      <RowGroup>
        {row(
          "Notifications",
          push !== "granted" ? "Off" : quiet ? "Do not disturb" : notifyForNames[notifyFor],
        )}
        <GroupRow acts label="Calls" icon={Volume2} onPress={() => setAdjusting(true)} />
        <GroupRow acts label="Test microphone" icon={Mic} onPress={() => setTesting(true)} />
        {row("Appearance", themeNames[theme])}
        {row("Diffs")}
        {row("Blocked")}
      </RowGroup>
      <RowGroup>
        {row("Usage")}
        {row("Storage")}
      </RowGroup>
      <RowGroup>
        {row("About", appVersion)}
        <GroupRow
          label="Report a problem"
          icon={Bug}
          acts
          onPress={() => void openProblemReportDraft()}
        />
        <GroupRow label="Sign out" icon={LogOut} acts onPress={() => setLeaving(true)} />
      </RowGroup>
      <CallSoundSheet open={adjusting} onClose={() => setAdjusting(false)} />
      <MicrophoneSheet open={testing} onClose={() => setTesting(false)} />
      <ConfirmSheet
        open={leaving}
        onClose={() => setLeaving(false)}
        title="Sign out of Misty?"
        body="Your agents keep running on your computers."
        confirm="Sign out"
        danger
        onConfirm={async () => {
          await client.signOut();
          usePresenceLock.getState().reset();
          // The sheet goes first, so the welcome page isn't raised under it.
          setTimeout(() => forget(), 250);
        }}
      />
    </SettingsPage>
  );
}
