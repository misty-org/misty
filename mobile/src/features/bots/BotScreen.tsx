import { botEngines, computersForBots, engineOn } from "@misty/agent-kit/bots/botSetup";
import { cardFolderNames } from "@misty/agent-kit/bots/botAnswers";
import type { BotPermissionMode, SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import {
  cardFolders,
  cardTeams,
  formatDollarsCents,
  formatWorkingTime,
  isBypassRisky,
} from "@misty/agent-kit/bots/botCardWords";
import { formatDurationSeconds } from "@misty/agent-kit/bots/botJobWords";
import {
  listOwnerBotMentions,
  mentionStates,
  type OwnerBotMention,
} from "@misty/agent-kit/bots/botsApi";
import { exchangeIsOpen } from "@misty/agent-kit/bots/delegations";
import { providerName } from "@misty/agent-kit/bots/providerStatus";
import type { EngineId } from "@misty/agent-kit/engines/engineNames";
import {
  AgentLogo,
  ActionSheet,
  Badge,
  BOT_SPRITES,
  BotIcon,
  BottomSheet,
  Button,
  ChoiceGroup,
  ChoiceTile,
  EmptyState,
  GroupRow,
  IconButton,
  Meter,
  Notice,
  PageHeader,
  RowGroup,
  SectionHeading,
  Spinner,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import { useFocusEffect } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  ArrowLeftRight,
  CalendarClock,
  Globe,
  History,
  ScrollText,
  Trash2,
  Users,
  X,
} from "lucide-react-native";
import { useCallback, useState, type ReactNode } from "react";
import { View } from "react-native";
import { authorOf } from "@/features/spaces/chats/Face";
import { useAgentSettings } from "@/state/agentStore";
import { useDoing } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import { botJobsApi, useBot, useBots, useBotSync, type BotChange } from "@/state/botStore";
import { messageLine, useChats, useMessage } from "@/state/chatStore";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import { useLoaded } from "@/state/loaded";
import { ownerServer } from "@/state/ownerServer";
import { useTasks } from "@/state/taskStore";
import { SettingsPage } from "@/features/settings/SettingsPage";
import { goHome } from "@/app/shell/goHome";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { deleteBot, saveBot } from "./botChanges";
import { CardHistorySheet } from "./CardHistorySheet";
import { JobActions, jobIsOpen, JobRow } from "./JobCard";
import { MentionSheet } from "./MentionSheet";
import { modeNames } from "./modeNames";
import { Quiet, Section } from "./parts";
import { SavingField } from "./SavingField";

/** Everything about a Bot that its owner can set. Each change saves itself and can be undone. */
export function BotScreen({ route, navigation }: NativeStackScreenProps<Pages, "Bot">) {
  const { id } = route.params;
  useBotSync(id);
  const { bot } = useBot(id);
  if (bot) return <Opened key={id} bot={bot} navigation={navigation} />;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Bot" onBack={navigation.goBack} />
      <EmptyState title="This Bot was deleted" />
    </View>
  );
}

const modes = (Object.keys(modeNames) as BotPermissionMode[]).map((value) => ({
  value,
  label: modeNames[value],
}));
const dailyTimes = [30, 60, 120, 240, 480, 1440];
const dailyDollars = [0, 500, 1000, 2500, 5000];
const withCurrent = (list: readonly number[], now: number) =>
  [...new Set([...list, now])].sort((a, b) => a - b);
const faceName = (id: string) =>
  id.replace(/-/g, " ").replace(/^./, (letter) => letter.toUpperCase());

type Setting = {
  label: string;
  value: string;
  options: { value: string; label: string; face?: ReactNode }[];
  onPick: (value: string) => void;
};

/** Settings of a few choices each, that open as a menu. */
function PickRows({ settings }: { settings: readonly Setting[] }) {
  const [open, setOpen] = useState(false);
  // What a menu is about stays while the menu leaves.
  const [at, setAt] = useState(0);
  const picked = settings[at] ?? settings[0]!;
  return (
    <>
      <RowGroup>
        {settings.map(({ label, value, options }, index) => (
          <GroupRow
            key={label}
            label={label}
            face={options.find((option) => option.value === value)?.face}
            value={options.find((option) => option.value === value)?.label ?? "Choose"}
            disabled={!options.length}
            onPress={() => {
              setAt(index);
              setOpen(true);
            }}
          />
        ))}
      </RowGroup>
      <ActionSheet
        open={open}
        onClose={() => setOpen(false)}
        title={picked.label}
        rows={picked.options.map(({ value, label, face }) => ({
          label,
          face,
          selected: value === picked.value,
          onPress: () => value !== picked.value && picked.onPick(value),
        }))}
      />
    </>
  );
}

/** Something the card lists, that can only be taken away here. A Bot asks for more by itself. */
function Reach({
  title,
  items,
  none,
  onRemove,
}: {
  title: string;
  items: readonly { id: string; name: string }[];
  none: string;
  onRemove: (id: string) => void;
}) {
  return (
    <RowGroup>
      {items.length ? null : <GroupRow label={title} value={none} />}
      {items.map(({ id, name }) => (
        <GroupRow
          key={id}
          label={name}
          line={title}
          end={<IconButton label={`Remove ${name}`} icon={X} onPress={() => onRemove(id)} />}
        />
      ))}
    </RowGroup>
  );
}

function Opened({ bot, navigation }: { bot: SignedBotRecord; navigation: PagesNavigation }) {
  const { jobs } = useBot(bot.id);
  const spaces = useChats((chats) => chats.spaces);
  const teams = useTasks((state) => state.teams);
  const { devices, currentDeviceId } = useDeviceTrust();
  const unread = useBots((bots) => bots.problem);
  const openExchanges = useBots((bots) => bots.exchanges).filter(
    (item) => (item.from_bot_id === bot.id || item.to_bot_id === bot.id) && exchangeIsOpen(item),
  );
  const mentions = useMentions(bot.id);
  const usage = useLoaded(`${bot.id} ${jobs[0]?.updated_at}`, () =>
    botJobsApi.getDailyUsage(bot.id),
  );
  const { model: models } = useAgentSettings(
    `bot-settings:${bot.id}`,
    bot.default_device_id ?? "",
    bot.provider as EngineId,
  );
  const [sheet, setSheet] = useState<"history" | "spaces">();
  const [allJobs, setAllJobs] = useState(false);
  const { doing, problem, run } = useDoing();
  const { card } = bot;

  const save = (change: BotChange, message: string) => void saveBot(bot, change, message);
  const part = (name: Pages["BotPart"]["part"]) => () =>
    navigation.navigate("BotPart", { id: bot.id, part: name });

  const computers = computersForBots(devices, currentDeviceId);
  const computer = devices.find((device) => device.device_id === bot.default_device_id);
  const hasAgent = (device: typeof computer, engine: string) =>
    Boolean(
      device?.capabilities.providers[engine]?.installed &&
      device.capabilities.providers[engine]?.signed_in,
    );
  const moveTo = (id: string) => {
    const to = computers.find((device) => device.device_id === id);
    // It can only go on with an agent that is signed in there.
    const engine = hasAgent(to, bot.provider) ? undefined : to && engineOn(to);
    save(
      { card: { default_device_id: id, ...(engine ? { provider: engine, model: "" } : {}) } },
      `Moved to ${to?.name ?? "another computer"}`,
    );
  };
  const engines = [
    ...new Set([bot.provider, ...botEngines.filter((engine) => hasAgent(computer, engine))]),
  ].filter(Boolean);
  const known = models.list
    .filter((model) => model.id)
    .map((model) => ({ value: model.id, label: model.label }));

  const every = !card.allowed_spaces.length;
  const mayUse = (id: string) => every || card.allowed_spaces.includes(id);
  const setSpace = (space: { id: string; name: string }, on: boolean) => {
    const now = every ? spaces.map(({ id }) => id) : card.allowed_spaces;
    const next = on ? [...now, space.id] : now.filter((id) => id !== space.id);
    // A card without Spaces on it means every Space, so the last one can't be taken off.
    if (next.length)
      save(
        { card: { allowed_spaces: spaces.every(({ id }) => next.includes(id)) ? [] : next } },
        on ? `May use ${space.name}` : `Stays out of ${space.name}`,
      );
  };
  const folderNames = cardFolderNames(card);
  const keptTo = cardTeams(card.allowed_projects).map(
    (id) => teams.find((team) => team.id === id)?.name ?? "A team you left",
  );

  const current = jobs.filter((job) => jobIsOpen(job) || job.state === "interrupted");
  const ended = jobs.filter((job) => !current.includes(job));
  const today = usage.answer?.[0];
  const worked = today?.working_seconds ?? 0;
  const { daily_minutes_limit: minutes, daily_usd_limit_cents: cap } = card;
  const websites = card.sites.length + (card.open_web_enabled ? 1 : 0);

  return (
    <SettingsPage title={bot.name} onBack={navigation.goBack} clear={100}>
      {unread ? (
        <Notice
          tone="error"
          message={unread}
          action={{
            label: "Try again",
            onPress: () => void useBots.getState().loadBotDetails(bot.id),
          }}
          className="mx-3"
        />
      ) : null}
      {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
      {bot.requires_reconfirm ? (
        <Notice
          message={`Confirm ${bot.name} on this device before it works again.`}
          action={{
            label: "Confirm",
            onPress: () =>
              void run("confirm", () =>
                useBots.getState().changeBot(bot, {}, `Confirm ${bot.name}`),
              ),
          }}
          className="mx-3"
        />
      ) : null}

      {current.map((job) => (
        <View key={job.id} className="gap-2">
          <RowGroup>
            <JobRow
              job={job}
              onPress={() => navigation.navigate("BotJob", { botId: bot.id, id: job.id })}
            />
          </RowGroup>
          <JobActions job={job} />
        </View>
      ))}

      <View className="gap-4 px-3">
        <View
          accessibilityRole="radiogroup"
          accessibilityLabel="Face"
          className="flex-row flex-wrap gap-1"
        >
          {BOT_SPRITES.map((sprite) => (
            <ChoiceTile
              key={sprite.id}
              label={faceName(sprite.id)}
              selected={bot.avatar === sprite.id}
              onPress={() =>
                bot.avatar !== sprite.id && save({ avatar: sprite.id }, "Changed the face")
              }
            >
              <BotIcon variant={sprite.id} size={31.5} />
            </ChoiceTile>
          ))}
        </View>
        <SavingField
          label="Name"
          value={bot.name}
          limit={80}
          onSave={(name) => save({ name }, `Renamed to ${name}`)}
        />
        <SavingField
          multiline
          label="Job"
          value={card.job}
          onSave={(job) => save({ card: { job } }, "Changed the job")}
        />
        <SavingField
          multiline
          label="Way of talking"
          value={card.manner ?? ""}
          onSave={(manner) => save({ card: { manner } }, "Changed the way of talking")}
        />
      </View>

      <View className="gap-1">
        <SectionHeading title="Runs on" />
        <PickRows
          settings={[
            {
              label: "Computer",
              value: bot.default_device_id ?? "",
              // The one it is on stays in the list, also when it couldn't be picked now.
              options: [
                ...(computer && !computers.includes(computer) ? [computer] : []),
                ...computers,
              ].map((device) => ({ value: device.device_id, label: device.name })),
              onPick: moveTo,
            },
            {
              label: "Agent",
              value: bot.provider,
              options: engines.map((id) => ({
                value: id,
                label: providerName(id),
                face: <AgentLogo agent={id} />,
              })),
              onPick: (provider) =>
                save({ card: { provider, model: "" } }, `Runs on ${providerName(provider)}`),
            },
            {
              label: "Model",
              value: bot.model,
              options: [
                { value: "", label: "Default" },
                ...known,
                ...(bot.model && !known.some(({ value }) => value === bot.model)
                  ? [{ value: bot.model, label: bot.model }]
                  : []),
              ],
              onPick: (model) => save({ card: { model } }, "Changed the model"),
            },
          ]}
        />
      </View>

      <View className="gap-2">
        <SectionHeading title="May do" />
        <View className="gap-2 px-3">
          <ChoiceGroup
            label="Before it acts"
            value={bot.permission_mode}
            options={modes}
            onChange={(mode) =>
              mode !== bot.permission_mode &&
              save({ card: { permission_mode: mode } }, modeNames[mode])
            }
          />
          {isBypassRisky(card) ? (
            <Text size="meta" tone="waiting" className="px-1">
              It can run commands and reach the internet without asking you.
            </Text>
          ) : null}
        </View>
        <RowGroup note="It asks the first time it needs a project, a website or a command, and what you always allow is listed here.">
          <GroupRow
            label="Spaces"
            value={
              every
                ? "Every Space"
                : card.allowed_spaces
                    .map(
                      (id) => spaces.find((space) => space.id === id)?.name ?? "A Space you left",
                    )
                    .join(", ")
            }
            onPress={() => setSheet("spaces")}
          />
          {keptTo.length ? <GroupRow label="Teams" value={keptTo.join(", ")} /> : null}
          <GroupRow
            icon={Globe}
            label="Websites"
            value={
              card.open_web_enabled && !card.sites.length
                ? "Open web"
                : websites
                  ? String(card.sites.length)
                  : "Asks the first time"
            }
            onPress={part("sites")}
          />
          <GroupRow
            label="Commands"
            value={card.command_line_enabled ? undefined : "Asks the first time"}
            line={
              !card.command_line_enabled
                ? undefined
                : card.own_computer
                  ? "In its own computer"
                  : "In a locked copy of the project"
            }
            end={
              card.command_line_enabled ? (
                <Button
                  size="sm"
                  label="Turn off"
                  onPress={() =>
                    save({ card: { command_line_enabled: false } }, "Commands are off again")
                  }
                />
              ) : undefined
            }
          />
        </RowGroup>
        <Reach
          title="Projects"
          none="Asks the first time"
          items={cardFolders(card.allowed_projects).map((id, at) => ({
            id,
            name: folderNames[at] ?? id,
          }))}
          onRemove={(id) =>
            save(
              { card: { allowed_projects: card.allowed_projects.filter((entry) => entry !== id) } },
              "Took the project away",
            )
          }
        />
        <Reach
          title="Always allowed"
          none="Nothing"
          items={card.approved_actions.map((id) => ({
            id,
            name: id.replace(/[._]/g, " ").replace(/^./, (letter) => letter.toUpperCase()),
          }))}
          onRemove={(id) =>
            save(
              { card: { approved_actions: card.approved_actions.filter((item) => item !== id) } },
              "It asks again",
            )
          }
        />
      </View>

      <View className="gap-2">
        <SectionHeading title="Each day" />
        <PickRows
          settings={[
            {
              label: "Working time",
              value: String(minutes),
              options: withCurrent(dailyTimes, minutes).map((value) => ({
                value: String(value),
                label: formatWorkingTime(value),
              })),
              onPick: (value) =>
                save(
                  { card: { daily_minutes_limit: Number(value) } },
                  `Works up to ${formatWorkingTime(Number(value))} a day`,
                ),
            },
            {
              label: "Spending",
              value: String(cap),
              options: withCurrent(dailyDollars, cap).map((value) => ({
                value: String(value),
                label: formatDollarsCents(value) ?? "No limit",
              })),
              onPick: (value) =>
                save({ card: { daily_usd_limit_cents: Number(value) } }, "Changed the daily limit"),
            },
          ]}
        />
        {usage.problem ? (
          <Notice
            tone="error"
            message={usage.problem}
            action={{ label: "Try again", onPress: usage.reload }}
            className="mx-3"
          />
        ) : (
          <View className="gap-3 px-4">
            <Meter
              label="Worked today"
              value={
                minutes > 0
                  ? `${formatDurationSeconds(worked)} of ${formatWorkingTime(minutes)}`
                  : formatDurationSeconds(worked)
              }
              share={minutes > 0 ? worked / (minutes * 60) : 0}
            />
            {cap > 0 ? (
              <Meter
                label="Estimated cost today"
                value={`${formatDollarsCents(today?.cost_cents) ?? "$0"} of ${formatDollarsCents(cap)}`}
                share={(today?.cost_cents ?? 0) / cap}
              />
            ) : null}
          </View>
        )}
      </View>

      <RowGroup>
        <GroupRow
          icon={CalendarClock}
          label="Automations"
          onPress={() =>
            navigation.navigate("Triggers", { computerId: bot.default_device_id ?? undefined })
          }
        />
        <GroupRow
          icon={ArrowLeftRight}
          label="With my other Bots"
          value={openExchanges.length ? `${openExchanges.length} open` : undefined}
          onPress={part("exchanges")}
        />
        <GroupRow
          icon={Users}
          label="Bot groups"
          onPress={() => navigation.navigate("BotGroups")}
        />
        <GroupRow icon={ScrollText} label="Log" onPress={part("audit")} />
        <GroupRow icon={History} label="Earlier versions" onPress={() => setSheet("history")} />
      </RowGroup>

      <Section title="Jobs" count={ended.length}>
        {ended.length ? (
          <>
            <RowGroup>
              {(allJobs ? ended : ended.slice(0, 5)).map((job) => (
                <JobRow
                  key={job.id}
                  job={job}
                  onPress={() => navigation.navigate("BotJob", { botId: bot.id, id: job.id })}
                />
              ))}
            </RowGroup>
            {ended.length > 5 ? (
              <Button
                variant="quiet"
                label={allJobs ? "Show fewer" : "Show all"}
                className="mx-3 self-start"
                onPress={() => setAllJobs(!allJobs)}
              />
            ) : null}
          </>
        ) : (
          <Quiet>No finished jobs yet.</Quiet>
        )}
      </Section>

      <Section title="Mentions">
        {mentions.problem ? (
          <Notice
            tone="error"
            message={mentions.problem}
            action={{ label: "Try again", onPress: () => void mentions.load() }}
            className="mx-3"
          />
        ) : null}
        {mentions.items?.length ? (
          <RowGroup>
            {mentions.items.map((item) => (
              <MentionRow key={item.id} mention={item} onPress={() => mentions.open(item)} />
            ))}
          </RowGroup>
        ) : mentions.problem ? null : mentions.items ? (
          <Quiet>You haven’t mentioned it in a Space yet.</Quiet>
        ) : (
          <View className="items-center py-3">
            <Spinner label="Loading mentions" />
          </View>
        )}
      </Section>

      <RowGroup note="Its chats go with it. Undo brings them back.">
        <GroupRow
          acts
          danger
          icon={Trash2}
          label={`Delete ${bot.name}`}
          busy={doing === "delete"}
          onPress={() =>
            void run("delete", async () => {
              if (await deleteBot(bot)) goHome(navigation, "build");
            })
          }
        />
      </RowGroup>

      <CardHistorySheet bot={bot} open={sheet === "history"} onClose={() => setSheet(undefined)} />
      <BottomSheet
        open={sheet === "spaces"}
        onClose={() => setSheet(undefined)}
        title="Spaces it may use"
      >
        <View className="pb-3">
          <RowGroup>
            {spaces.map((space) => (
              <SwitchRow
                key={space.id}
                label={space.name}
                on={mayUse(space.id)}
                disabled={
                  mayUse(space.id) && (every ? spaces.length : card.allowed_spaces.length) === 1
                }
                onChange={(on) => setSpace(space, on)}
              />
            ))}
          </RowGroup>
        </View>
      </BottomSheet>
      <MentionSheet
        bot={bot}
        mention={mentions.opened}
        onClose={() => mentions.open(undefined)}
        onChange={mentions.put}
      />
    </SettingsPage>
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
      line={
        message
          ? messageLine(message)
          : message === null
            ? "The message was deleted."
            : "Opening the message"
      }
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
      setItems(
        (await listOwnerBotMentions(ownerServer, botId)).filter(
          (item) => item.status !== "dismissed",
        ),
      );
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
