import type { BotGroupMessageRecord, BotGroupRecord } from "@misty/agent-kit/bots/botExchangeTypes";
import { exchangeStates } from "@misty/agent-kit/bots/delegations";
import {
  ActionSheet,
  afterSheet,
  Badge,
  ConfirmSheet,
  EmptyState,
  Icon,
  IconButton,
  KeyboardPage,
  MessageText,
  Notice,
  PageHeader,
  PaneLoading,
  PropertyChip,
  SuggestionRows,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Archive, Ellipsis, Pencil, User } from "lucide-react-native";
import { useMemo, useState } from "react";
import { FlatList, View } from "react-native";
import { askedFor, withMention } from "@/features/spaces/chats/mention";
import { useDoing } from "@/state/asked";
import { useBots } from "@/state/botStore";
import { useLoaded } from "@/state/loaded";
import { useOnScreen } from "@/state/onScreen";
import { MessageBox } from "@/app/shell/MessageBox";
import type { Pages } from "@/app/shell/pages";
import { BotFace } from "./BotRow";
import { GroupSheet } from "./GroupSheet";
import { useBotName } from "./names";

/** The chat with a group of my own Bots. */
export function GroupScreen({ route, navigation }: NativeStackScreenProps<Pages, "BotGroup">) {
  const { id } = route.params;
  const group = useBots((state) => state.groups.find((item) => item.id === id));
  const { problem, loading, reload } = useLoaded(group ? "" : id, () =>
    useBots.getState().loadGroups(),
  );
  return (
    <View className="flex-1 bg-charcoal-bg">
      {group ? (
        <Opened group={group} onBack={navigation.goBack} />
      ) : (
        <>
          <PageHeader title="Bot group" onBack={navigation.goBack} />
          {problem ? (
            <Notice
              tone="error"
              message={problem}
              action={{ label: "Try again", onPress: reload }}
              className="mx-3"
            />
          ) : loading ? (
            <PaneLoading label="Opening the group" />
          ) : (
            <EmptyState title="This group was archived" />
          )}
        </>
      )}
    </View>
  );
}

const none: BotGroupMessageRecord[] = [];

type ListedBot = ReturnType<typeof useBots.getState>["bots"][number];

function GroupComposer({
  groupId,
  bots,
  picked,
  nameOfBot,
  onOpenTarget,
}: {
  groupId: string;
  bots: readonly ListedBot[];
  picked: string | undefined;
  nameOfBot: (id: string) => string;
  onOpenTarget: () => void;
}) {
  const [text, setText] = useState("");
  const { doing, problem, setProblem, run } = useDoing();
  // The longest name first, so "@Ada Two" isn't taken for Ada.
  const named = [...bots]
    .sort((a, b) => b.name.length - a.name.length)
    .find((bot) => text.toLowerCase().includes(`@${bot.name.toLowerCase()}`));
  const target = bots.find((bot) => bot.id === picked) ?? named;
  const part = askedFor(text);
  const suggested =
    part === undefined || picked
      ? []
      : bots.filter((bot) => bot.name.toLowerCase().includes(part.toLowerCase()));
  const send = () =>
    void run("send", async () => {
      const said = text.trim();
      if (!said) return;
      await useBots.getState().sendGroupMessage(groupId, said, target?.id);
      // What was typed while it went stays.
      setText((now) => (now.trim() === said ? "" : now));
    });
  return (
    <>
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "OK", onPress: () => setProblem(undefined) }}
          className="mx-3 mb-2"
        />
      ) : null}
      <SuggestionRows
        items={suggested.map((bot) => ({
          id: bot.id,
          mark: <BotFace bot={bot} size={22} />,
          label: bot.name,
        }))}
        onPick={(id) => setText(withMention(text, nameOfBot(id)))}
      />
      <MessageBox
        value={text}
        onChangeText={setText}
        prompt="Message the group"
        held={Boolean(doing)}
        onSend={send}
        items={
          <PropertyChip
            label="Goes to"
            value={picked && target ? target.name : named ? named.name : "Detect @Bot"}
            empty={!target}
            onPress={onOpenTarget}
          />
        }
      />
    </>
  );
}

function Opened({ group, onBack }: { group: BotGroupRecord; onBack: () => void }) {
  const messages = useBots((state) => state.groupMessages[group.id]) ?? none;
  const reversedMessages = useMemo(() => messages.toReversed(), [messages]);
  const all = useBots((state) => state.bots);
  const bots = useMemo(
    () => all.filter((bot) => group.bot_ids.includes(bot.id)),
    [all, group.bot_ids],
  );
  const nameOfBot = useBotName();
  // Left out, the Bot is the one the message names.
  const [picked, setPicked] = useState<string>();
  const [sheet, setSheet] = useState<"menu" | "edit" | "archive" | "target">();
  const close = () => setSheet(undefined);
  useOnScreen("bot_group", group.id);
  const {
    problem: missing,
    loading,
    reload,
  } = useLoaded(group.id, () => useBots.getState().loadGroupMessages(group.id));

  return (
    <>
      <PageHeader
        title={group.name}
        line={group.bot_ids.map(nameOfBot).join(", ")}
        onBack={onBack}
        actions={<IconButton label="More" icon={Ellipsis} onPress={() => setSheet("menu")} />}
      />
      <KeyboardPage
        foot={
          <GroupComposer
            groupId={group.id}
            bots={bots}
            picked={picked}
            nameOfBot={nameOfBot}
            onOpenTarget={() => setSheet("target")}
          />
        }
      >
        {missing ? (
          <Notice
            tone="error"
            message={missing}
            action={{ label: "Try again", onPress: reload }}
            className="mx-3 mb-2"
          />
        ) : null}
        {reversedMessages.length ? (
          <FlatList
            inverted
            className="flex-1"
            data={reversedMessages}
            keyExtractor={(message) => message.id}
            keyboardShouldPersistTaps="handled"
            contentContainerClassName="gap-4 px-4 py-3"
            renderItem={({ item }) => <GroupMessage message={item} />}
          />
        ) : loading ? (
          <PaneLoading label="Opening the messages" />
        ) : missing ? (
          <View className="flex-1" />
        ) : (
          <EmptyState
            title="No messages yet"
            line="Mention @Bot to direct a message to one Bot in this group."
          />
        )}
      </KeyboardPage>
      <ActionSheet
        open={sheet === "target"}
        onClose={close}
        label="Goes to"
        rows={[
          {
            label: "Detect @Bot from message",
            selected: !picked,
            onPress: () => setPicked(undefined),
          },
          ...bots.map((bot) => ({
            label: bot.name,
            face: <BotFace bot={bot} size={22} />,
            selected: bot.id === picked,
            onPress: () => setPicked(bot.id),
          })),
        ]}
      />
      <ActionSheet
        open={sheet === "menu"}
        onClose={close}
        label={group.name}
        rows={[
          { label: "Edit group", icon: Pencil, onPress: () => afterSheet(() => setSheet("edit")) },
          {
            label: "Archive group",
            icon: Archive,
            danger: true,
            onPress: () => afterSheet(() => setSheet("archive")),
          },
        ]}
      />
      <GroupSheet group={group} open={sheet === "edit"} onClose={close} />
      <ConfirmSheet
        open={sheet === "archive"}
        onClose={close}
        title={`Archive “${group.name}”?`}
        body="The group leaves your list. Its Bots stay as they are."
        confirm="Archive"
        danger
        onConfirm={async () => {
          await useBots.getState().archiveGroup(group);
          onBack();
        }}
      />
    </>
  );
}

function GroupMessage({ message }: { message: BotGroupMessageRecord }) {
  const nameOfBot = useBotName();
  const bot = useBots((state) => state.bots.find((item) => item.id === message.sender_bot_id));
  const exchange = useBots((state) =>
    message.exchange_id
      ? state.exchanges.find((item) => item.id === message.exchange_id)
      : undefined,
  );
  const mine = message.sender_kind === "owner";
  return (
    <View className="flex-row gap-3">
      <View className="w-7 items-center pt-0.5">
        {mine ? <Icon icon={User} color="cream-muted" /> : bot ? <BotFace bot={bot} /> : null}
      </View>
      <View className="min-w-0 flex-1 gap-1">
        <View className="flex-row flex-wrap items-center gap-x-2 gap-y-1">
          <Text weight="semibold" tone="bright">
            {mine ? "You" : nameOfBot(message.sender_bot_id)}
          </Text>
          {message.target_bot_id ? (
            <Text size="meta" tone="muted">{`to ${nameOfBot(message.target_bot_id)}`}</Text>
          ) : null}
          <Text size="caption" tone="muted" className="tabular-nums">
            {new Date(message.created_at).toLocaleTimeString([], {
              hour: "2-digit",
              minute: "2-digit",
            })}
          </Text>
        </View>
        <MessageText text={message.body} />
        {message.taint_private || message.taint_outside || exchange ? (
          <View className="flex-row flex-wrap gap-1.5">
            {exchange ? (
              <Badge
                label={exchangeStates[exchange.state].label}
                tone={exchangeStates[exchange.state].tone}
              />
            ) : null}
            {message.taint_private ? <Badge label="Private" tone="amber" /> : null}
            {message.taint_outside ? <Badge label="From outside" tone="amber" /> : null}
          </View>
        ) : null}
      </View>
    </View>
  );
}
