import { useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  AgentLogo,
  Badge,
  BotIcon,
  Button,
  ListRow,
  OptionSelect,
  RowGroupSection,
  Surface,
  Text,
  notify,
} from "@misty/ui";
import { recordedFactsOf } from "@misty/work/bots/bot_change";
import { factsWith, type BotFactData, type BotJobRecord } from "@misty/work/bots/bot_job_types";
import { firstBotCard } from "@misty/work/bots/bot_setup";
import { whenText } from "@misty/work/bots/schedule_times";
import { trustedDevice } from "@misty/work/devices/device_rows";
import { useHostsStore } from "@/features/account/remote_devices";
import { AgentAvatar } from "@/features/agents";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import { useBotsStore, type StoredBotRecord } from "@/features/sessions";
import type { AgentProfile } from "@/shared/schemas";
import { errorText } from "@/shared/lib/format";
import { askHost } from "@/desktop/shell/DesktopLayout/workflows/workflow_host";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflow_lists";
import { showAgentChat } from "./agent_chat";
import { changeBot, createBot } from "./bot_cards";
import { botsPath } from "./bot_chats";
import { BotChangeCard } from "./BotChangeCard";
import { BotJobReportCard } from "./BotJobReportCard";
import { installedAgentsOn } from "./use_computers";

const timeText = (at: string) =>
  new Date(at).toLocaleString(undefined, {
    weekday: "short",
    hour: "numeric",
    minute: "2-digit",
    day: "numeric",
    month: "short",
  });

/** The chats of the agents a job started. They are ordinary chats in Work. */
function StartedAgents({
  bot,
  agents,
  availableAgents,
  onSwitchAgent,
}: {
  bot: StoredBotRecord;
  agents: BotFactData["agent"][];
  availableAgents?: readonly string[];
  onSwitchAgent?(agent: BotFactData["agent"], engineId: string): Promise<void> | void;
}) {
  const navigate = useNavigate();
  const devices = useHostsStore((state) => state.devices);
  const [chosen, setChosen] = useState<Record<string, string>>({});
  const hostRow = devices.find((device) => device.id === bot.defaultDeviceId);
  const installed =
    availableAgents && availableAgents.length > 0
      ? availableAgents
      : installedAgentsOn(hostRow ? trustedDevice(hostRow) : undefined);

  return (
    <RowGroupSection title="Agents it started">
      {agents.map((agent) => {
        const currentEngine = chosen[agent.run_id] ?? agent.engine_id;
        const options = [...new Set([currentEngine, ...installed].filter(Boolean))].map((id) => ({
          value: id,
          icon: <AgentLogo agent={id} />,
          label: engineDisplayName(id),
        }));
        const pick = (nextEngine: string) => {
          if (nextEngine === currentEngine) return;
          setChosen((now) => ({ ...now, [agent.run_id]: nextEngine }));
          if (onSwitchAgent) {
            void Promise.resolve(onSwitchAgent(agent, nextEngine)).catch((error: unknown) =>
              notify({ tone: "error", message: errorText(error) }),
            );
          } else {
            void navigate(
              showAgentChat({
                workspaceId: agent.workspace_id,
                sessionId: agent.session_id,
                title: agent.title,
                engine: nextEngine,
              }),
            );
          }
        };
        return (
          <div key={agent.run_id} className="flex min-w-0 items-center gap-2 pr-2">
            <div className="min-w-0 flex-1">
              <ListRow
                leading={
                  <AgentAvatar
                    face
                    agent={
                      {
                        id: agent.run_id,
                        name: agent.title,
                        engine: currentEngine,
                      } as AgentProfile
                    }
                  />
                }
                label={agent.title}
                description={[agent.project, agent.reason].filter(Boolean).join(", ")}
                onOpen={() =>
                  void navigate(
                    showAgentChat({
                      workspaceId: agent.workspace_id,
                      sessionId: agent.session_id,
                      title: agent.title,
                      engine: currentEngine,
                    }),
                  )
                }
              />
            </div>
            {options.length > 1 ? (
              <div className="shrink-0">
                <OptionSelect
                  aria-label={`Agent for ${agent.title}`}
                  value={currentEngine}
                  options={options}
                  onValueChange={pick}
                />
              </div>
            ) : null}
          </div>
        );
      })}
    </RowGroupSection>
  );
}

function ScheduleCards({
  schedules,
  onEdit,
}: {
  bot: StoredBotRecord;
  schedules: BotFactData["schedule"][];
  onEdit(automationId: string): void;
}) {
  const { items: overview, reload } = useList("overview");
  const workflows = overview?.workflows;
  const newest = new Map(schedules.map((schedule) => [schedule.automation_id, schedule]));
  const toggle = async (id: string, paused: boolean) => {
    try {
      await askHost("pause", { id, paused });
      reload();
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    }
  };
  const remove = async (id: string) => {
    try {
      await askHost("delete", { id });
      reload();
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    }
  };
  return [...newest.values()].map((schedule) => {
    const saved = workflows?.find((item) => item.id === schedule.automation_id);
    const active = saved ? saved.live !== null && !saved.paused : schedule.enabled;
    const next = saved?.nextRunAt ? new Date(saved.nextRunAt).toISOString() : schedule.next_run_at;
    return (
      <Surface
        key={schedule.automation_id}
        tone="card"
        edge="hairline"
        radius="xl"
        data-testid={`bot-schedule-${schedule.automation_id}`}
        className="flex items-center justify-between gap-3 p-4"
      >
        <div className="flex min-w-0 items-center gap-2">
          <div className="flex min-w-0 flex-col">
            <Text size="control" weight="semibold" tone="bright">
              {saved?.name ?? schedule.name}
            </Text>
            <Text size="meta" tone="muted">
              {workflows && !saved
                ? "Removed"
                : saved && !active
                  ? `${whenText(schedule.cron_expr)}, paused`
                  : `${whenText(schedule.cron_expr)}${next ? `, next ${timeText(next)}` : ""}`}
            </Text>
          </div>
        </div>
        {saved ? (
          <div className="flex shrink-0 items-center gap-2">
            {schedule.created ? (
              <Button size="sm" variant="quiet" onClick={() => void remove(saved.id)}>
                Undo
              </Button>
            ) : null}
            <Button size="sm" onClick={() => void toggle(saved.id, active)}>
              {active ? "Pause" : "Resume"}
            </Button>
            <Button size="sm" onClick={() => onEdit(schedule.automation_id)}>
              Edit
            </Button>
          </div>
        ) : null}
      </Surface>
    );
  });
}

/** A new Bot this one suggests. Nothing is made until the owner says so. */
function ProposedBot({
  bot,
  proposal,
}: {
  bot: StoredBotRecord;
  proposal: BotFactData["bot_proposal"];
}) {
  const navigate = useNavigate();
  const made = useBotsStore((state) =>
    Object.values(state.botsById).find(
      (item) => !item.archived && item.name.toLowerCase() === proposal.name.toLowerCase(),
    ),
  );
  const [busy, setBusy] = useState(false);
  const create = async () => {
    setBusy(true);
    try {
      const created = await createBot({
        account: bot.account,
        name: proposal.name,
        card: firstBotCard(
          {
            job: proposal.job,
            manner: bot.card.manner ?? "",
            device_id: bot.defaultDeviceId ?? "",
          },
          bot.provider,
        ),
      });
      void navigate(botsPath({ bot: created.botId }));
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="xl"
      className="flex items-center justify-between gap-3 p-4"
    >
      <div className="flex min-w-0 items-center gap-3">
        <BotIcon state="idle" seed={made?.botId ?? proposal.name} className="size-8 shrink-0" />
        <div className="flex min-w-0 flex-col">
          <Text size="control" weight="semibold" tone="bright">
            {proposal.name}
          </Text>
          <Text size="meta" tone="muted" wrap>
            {proposal.why ? `${proposal.job} ${proposal.why}` : proposal.job}
          </Text>
        </div>
      </div>
      {made ? (
        <Button size="sm" onClick={() => void navigate(botsPath({ bot: made.botId }))}>
          Open
        </Button>
      ) : (
        <Button size="sm" variant="primary" disabled={busy} onClick={() => void create()}>
          Create
        </Button>
      )}
    </Surface>
  );
}

const fieldNames = { name: "name", job: "job", manner: "way of talking" } as const;

/** What a Bot changed about itself because the owner asked, with the way back. */
function ChangedItself({ change }: { change: BotFactData["bot_changed"] }) {
  const bot = useBotsStore((state) => state.botsById[change.bot_id]);
  const [busy, setBusy] = useState(false);
  const now = (field: keyof typeof fieldNames) =>
    field === "name" ? bot?.name : field === "job" ? bot?.card.job : (bot?.card.manner ?? "");
  const undone = Boolean(bot) && change.changed.every(({ field, from }) => now(field) === from);
  const undo = async () => {
    const from = (field: string) => change.changed.find((item) => item.field === field)?.from;
    setBusy(true);
    try {
      await changeBot(change.bot_id, {
        ...(from("name") ? { name: from("name") } : {}),
        card: {
          ...(from("job") === undefined ? {} : { job: from("job") }),
          ...(from("manner") === undefined ? {} : { manner: from("manner") }),
        },
      });
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="xl"
      className="flex items-start justify-between gap-3 p-4"
    >
      <div className="flex min-w-0 items-start gap-2">
        <div className="flex min-w-0 flex-col gap-0.5">
          {change.changed.map(({ field, to }) => (
            <Text key={field} size="meta" wrap>
              {`Changed its ${fieldNames[field]} to “${to}”`}
            </Text>
          ))}
        </div>
      </div>
      {undone ? (
        <Badge variant="outline">Undone</Badge>
      ) : (
        <Button size="sm" disabled={busy || !bot} onClick={() => void undo()}>
          Undo
        </Button>
      )}
    </Surface>
  );
}

/** Everything one job left for its owner, right under the turn that did it. */
export function BotJobCards({
  bot,
  job,
  answered,
  availableAgents,
  onEditSchedule,
  onSwitchAgent,
}: {
  bot: StoredBotRecord;
  job: BotJobRecord;
  answered: boolean;
  availableAgents?: readonly string[];
  onEditSchedule(automationId?: string): void;
  onSwitchAgent?(agent: BotFactData["agent"], engineId: string): Promise<void> | void;
}) {
  const facts = recordedFactsOf(job);
  const agents = factsWith(facts, "agent").map(({ data }) => data);
  const schedules = factsWith(facts, "schedule").map(({ data }) => data);
  const proposals = factsWith(facts, "bot_proposal").map(({ data }) => data);
  const changes = factsWith(facts, "bot_changed").map(({ data }) => data);
  const change = job.report?.change;
  if (!job.report && !agents.length && !schedules.length && !proposals.length && !changes.length)
    return null;
  return (
    <div
      className="mx-auto mt-3 flex w-full max-w-209 flex-col gap-3 px-4"
      data-slot="bot-job-cards"
    >
      {agents.length ? (
        <StartedAgents
          bot={bot}
          agents={agents}
          availableAgents={availableAgents}
          onSwitchAgent={onSwitchAgent}
        />
      ) : null}
      {change ? <BotChangeCard job={job} change={change} /> : null}
      {schedules.length ? (
        <ScheduleCards bot={bot} schedules={schedules} onEdit={onEditSchedule} />
      ) : null}
      {proposals.map((proposal) => (
        <ProposedBot key={proposal.name} bot={bot} proposal={proposal} />
      ))}
      {changes.map((item) => (
        <ChangedItself key={item.card_version} change={item} />
      ))}
      {job.report ? <BotJobReportCard job={job} answered={answered} /> : null}
    </div>
  );
}
