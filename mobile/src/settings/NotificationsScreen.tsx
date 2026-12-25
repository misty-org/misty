import { agentNoticeChoices, dueReminderChoices, taskNoticeChoices, type AgentNotices, type TaskNotices } from "@misty/work/notices/phone_notices";
import { spaceNoticeChoices, type SpaceNotices } from "@misty/work/spaces/message_notices";
import { Button, ChoiceRow, GroupRow, Notice, RowGroup, SectionHeading, SwitchRow } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { BellOff } from "lucide-react-native";
import { useEffect, useState } from "react";
import { AppState, Linking, View } from "react-native";
import { useAttempt } from "@/account/use_attempt";
import { client, useAccount } from "@/model/account_store";
import { chatName, useChats } from "@/model/chat_store";
import { useDoNotDisturb } from "@/model/do_not_disturb";
import { useNotices } from "@/model/notice_store";
import type { Pages } from "@/shell/pages";
import { phoneSettings, phoneWord } from "@/shell/this_phone";
import { noticeAllowances, openNoticeSettings, type NoticeAllowances } from "../../modules/notices";
import { CallSoundRows } from "./CallSoundRows";
import { SettingsPage } from "./SettingsPage";

const spaceLines: Partial<Record<SpaceNotices, string>> = {
  mentions: "Direct messages, mentions and threads you follow",
  all: "Every message in your Spaces, gathered by chat",
};
const agentLines: Partial<Record<AgentNotices, string>> = {
  all: "One notification for all of your agents",
  needs_you: "Only when an agent waits for your answer",
};

const taskLines: Partial<Record<TaskNotices, string>> = {
  all: "One notification for all of your tasks",
  aimed: "Not for comments that don’t name you",
};

/** Whether the phone lets notifications sound and count. It can be another once the person comes back from its settings. */
function usePhoneAllows() {
  const [allows, setAllows] = useState<NoticeAllowances>();
  useEffect(() => {
    const read = () => void noticeAllowances().then(setAllows, () => undefined);
    read();
    const watching = AppState.addEventListener("change", (state) => state === "active" && read());
    return () => watching.remove();
  }, []);
  return allows;
}

/** What reaches the lock screen: one notification for each chat, one for all agents and one for all tasks, unless the phone holds them back. */
export function NotificationsScreen({ navigation }: NativeStackScreenProps<Pages, "Notifications">) {
  const push = useAccount((state) => state.push);
  const { problem: refused, attempt } = useAttempt();
  const { spaces, agents, tasks, due, mutedSpaces, problem, choose, muteSpace, save } = useNotices();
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
  const quiet = useDoNotDisturb((state) => state.on);
  const phone = usePhoneAllows();
  return (
    <SettingsPage title="Notifications" onBack={navigation.goBack}>
      {push === "unasked" ? (
        <Notice
          className="mx-3"
          message="Misty hasn't been allowed to send notifications yet."
          action={{ label: "Turn on", onPress: () => void attempt(async () => useAccount.setState({ push: await client.askToNotify() })) }}
        />
      ) : push === "denied" ? (
        <Notice className="mx-3" message={`Notifications are off for Misty in this ${phoneWord}'s settings.`} action={{ label: "Open settings", onPress: () => void Linking.openSettings() }} />
      ) : null}
      {refused ? <Notice tone="error" className="mx-3" message={refused} /> : null}
      {problem ? <Notice tone="error" className="mx-3" message={`This isn't saved yet. ${problem}`} action={{ label: "Try again", onPress: () => void save() }} /> : null}
      <RowGroup note={quiet ? "The choices below come back when you turn this off." : undefined}>
        <SwitchRow label="Do not disturb" line={`Silence message, task and agent notifications on this ${phoneWord}`} on={quiet} onChange={(on) => useDoNotDisturb.setState({ on })} />
      </RowGroup>
      <View>
        <SectionHeading title="Space messages" />
        <RowGroup>
          {spaceNoticeChoices.map(({ value, label }) => (
            <ChoiceRow key={value} label={label} line={spaceLines[value]} disabled={!allowed} selected={spaces === value} onPress={() => choose({ spaces: value })} />
          ))}
        </RowGroup>
      </View>
      <View>
        <SectionHeading title="Tasks" />
        <RowGroup>
          {taskNoticeChoices.map(({ value, label }) => (
            <ChoiceRow key={value} label={label} line={taskLines[value]} disabled={!allowed} selected={tasks === value} onPress={() => choose({ tasks: value })} />
          ))}
        </RowGroup>
      </View>
      <View>
        <SectionHeading title="Due dates" />
        <RowGroup note="Your open tasks that are due or late, once each morning.">
          {dueReminderChoices.map(({ value, label }) => (
            <ChoiceRow key={value} label={label} disabled={!allowed} selected={due === value} onPress={() => choose({ due: value })} />
          ))}
        </RowGroup>
      </View>
      <View>
        <SectionHeading title="Agents" />
        <RowGroup note="A notification never shows a message, a prompt, a command, code or what a task is called.">
          {agentNoticeChoices.map(({ value, label }) => (
            <ChoiceRow key={value} label={label} line={agentLines[value]} disabled={!allowed} selected={agents === value} onPress={() => choose({ agents: value })} />
          ))}
        </RowGroup>
      </View>
      {allowed && phone ? (
        <View>
          <SectionHeading title={`On this ${phoneWord}`} />
          <RowGroup note={`These are in ${phoneSettings}.`}>
            <GroupRow label="Sounds" value={phone.sound ? "On" : "Off"} onPress={() => void attempt(openNoticeSettings)} />
            <GroupRow label="Count on the app icon" value={phone.count ? "On" : "Off"} onPress={() => void attempt(openNoticeSettings)} />
          </RowGroup>
        </View>
      ) : null}
      <CallSoundRows />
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
