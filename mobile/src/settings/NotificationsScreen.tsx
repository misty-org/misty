import { agentNoticeChoices, type AgentNotices } from "@misty/work/notices/phone_notices";
import { spaceNoticeChoices, type SpaceNotices } from "@misty/work/spaces/message_notices";
import { Button, ChoiceRow, GroupRow, Notice, RowGroup, SectionHeading } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { BellOff } from "lucide-react-native";
import { Linking, View } from "react-native";
import { useAttempt } from "@/account/use_attempt";
import { client, useAccount } from "@/model/account_store";
import { chatName, useChats } from "@/model/chat_store";
import { useNotices } from "@/model/notice_store";
import type { Pages } from "@/shell/pages";
import { SettingsPage } from "./SettingsPage";

const spaceLines: Partial<Record<SpaceNotices, string>> = {
  mentions: "Direct messages, mentions and threads you follow",
  all: "Every message in your Spaces, gathered by chat",
};
const agentLines: Partial<Record<AgentNotices, string>> = {
  all: "One notification for all of your agents",
  needs_you: "Only when an agent waits for your answer",
};

/** What reaches the lock screen: one notification for each chat, and one for all agents, unless the phone holds them back. */
export function NotificationsScreen({ navigation }: NativeStackScreenProps<Pages, "Notifications">) {
  const { push, notifyFor } = useAccount();
  const { problem: refused, attempt } = useAttempt();
  const { agents, mutedSpaces, problem, choose, muteSpace, save } = useNotices();
  const { chats, people, spaces: known, setMuted } = useChats();
  const nameOf = (id: string) => known.find((space) => space.id === id)?.name;
  const muted = [
    ...mutedSpaces.flatMap((id) => {
      const name = nameOf(id);
      return name ? [{ id, name, line: "The whole Space", unmute: () => muteSpace(id, false) }] : [];
    }),
    ...chats.flatMap((chat) => (chat.muted ? [{ id: chat.id, name: chatName(chat, people), line: nameOf(chat.spaceId), unmute: () => setMuted(chat.id, false) }] : [])),
  ];
  const allowed = push === "granted";
  const chooseSpaces = (next: SpaceNotices) =>
    attempt(async () => {
      useAccount.setState({ notifyFor: next });
      try {
        await client.setNotifyFor(next);
        choose({ spaces: next });
      } catch (error) {
        useAccount.setState({ notifyFor });
        throw error;
      }
    });
  return (
    <SettingsPage title="Notifications" onBack={navigation.goBack}>
      {push === "unasked" ? (
        <Notice
          className="mx-3"
          message="Misty hasn't been allowed to send notifications yet."
          action={{ label: "Turn on", onPress: () => void attempt(async () => useAccount.setState({ push: await client.askToNotify() })) }}
        />
      ) : push === "denied" ? (
        <Notice className="mx-3" message="Notifications are off for Misty in this phone's settings." action={{ label: "Open settings", onPress: () => void Linking.openSettings() }} />
      ) : null}
      {refused ? <Notice tone="error" className="mx-3" message={refused} /> : null}
      {problem ? <Notice tone="error" className="mx-3" message={`This isn't saved yet. ${problem}`} action={{ label: "Try again", onPress: () => void save() }} /> : null}
      <View>
        <SectionHeading title="Space messages" />
        <RowGroup>
          {spaceNoticeChoices.map(({ value, label }) => (
            <ChoiceRow key={value} label={label} line={spaceLines[value]} disabled={!allowed} selected={notifyFor === value} onPress={() => void chooseSpaces(value)} />
          ))}
        </RowGroup>
      </View>
      <View>
        <SectionHeading title="Agents" />
        <RowGroup note="A notification never shows a message, a prompt, a command or code.">
          {agentNoticeChoices.map(({ value, label }) => (
            <ChoiceRow key={value} label={label} line={agentLines[value]} disabled={!allowed} selected={agents === value} onPress={() => choose({ agents: value })} />
          ))}
        </RowGroup>
      </View>
      {muted.length ? (
        <View>
          <SectionHeading title="Muted" />
          <RowGroup>
            {muted.map(({ id, name, line, unmute }) => (
              <GroupRow key={id} label={name} line={line} icon={BellOff} end={<Button label="Unmute" accessibilityHint={name} onPress={unmute} />} />
            ))}
          </RowGroup>
        </View>
      ) : null}
    </SettingsPage>
  );
}
