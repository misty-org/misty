import {
  dueReminderChoices,
  noticeKindOn,
  noticeKinds,
  resolveHostSeverities,
  taskNoticeChoices,
  type TaskNotices,
} from "@misty/live/notices/phoneNotices";
import { spaceNoticeChoices, type SpaceNotices } from "@misty/live/spaces/messageNotices";
import {
  Button,
  ChoiceRow,
  GroupRow,
  Notice,
  RowGroup,
  SectionHeading,
  SwitchRow,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { BellOff } from "lucide-react-native";
import { useEffect, useState } from "react";
import { AppState, Linking, View } from "react-native";
import { useAttempt } from "@/features/account/useAttempt";
import { client, useAccount } from "@/state/accountStore";
import { chatName, useChats } from "@/state/chatStore";
import { useDoNotDisturb } from "@/state/doNotDisturb";
import { useNotices } from "@/state/noticeStore";
import type { Pages } from "@/app/shell/pages";
import { phoneSettings, phoneWord } from "@/app/shell/thisPhone";
import { noticeAllowances, openNoticeSettings, type NoticeAllowances } from "../../../modules/notices";
import { CallSoundRows } from "./CallSoundRows";
import { SettingsPage } from "./SettingsPage";

const spaceLines: Partial<Record<SpaceNotices, string>> = {
  mentions: "Direct messages, mentions and threads you follow",
  all: "Every message in your Spaces, gathered by chat",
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
export function NotificationsScreen({
  navigation,
}: NativeStackScreenProps<Pages, "Notifications">) {
  const push = useAccount((state) => state.push);
  const computers = useAccount((state) => state.computers);
  const { problem: refused, attempt } = useAttempt();
  const {
    spaces,
    severities,
    hostSeverities,
    tasks,
    due,
    mutedSpaces,
    problem,
    choose,
    setKind,
    clearHostOverride,
    loadPreferences,
    muteSpace,
    save,
  } = useNotices();
  const { chats, people, spaces: known, setMuted } = useChats();
  const [selectedHostId, setSelectedHostId] = useState<string>("");

  useEffect(() => {
    void loadPreferences();
  }, [loadPreferences]);

  const nameOf = (id: string) => known.find((space) => space.id === id)?.name;
  const muted = [
    ...mutedSpaces.flatMap((id) => {
      const name = nameOf(id);
      return name
        ? [{ id, name, line: "The whole Space", unmute: () => muteSpace(id, false) }]
        : [];
    }),
    ...chats.flatMap((chat) =>
      chat.muted
        ? [
            {
              id: chat.id,
              name: chatName(chat, people),
              line: nameOf(chat.spaceId),
              unmute: () => setMuted(chat.id, false),
            },
          ]
        : [],
    ),
  ];
  const allowed = push === "granted";
  const quiet = useDoNotDisturb((state) => state.on);
  const phone = usePhoneAllows();
  const linkedComputers = computers ?? [];
  const activeHostId =
    selectedHostId && linkedComputers.some((computer) => computer.id === selectedHostId)
      ? selectedHostId
      : "";
  const activeSeverities = resolveHostSeverities(
    { default: severities, hosts: hostSeverities },
    activeHostId || undefined,
  );
  const hasHostOverride = Boolean(activeHostId && hostSeverities[activeHostId]);

  return (
    <SettingsPage title="Notifications" onBack={navigation.goBack}>
      {push === "unasked" ? (
        <Notice
          className="mx-3"
          message="Misty hasn't been allowed to send notifications yet."
          action={{
            label: "Turn on",
            onPress: () =>
              void attempt(async () => useAccount.setState({ push: await client.askToNotify() })),
          }}
        />
      ) : push === "denied" ? (
        <Notice
          className="mx-3"
          message={`Notifications are off for Misty in this ${phoneWord}'s settings.`}
          action={{ label: "Open settings", onPress: () => void Linking.openSettings() }}
        />
      ) : null}
      {refused ? <Notice tone="error" className="mx-3" message={refused} /> : null}
      {problem ? (
        <Notice
          tone="error"
          className="mx-3"
          message={`This isn't saved yet. ${problem}`}
          action={{ label: "Try again", onPress: () => void save() }}
        />
      ) : null}
      <RowGroup note={quiet ? "The choices below come back when you turn this off." : undefined}>
        <SwitchRow
          label="Do not disturb"
          line={`Silence message, task and agent notifications on this ${phoneWord}`}
          on={quiet}
          onChange={(on) => useDoNotDisturb.setState({ on })}
        />
      </RowGroup>
      <View>
        <SectionHeading title="Agents & alerts by kind" />
        <RowGroup note="A notification never shows a message, a prompt, a command, code or what a task is called.">
          {noticeKinds.map(({ id, label, description }) => (
            <SwitchRow
              key={`${activeHostId || "default"}:${id}`}
              label={label}
              line={description}
              disabled={!allowed}
              on={noticeKindOn(activeSeverities, id)}
              onChange={(on) => setKind(id, on, activeHostId || undefined)}
            />
          ))}
        </RowGroup>
      </View>
      {linkedComputers.length > 1 ? (
        <View>
          <SectionHeading title="Per-computer alerts" />
          <RowGroup note="Override which kinds push from a specific computer.">
            <ChoiceRow
              label="All computers (default)"
              disabled={!allowed}
              selected={activeHostId === ""}
              onPress={() => setSelectedHostId("")}
            />
            {linkedComputers.map((computer) => {
              const overridden = Boolean(hostSeverities[computer.id]);
              return (
                <ChoiceRow
                  key={computer.id}
                  label={computer.name}
                  line={
                    overridden
                      ? "Custom alert settings"
                      : computer.online
                        ? "Online · using default"
                        : "Offline · using default"
                  }
                  disabled={!allowed}
                  selected={activeHostId === computer.id}
                  onPress={() => setSelectedHostId(computer.id)}
                />
              );
            })}
            {hasHostOverride ? (
              <GroupRow
                label="Reset computer override"
                end={<Button label="Use default" onPress={() => clearHostOverride(activeHostId)} />}
              />
            ) : null}
          </RowGroup>
        </View>
      ) : null}
      <View>
        <SectionHeading title="Space messages" />
        <RowGroup>
          {spaceNoticeChoices.map(({ value, label }) => (
            <ChoiceRow
              key={value}
              label={label}
              line={spaceLines[value]}
              disabled={!allowed}
              selected={spaces === value}
              onPress={() => choose({ spaces: value })}
            />
          ))}
        </RowGroup>
      </View>
      <View>
        <SectionHeading title="Tasks" />
        <RowGroup>
          {taskNoticeChoices.map(({ value, label }) => (
            <ChoiceRow
              key={value}
              label={label}
              line={taskLines[value]}
              disabled={!allowed}
              selected={tasks === value}
              onPress={() => choose({ tasks: value })}
            />
          ))}
        </RowGroup>
      </View>
      <View>
        <SectionHeading title="Due dates" />
        <RowGroup note="Your open tasks that are due or late, once each morning.">
          {dueReminderChoices.map(({ value, label }) => (
            <ChoiceRow
              key={value}
              label={label}
              disabled={!allowed}
              selected={due === value}
              onPress={() => choose({ due: value })}
            />
          ))}
        </RowGroup>
      </View>
      {allowed && phone ? (
        <View>
          <SectionHeading title={`On this ${phoneWord}`} />
          <RowGroup note={`These are in ${phoneSettings}.`}>
            <GroupRow
              label="Sounds"
              value={phone.sound ? "On" : "Off"}
              onPress={() => void attempt(openNoticeSettings)}
            />
            <GroupRow
              label="Count on the app icon"
              value={phone.count ? "On" : "Off"}
              onPress={() => void attempt(openNoticeSettings)}
            />
          </RowGroup>
        </View>
      ) : null}
      <CallSoundRows />
      {muted.length ? (
        <View>
          <SectionHeading title="Muted" />
          <RowGroup>
            {muted.map(({ id, name, line, unmute }) => (
              <GroupRow
                key={id}
                label={name}
                line={line}
                icon={BellOff}
                end={<Button label="Unmute" accessibilityHint={name} onPress={unmute} />}
              />
            ))}
          </RowGroup>
        </View>
      ) : null}
    </SettingsPage>
  );
}
