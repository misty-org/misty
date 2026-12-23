import type { BotRecord } from "@misty/work/bots/bot_identity";
import type { BotScheduleRecord } from "@misty/work/bots/bot_records";
import { listOwnerBotMentions, mentionStates, type OwnerBotMention } from "@misty/work/bots/bots_api";
import { delegationStates } from "@misty/work/bots/delegations";
import { providerName, providerProblem, providerState } from "@misty/work/bots/provider_status";
import { whenText } from "@misty/work/bots/schedule_times";
import { ActionSheet, Badge, ConfirmSheet, EmptyState, GroupRow, IconButton, Notice, PageHeader, RowGroup, SectionHeading, Spinner, Text } from "@misty/ui-native";
import { useFocusEffect } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Bot, CalendarClock, Folder, Monitor, Pause, Pencil, Play, Plus, ScrollText, Trash2 } from "lucide-react-native";
import { useCallback, useState, type ReactNode } from "react";
import { RefreshControl, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { reasonOf, useDoing } from "@/model/asked";
import { useBot, useBots, useBotSync } from "@/model/bot_store";
import { useChats } from "@/model/chat_store";
import { server } from "@/model/server";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { BotFace, useBotState } from "./BotRow";
import { HandOffSheet } from "./HandOffSheet";
import { MentionSheet } from "./MentionSheet";
import { ScheduleSheet } from "./ScheduleSheet";

/** How a Bot is set up, what it handed to workspaces, when it starts on its own, and who asked for it in a Space. */
export function BotScreen({ route, navigation }: NativeStackScreenProps<Pages, "Bot">) {
  const { id } = route.params;
  useBotSync(id);
  const { bot, name } = useBot(id);
  return (
    <View className="flex-1 bg-charcoal-bg">
      {bot ? (
        <Opened bot={bot} name={name} navigation={navigation} />
      ) : (
        <>
          <PageHeader title="Bot" onBack={navigation.goBack} />
          <EmptyState title="This Bot was deleted" />
        </>
      )}
    </View>
  );
}

const newestFirst = <T extends { createdAt: number }>(items: T[]) => items.sort((a, b) => b.createdAt - a.createdAt);

function Opened({ bot, name, navigation }: { bot: BotRecord; name: string; navigation: PagesNavigation }) {
  const { computer, agent, read } = useBot(bot.botId);
  const { bottom } = useSafeAreaInsets();
  const state = useBotState(bot);
  const handedById = useBots((store) => store.handed);
  const schedulesById = useBots((store) => store.schedules);
  const handed = newestFirst(Object.values(handedById).filter((item) => item.botId === bot.botId));
  const schedules = newestFirst(Object.values(schedulesById).filter((item) => item.botId === bot.botId));
  const mentions = useMentions(bot.botId);
  const [sheet, setSheet] = useState<"hand off" | "schedule">();
  const [refreshing, setRefreshing] = useState(false);
  const { problem, setProblem, run } = useDoing();
  const online = Boolean(computer?.online);
  const blocked = online ? providerProblem(agent, bot.provider, name) : null;
  const edit = () => navigation.navigate("BotEditor", { id: bot.botId });
  const { sync, probe } = useBots.getState();
  const again = () => run("check", () => probe(bot.deviceId, true));
  const refresh = () => {
    setRefreshing(true);
    void Promise.allSettled([online ? sync(bot) : undefined, online ? again() : undefined, mentions.load()]).finally(() => setRefreshing(false));
  };
  // What only the Bot's computer knows is empty until it was read once.
  const unread = !read?.at && (online ? (read?.loading ? <Spinner label="Loading" /> : undefined) : <Quiet>{`${name} hasn’t shared this yet. It will when it’s awake.`}</Quiet>);

  return (
    <>
      <PageHeader
        title={bot.name}
        line={`${name} · ${providerName(bot.provider)}`}
        leading={<BotFace bot={bot} state={state} />}
        onBack={navigation.goBack}
        actions={<IconButton label="Edit Bot" icon={Pencil} onPress={edit} />}
      />
      <ScrollView
        className="flex-1"
        contentContainerClassName="gap-4 pt-3"
        contentContainerStyle={{ paddingBottom: bottom + 18 }}
        refreshControl={<RefreshControl refreshing={refreshing} onRefresh={refresh} />}
      >
        {online ? null : <Notice message={`${name} is asleep or offline. This is what it said last. What you send waits for it.`} className="mx-3" />}
        {blocked ? <Notice tone="error" message={blocked} action={{ label: "Check again", onPress: () => void again() }} className="mx-3" /> : null}
        {online && read?.problem ? <Notice tone="error" message={read.problem} action={{ label: "Try again", onPress: () => void sync(bot) }} className="mx-3" /> : null}
        {problem ? <Notice tone="error" message={problem} action={{ label: "Dismiss", onPress: () => setProblem(undefined) }} className="mx-3" /> : null}
        <RowGroup>
          <GroupRow icon={Monitor} label="Computer" value={online ? name : `${name}, offline`} />
          <GroupRow icon={Bot} label="Agent" line={bot.model || undefined} value={[providerName(bot.provider), online && agent && providerState(agent).label].filter(Boolean).join(", ")} />
          <GroupRow icon={Folder} label="Folder" value={bot.locationOverride || "The computer’s own"} />
          <GroupRow icon={ScrollText} label="Instructions" line={bot.instructions || "None"} />
        </RowGroup>
        <Section title="Handed off" add={{ label: "Hand off work", onPress: () => setSheet("hand off") }}>
          {handed.length ? (
            <RowGroup>
              {handed.map((item) => {
                const { label, tone } = delegationStates[item.status];
                return (
                  <GroupRow
                    key={item.delegationId}
                    label={item.prompt}
                    line={`${item.targetWorkspaceName} on ${item.targetDeviceName}`}
                    lines={2}
                    spoken={item.needsReview ? "Check it" : label}
                    end={<Badge label={item.needsReview ? "Check it" : label} tone={item.needsReview ? "amber" : tone} className="self-center" />}
                    onPress={() => navigation.navigate("HandedOff", { id: item.delegationId })}
                  />
                );
              })}
            </RowGroup>
          ) : (
            unread || <Quiet>Nothing yet. A Bot can have an agent in one of your workspaces do part of its work.</Quiet>
          )}
        </Section>
        <Schedules bot={bot} schedules={schedules} online={online} working={state === "working"} name={name} empty={unread} run={run} />
        <Section title="Mentions">
          {mentions.problem ? <Notice tone="error" message={mentions.problem} action={{ label: "Try again", onPress: () => void mentions.load() }} className="mx-3" /> : null}
          {mentions.items?.length ? (
            <RowGroup>
              {mentions.items.map((item) => <MentionRow key={item.id} mention={item} onPress={() => mentions.open(item)} />)}
            </RowGroup>
          ) : mentions.problem ? null : mentions.items ? (
            <Quiet>Nobody has asked for it in a Space yet.</Quiet>
          ) : (
            <Spinner label="Loading mentions" />
          )}
        </Section>
      </ScrollView>
      <HandOffSheet bot={bot} open={sheet === "hand off"} onClose={() => setSheet(undefined)} onHanded={(id) => navigation.navigate("HandedOff", { id })} />
      <MentionSheet bot={bot} mention={mentions.opened} onClose={() => mentions.open(undefined)} onChange={mentions.put} />
    </>
  );
}

const Quiet = ({ children }: { children: ReactNode }) => <Text size="meta" tone="muted" className="px-4">{children}</Text>;

const Section = ({ title, add, children }: { title: string; add?: { label: string; disabled?: boolean; onPress: () => void }; children: ReactNode }) => (
  <View className="gap-1">
    <SectionHeading title={title} end={add ? <IconButton icon={Plus} {...add} /> : undefined} />
    {children}
  </View>
);

function Schedules({ bot, schedules, online, working, name, empty, run }: { bot: BotRecord; schedules: BotScheduleRecord[]; online: boolean; working: boolean; name: string; empty: ReactNode; run: ReturnType<typeof useDoing>["run"] }) {
  const [held, setHeld] = useState<BotScheduleRecord>();
  const [step, setStep] = useState<"menu" | "edit" | "delete">();
  const { setScheduleOn, removeSchedule, runSchedule } = useBots.getState();
  const close = () => setStep(undefined);
  return (
    <Section title="Schedules" add={{ label: "Add a schedule", disabled: !online, onPress: () => { setHeld(undefined); setStep("edit"); } }}>
      {schedules.length ? (
        <RowGroup note={online ? undefined : `Schedules can be changed when ${name} is awake.`}>
          {schedules.map((item) => (
            <GroupRow
              key={item.id}
              icon={CalendarClock}
              label={item.name}
              line={[whenText(item.cron), item.lastOutcome === "failed" ? `Last run failed: ${item.lastError ?? "no reason given"}` : undefined].filter(Boolean).join("\n")}
              value={item.enabled ? undefined : "Paused"}
              acts
              onPress={online ? () => { setHeld(item); setStep("menu"); } : undefined}
            />
          ))}
        </RowGroup>
      ) : (
        empty || <Quiet>None yet. A schedule starts the Bot on its own, while its computer is awake.</Quiet>
      )}
      <ActionSheet
        open={step === "menu"}
        onClose={close}
        label={held?.name ?? "Schedule"}
        rows={
          held
            ? [
                ...(working ? [] : [{ label: "Run now", icon: Play, onPress: () => void run("run", () => runSchedule(held)) }]),
                { label: "Edit", icon: Pencil, onPress: () => setStep("edit") },
                { label: held.enabled ? "Pause" : "Turn on", icon: held.enabled ? Pause : CalendarClock, onPress: () => void run("pause", () => setScheduleOn(held, !held.enabled)) },
                { label: "Delete", icon: Trash2, danger: true, onPress: () => setStep("delete") },
              ]
            : []
        }
      />
      <ScheduleSheet bot={bot} schedule={held} open={step === "edit"} onClose={close} />
      <ConfirmSheet
        open={step === "delete"}
        onClose={close}
        title={`Delete “${held?.name ?? ""}”?`}
        body="The Bot stops starting at this time. What it did before stays in its thread."
        confirm="Delete"
        danger
        onConfirm={() => held && removeSchedule(held)}
      />
    </Section>
  );
}

function MentionRow({ mention, onPress }: { mention: OwnerBotMention; onPress: () => void }) {
  const { messages, people, chats } = useChats();
  const message = messages.find((item) => item.id === mention.source_message_id);
  const author = people.find((item) => item.id === message?.authorId)?.name;
  const chat = chats.find((item) => item.id === mention.conversation_id)?.name;
  const { label, tone } = mentionStates[mention.status];
  return (
    <GroupRow
      label={[author ?? "Someone", chat && `in #${chat}`].filter(Boolean).join(" ")}
      line={message?.text.replace(/[`*]/g, "").replace(/\s+/g, " ") ?? "The message was deleted."}
      lines={2}
      spoken={label}
      end={<Badge label={label} tone={tone} className="self-center" />}
      onPress={onPress}
    />
  );
}

/** Who asked for the Bot in a Space. They come from the server, so its computer can sleep. */
function useMentions(botId: string) {
  const [items, setItems] = useState<OwnerBotMention[]>();
  const [problem, setProblem] = useState<string>();
  const [opened, open] = useState<OwnerBotMention>();
  const load = useCallback(async () => {
    setProblem(undefined);
    try {
      setItems((await listOwnerBotMentions(server, botId)).filter((item) => item.status !== "dismissed"));
    } catch (reason) {
      setProblem(reasonOf(reason));
    }
  }, [botId]);
  useFocusEffect(useCallback(() => void load(), [load]));
  const put = (mention: OwnerBotMention) =>
    setItems((now) => now?.flatMap((item) => (item.id !== mention.id ? [item] : mention.status === "dismissed" ? [] : [mention])));
  return { items, problem, opened, open, load, put };
}
