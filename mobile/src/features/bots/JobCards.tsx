import { recordedFactsOf } from "@misty/agent-kit/bots/botChange";
import type { SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import { factsWith, type BotFactData, type BotJobRecord } from "@misty/agent-kit/bots/botJobTypes";
import { firstBotCard } from "@misty/agent-kit/bots/botSetup";
import { whenText } from "@misty/agent-kit/bots/scheduleTimes";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import {
  AgentLogo,
  ActionSheet,
  Badge,
  BotIcon,
  Button,
  GroupRow,
  Notice,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import { Bot, CalendarClock, ClipboardCheck } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useBots } from "@/state/botStore";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import { useStore } from "@/state/store";
import { say } from "@/features/settings/notices/passing";
import type { PagesNavigation } from "@/app/shell/pages";
import { availableAgentsOnComputer, changeAgentFollowUp } from "./agentChoice";
import { ChangeCard } from "./ChangeCard";
import { Left } from "./parts";

type Props = { bot: SignedBotRecord; navigation: PagesNavigation };

const timeText = (at: string) =>
  new Date(at).toLocaleString(undefined, {
    weekday: "short",
    hour: "numeric",
    minute: "2-digit",
    day: "numeric",
    month: "short",
  });

/** Everything one job left for the person, right under the turn that did it. Misty recorded all of it itself. */
export function JobCards({ bot, job, navigation }: Props & { job: BotJobRecord }) {
  const facts = recordedFactsOf(job);
  const agents = factsWith(facts, "agent").map(({ data }) => data);
  // A schedule that was changed again in the same job is shown once, as it ended up.
  const schedules = [
    ...new Map(factsWith(facts, "schedule").map(({ data }) => [data.automation_id, data])).values(),
  ];
  const proposals = factsWith(facts, "bot_proposal").map(({ data }) => data);
  const changes = factsWith(facts, "bot_changed").map(({ data }) => data);
  const { report } = job;
  if (!report && !agents.length && !schedules.length && !proposals.length && !changes.length)
    return null;
  const waits = (report?.needs_you.length ?? 0) + (report?.suggested_replies?.length ?? 0);
  return (
    // The cards reach as far as the message box does.
    <View className="-mx-4 gap-3">
      {agents.length ? (
        <StartedAgents bot={bot} job={job} agents={agents} navigation={navigation} />
      ) : null}
      {report?.change ? (
        <ChangeCard job={job} change={report.change} navigation={navigation} />
      ) : null}
      {schedules.map((schedule) => (
        <ScheduleCard
          key={schedule.automation_id}
          computerId={bot.default_device_id ?? undefined}
          schedule={schedule}
          navigation={navigation}
        />
      ))}
      {proposals.map((proposal) => (
        <ProposedBot key={proposal.name} bot={bot} proposal={proposal} navigation={navigation} />
      ))}
      {changes.map((change) => (
        <ChangedItself key={change.card_version} change={change} />
      ))}
      {report ? (
        <RowGroup>
          <GroupRow
            icon={ClipboardCheck}
            label="Report"
            value={waits ? "Needs you" : undefined}
            onPress={() => navigation.navigate("BotJob", { botId: bot.id, id: job.id })}
          />
        </RowGroup>
      ) : null}
    </View>
  );
}

/** Agents a Bot job started, with an inline picker to ask the Bot to use another available agent. */
function StartedAgents({
  bot,
  job,
  agents,
  navigation,
}: Props & { job: BotJobRecord; agents: BotFactData["agent"][] }) {
  const deviceId = job.device_id || bot.default_device_id || "";
  const device = useDeviceTrust((state) =>
    state.devices.find((item) => item.device_id === deviceId),
  );
  const computerOnline = useStore((state) =>
    Boolean(state.computers.find((item) => item.id === deviceId)?.online),
  );
  const { doing, problem, run } = useDoing();
  const [changing, setChanging] = useState<BotFactData["agent"]>();
  const sheetOptions = changing ? availableAgentsOnComputer(device, changing.engine_id) : [];

  const switchTo = (target: BotFactData["agent"], nextEngineId: string) =>
    void run(target.run_id, async () => {
      const conversationId = job.session_id || bot.thread_id;
      const text = changeAgentFollowUp(nextEngineId, {
        title: target.title,
        previousEngineId: target.engine_id,
      });
      await useBots.getState().tell(conversationId, { text });
      say({
        id: `agent-choice:${target.run_id}`,
        message: `Asked ${bot.name} to use ${engineName(nextEngineId)}`,
      });
    });

  return (
    <View className="gap-1">
      <SectionHeading title="Agents it started" />
      {problem ? <Notice tone="error" message={problem} className="mx-3 mb-1" /> : null}
      <RowGroup>
        {agents.map((agent) => {
          const options = availableAgentsOnComputer(device, agent.engine_id);
          return (
            <GroupRow
              key={agent.run_id}
              face={<AgentLogo agent={agent.engine_id} />}
              label={agent.title}
              line={[engineName(agent.engine_id), agent.project, agent.reason]
                .filter(Boolean)
                .join(" · ")}
              lines={2}
              end={
                options.length > 1 ? (
                  <Button
                    size="sm"
                    variant="quiet"
                    label="Change agent"
                    busy={doing === agent.run_id}
                    disabled={Boolean(doing) || !computerOnline}
                    onPress={() => setChanging(agent)}
                  />
                ) : undefined
              }
              onPress={() => navigation.navigate("Conversation", { id: agent.session_id })}
            />
          );
        })}
      </RowGroup>
      <ActionSheet
        open={Boolean(changing)}
        onClose={() => setChanging(undefined)}
        title="Change agent"
        rows={sheetOptions.map((option) => ({
          label: option.name,
          face: <AgentLogo agent={option.id} />,
          selected: option.id === changing?.engine_id,
          onPress: () => {
            if (changing && option.id !== changing.engine_id) switchTo(changing, option.id);
          },
        }))}
      />
    </View>
  );
}

function ScheduleCard({
  computerId,
  schedule,
  navigation,
}: {
  computerId?: string;
  schedule: BotFactData["schedule"];
  navigation: PagesNavigation;
}) {
  const when = whenText(schedule.cron_expr);
  const line = !schedule.enabled
    ? `${when}, paused`
    : schedule.next_run_at
      ? `${when}, next ${timeText(schedule.next_run_at)}`
      : when;
  return (
    <Left
      icon={CalendarClock}
      title={schedule.name}
      line={line}
      actions={
        computerId ? (
          <Button
            label="Open"
            onPress={() =>
              navigation.navigate("Trigger", { computerId, workflowId: schedule.automation_id })
            }
          />
        ) : undefined
      }
    />
  );
}

/** A new Bot this one suggests. Nothing is made until the person says so. */
function ProposedBot({
  bot,
  proposal,
  navigation,
}: Props & { proposal: BotFactData["bot_proposal"] }) {
  const made = useBots((state) =>
    state.bots.find((item) => item.name.toLowerCase() === proposal.name.toLowerCase()),
  );
  const { doing, problem, run } = useDoing();
  const create = () =>
    void run("create", async () => {
      const card = firstBotCard(
        {
          job: proposal.job,
          manner: bot.card.manner ?? "",
          device_id: bot.default_device_id ?? "",
        },
        bot.provider,
      );
      const { thread_id } = await useBots.getState().createBot({ name: proposal.name, card });
      navigation.navigate("Conversation", { id: thread_id });
    });
  return (
    <Left
      face={
        <BotIcon
          seed={made?.id ?? proposal.name}
          variant={made?.avatar || undefined}
          size={31.5}
          state="idle"
        />
      }
      title={proposal.name}
      line={[proposal.job, proposal.why].filter(Boolean).join(" ")}
      actions={
        made ? (
          <Button
            label="Open"
            onPress={() => navigation.navigate("Conversation", { id: made.thread_id })}
          />
        ) : (
          <Button variant="primary" label="Create" busy={Boolean(doing)} onPress={create} />
        )
      }
    >
      {problem ? <Notice tone="error" message={problem} /> : null}
    </Left>
  );
}

const fieldNames = { name: "name", job: "job", manner: "way of talking" } as const;

/** What a Bot changed about itself because the person asked, with the way back. */
function ChangedItself({ change }: { change: BotFactData["bot_changed"] }) {
  const bot = useBots((state) => state.bots.find((item) => item.id === change.bot_id));
  const { doing, problem, run } = useDoing();
  const now = { name: bot?.name, job: bot?.card.job, manner: bot?.card.manner ?? "" };
  const undone = Boolean(bot) && change.changed.every(({ field, from }) => now[field] === from);
  const undo = () =>
    void run("undo", async () => {
      if (!bot) return;
      const { name, ...card } = Object.fromEntries(
        change.changed.map(({ field, from }) => [field, from]),
      ) as Partial<Record<keyof typeof fieldNames, string>>;
      await useBots.getState().changeBot(bot, { ...(name ? { name } : {}), card });
    });
  return (
    <Left
      icon={Bot}
      title={
        change.changed.length === 1
          ? `Changed its ${fieldNames[change.changed[0]!.field]}`
          : "Changed itself"
      }
      end={undone ? <Badge label="Undone" /> : undefined}
      actions={
        undone || !bot ? undefined : <Button label="Undo" busy={Boolean(doing)} onPress={undo} />
      }
    >
      {change.changed.map(({ field, to }) => (
        <Text key={field} size="meta">
          {change.changed.length === 1 ? `“${to}”` : `Its ${fieldNames[field]}: “${to}”`}
        </Text>
      ))}
      {problem ? <Notice tone="error" message={problem} /> : null}
    </Left>
  );
}
