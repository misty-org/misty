import { needsScriptApproval } from "@misty/work/bots/automation_state";
import type { BotPermissionMode, SignedBotRecord } from "@misty/work/bots/bot_card_types";
import { formatDollarsCents, formatWorkingTime, isBypassRisky } from "@misty/work/bots/bot_card_words";
import { formatDurationSeconds } from "@misty/work/bots/bot_job_words";
import { listOwnerBotMentions, mentionStates, type OwnerBotMention } from "@misty/work/bots/bots_api";
import { exchangeIsOpen } from "@misty/work/bots/delegations";
import { providerName } from "@misty/work/bots/provider_status";
import { Badge, Button, ChoiceGroup, ConfirmSheet, EmptyState, GroupRow, IconButton, Meter, Notice, PageHeader, PhoneBotCard, RowGroup, Spinner, Text } from "@misty/ui-native";
import { useFocusEffect } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ArrowLeftRight, CalendarClock, Globe, History, Pencil, ScrollText, Users } from "lucide-react-native";
import { useCallback, useState } from "react";
import { RefreshControl, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { authorOf } from "@/chats/Face";
import { useDoing } from "@/model/asked";
import { reasonOf } from "@/model/reason";
import { botJobsApi, useBot, useBots, useBotSync } from "@/model/bot_store";
import { messageLine, useChats, useMessage } from "@/model/chat_store";
import { useLoaded } from "@/model/loaded";
import { ownerServer } from "@/model/owner_server";
import { useTasks } from "@/model/task_store";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { phoneWord } from "@/shell/this_phone";
import { BotApprovalBlock } from "./BotApprovalBlock";
import { BotFace, useBotState } from "./BotRow";
import { bypassWarning, cardDisplay } from "./card_display";
import { CardHistorySheet } from "./CardHistorySheet";
import { JobActions, jobIsOpen, JobRow } from "./JobCard";
import { MentionSheet } from "./MentionSheet";
import { useDeviceName } from "./names";
import { Quiet, Section } from "./parts";

/** A Bot's own page: what it waits for, its jobs, its signed card, and the way to everything else about it. */
export function BotScreen({ route, navigation }: NativeStackScreenProps<Pages, "Bot">) {
  const { id } = route.params;
  useBotSync(id);
  const { bot } = useBot(id);
  return (
    <View className="flex-1 bg-charcoal-bg">
      {bot ? (
        <Opened bot={bot} navigation={navigation} />
      ) : (
        <>
          <PageHeader title="Bot" onBack={navigation.goBack} />
          <EmptyState title="This Bot was deleted" />
        </>
      )}
    </View>
  );
}

const modes: { value: BotPermissionMode; label: string }[] = [
  { value: "ask", label: "Ask" },
  { value: "approved_ahead", label: "Approved ahead" },
  { value: "bypass", label: "Bypass" },
];

function Opened({ bot, navigation }: { bot: SignedBotRecord; navigation: PagesNavigation }) {
  const { computer, questions, jobs, name: deviceLabel } = useBot(bot.id);
  const { bottom } = useSafeAreaInsets();
  const state = useBotState(bot);
  const nameOf = useDeviceName();
  const spaces = useChats((chats) => chats.spaces);
  const teams = useTasks((state) => state.teams);
  const unread = useBots((bots) => bots.problem);
  const allAutomations = useBots((bots) => bots.automations);
  const automations = allAutomations.filter((item) => item.bot_id === bot.id);
  const allExchanges = useBots((bots) => bots.exchanges);
  const openExchanges = allExchanges.filter((item) => (item.from_bot_id === bot.id || item.to_bot_id === bot.id) && exchangeIsOpen(item));
  const mentions = useMentions(bot.id);
  const usage = useLoaded(`${bot.id} ${jobs[0]?.updated_at}`, () => botJobsApi.getDailyUsage(bot.id));

  const [refreshing, setRefreshing] = useState(false);
  const [sheet, setSheet] = useState<"history" | "bypass">();
  const [allJobs, setAllJobs] = useState(false);
  const { doing, problem, setProblem, run } = useDoing();

  const refresh = () => {
    setRefreshing(true);
    usage.reload();
    void Promise.allSettled([useBots.getState().loadBotDetails(bot.id), mentions.load()]).finally(() => setRefreshing(false));
  };

  const signature = !bot.card_signature ? "unsigned" : bot.requires_reconfirm ? "needs_resign" : "signed";
  const setMode = (permission_mode: BotPermissionMode) => useBots.getState().changeCard(bot, { permission_mode });
  const part = (name: Pages["BotPart"]["part"]) => () => navigation.navigate("BotPart", { id: bot.id, part: name });

  const current = jobs.filter((job) => jobIsOpen(job) || job.state === "interrupted");
  const ended = jobs.filter((job) => !current.includes(job));
  const active = automations.filter((item) => item.enabled).length;
  const scripts = automations.filter(needsScriptApproval).length;
  const today = usage.answer?.[0];
  const workedSeconds = today?.working_seconds ?? 0;
  const { daily_minutes_limit: minutes, daily_usd_limit_cents: cap } = bot.card;

  return (
    <>
      <PageHeader
        title={bot.name}
        line={`${deviceLabel}, ${providerName(bot.provider)}`}
        leading={<BotFace bot={bot} state={state} />}
        onBack={navigation.goBack}
        actions={
          <View className="flex-row items-center gap-1">
            <IconButton label="Card history" icon={History} onPress={() => setSheet("history")} />
            <IconButton label="Edit Bot" icon={Pencil} onPress={() => navigation.navigate("BotEditor", { id: bot.id })} />
          </View>
        }
      />

      <ScrollView
        className="flex-1"
        contentContainerClassName="w-full max-w-3xl self-center gap-5 pt-3"
        contentContainerStyle={{ paddingBottom: bottom + 24 }}
        refreshControl={<RefreshControl refreshing={refreshing} onRefresh={refresh} />}
      >
        {problem ? <Notice tone="error" message={problem} action={{ label: "Dismiss", onPress: () => setProblem(undefined) }} className="mx-3" /> : null}
        {unread ? <Notice tone="error" message={unread} action={{ label: "Try again", onPress: refresh }} className="mx-3" /> : null}

        {questions.length ? (
          <Section title="Waiting for your approval" count={questions.length}>
            <View className="gap-3 px-3">
              {questions.map((question) => <BotApprovalBlock key={question.id} question={question} botName={bot.name} botSeed={bot.id} botVariant={bot.avatar || undefined} />)}
            </View>
          </Section>
        ) : null}

        {current.map((job) => (
          <View key={job.id} className="gap-2">
            <RowGroup><JobRow job={job} onPress={() => navigation.navigate("BotJob", { botId: bot.id, id: job.id })} /></RowGroup>
            <JobActions job={job} />
          </View>
        ))}

        <View className="px-3">
          <PhoneBotCard
            name={bot.name}
            botSeed={bot.id}
            botVariant={bot.avatar || undefined}
            {...cardDisplay(bot.card, teams)}
            defaultDevice={deviceLabel}
            usualSpace={spaces.find((item) => item.id === bot.usual_space_id)?.name ?? "None"}
            automationsSummary={automations.length ? `${active} active of ${automations.length}` : "None"}
            signature={{
              version: Math.max(1, bot.card_version),
              signerDevice: bot.signed_by_device_id ? nameOf(bot.signed_by_device_id) : "Unconfirmed",
              signedAt: bot.signed_at ? new Date(bot.signed_at).toLocaleDateString() : undefined,
              status: signature,
            }}
            busy={doing === "sign"}
            onEdit={() => navigation.navigate("BotEditor", { id: bot.id })}
            onConfirm={signature === "signed" ? undefined : () => void run("sign", () => useBots.getState().changeCard(bot))}
          />
        </View>

        <View className="gap-2 px-3">
          <ChoiceGroup
            label="Permission mode"
            value={bot.permission_mode}
            options={modes}
            onChange={(mode) => {
              if (doing || mode === bot.permission_mode) return;
              if (mode === "bypass") setSheet("bypass");
              else void run("mode", () => setMode(mode));
            }}
          />
          {isBypassRisky(bot.card) ? <Notice message={bypassWarning} /> : null}
        </View>

        <Section title="Today (UTC)">
          {usage.problem ? (
            <Notice tone="error" message={usage.problem} action={{ label: "Try again", onPress: usage.reload }} className="mx-3" />
          ) : (
            <View className="gap-3 px-4">
              <Meter label="Working time" value={minutes > 0 ? `${formatDurationSeconds(workedSeconds)} of ${formatWorkingTime(minutes)}` : formatDurationSeconds(workedSeconds)} share={minutes > 0 ? workedSeconds / (minutes * 60) : 0} />
              {cap > 0 ? <Meter label="Estimated cost" value={`${formatDollarsCents(today?.cost_cents) ?? "$0"} of ${formatDollarsCents(cap)}`} share={(today?.cost_cents ?? 0) / cap} /> : null}
            </View>
          )}
        </Section>

        <RowGroup>
          <GroupRow icon={Globe} label="Sites" value={bot.card.sites.length ? String(bot.card.sites.length) : bot.card.open_web_enabled ? "Open web" : "None"} onPress={part("sites")} />
          <GroupRow icon={CalendarClock} label="Automations" value={scripts ? "Approve script" : automations.length ? `${active} active` : "None"} onPress={part("automations")} />
          <GroupRow icon={ArrowLeftRight} label="Exchanges" value={openExchanges.length ? `${openExchanges.length} open` : undefined} onPress={part("exchanges")} />
          <GroupRow icon={Users} label="Bot groups" onPress={() => navigation.navigate("BotGroups")} />
          <GroupRow icon={ScrollText} label="Audit log" onPress={part("audit")} />
        </RowGroup>

        <Section title="Jobs" count={ended.length}>
          {ended.length ? (
            <>
              <RowGroup>{(allJobs ? ended : ended.slice(0, 5)).map((job) => <JobRow key={job.id} job={job} onPress={() => navigation.navigate("BotJob", { botId: bot.id, id: job.id })} />)}</RowGroup>
              {ended.length > 5 ? <Button variant="quiet" label={allJobs ? "Show fewer" : "Show all"} className="mx-3 self-start" onPress={() => setAllJobs(!allJobs)} /> : null}
            </>
          ) : (
            <Quiet>No finished jobs yet.</Quiet>
          )}
        </Section>

        <Section title="Mentions">
          {mentions.problem ? <Notice tone="error" message={mentions.problem} action={{ label: "Try again", onPress: () => void mentions.load() }} className="mx-3" /> : null}
          {mentions.items?.length ? (
            <RowGroup>{mentions.items.map((item) => <MentionRow key={item.id} mention={item} onPress={() => mentions.open(item)} />)}</RowGroup>
          ) : mentions.problem ? null : mentions.items ? (
            <Quiet>You haven’t mentioned it in a Space yet.</Quiet>
          ) : (
            <View className="items-center py-3"><Spinner label="Loading mentions" /></View>
          )}
        </Section>

        {!computer?.online && bot.default_device_id ? <Text size="caption" tone="muted" className="px-4">{`${deviceLabel} is asleep or offline. You can still pick another reachable computer in the chat.`}</Text> : null}
      </ScrollView>

      <CardHistorySheet bot={bot} open={sheet === "history"} onClose={() => setSheet(undefined)} />
      <ConfirmSheet
        open={sheet === "bypass"}
        onClose={() => setSheet(undefined)}
        title={`Let ${bot.name} work without asking?`}
        body={isBypassRisky({ ...bot.card, permission_mode: "bypass" }) ? bypassWarning : `In Bypass it doesn’t ask before it acts. Changing this is confirmed with this ${phoneWord}.`}
        confirm="Turn on Bypass"
        danger
        onConfirm={async () => {
          await setMode("bypass");
        }}
      />
      <MentionSheet bot={bot} mention={mentions.opened} onClose={() => mentions.open(undefined)} onChange={mentions.put} />
    </>
  );
}

function MentionRow({ mention, onPress }: { mention: OwnerBotMention; onPress: () => void }) {
  const { people, chats } = useChats();
  const message = useMessage(mention.space_id, mention.source_message_id);
  const author = message && authorOf(message, people).name;
  const chat = chats.find((item) => item.id === mention.conversation_id)?.name;
  const { label, tone } = mentionStates[mention.status];
  return (
    <GroupRow
      label={[author ?? "Someone", chat && `in #${chat}`].filter(Boolean).join(" ")}
      line={message ? messageLine(message) : message === null ? "The message was deleted." : "Opening the message"}
      lines={2}
      spoken={label}
      end={<Badge label={label} tone={tone} />}
      onPress={onPress}
    />
  );
}

function useMentions(botId: string) {
  const [items, setItems] = useState<OwnerBotMention[]>();
  const [problem, setProblem] = useState<string>();
  const [opened, open] = useState<OwnerBotMention>();
  const load = useCallback(async () => {
    setProblem(undefined);
    try {
      setItems((await listOwnerBotMentions(ownerServer, botId)).filter((item) => item.status !== "dismissed"));
    } catch (reason) {
      setProblem(reasonOf(reason));
    }
  }, [botId]);
  useFocusEffect(useCallback(() => void load(), [load]));
  const put = (mention: OwnerBotMention) =>
    setItems((now) =>
      now?.flatMap((item) =>
        item.id !== mention.id ? [item] : mention.status === "dismissed" ? [] : [mention],
      ),
    );
  return { items, problem, opened, open, load, put };
}
