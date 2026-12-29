import { useMemo } from "react";
import { Bot, Plus, RefreshCw, Trash2, X } from "lucide-react";
import { useNavigate } from "react-router-dom";
import {
  BotIcon,
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  IconButton,
  ListRow,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  Switch,
  Text,
} from "@misty/ui";
import type { BotAutomationRecord } from "@misty/work/bots/bot_automation_types";
import { whenText } from "@misty/work/bots/schedule_times";
import { useAuth } from "@/features/account";
import { useBotsStore, type StoredBotRecord } from "@/features/sessions";
import { requestOpenRoute } from "@/shared/lib/open_route";
import {
  cronFromScheduleValue,
  defaultAutomationSchedule,
  localTimezoneName,
} from "./automation_schedule_adapter";
import { AutomationDetails } from "./AutomationDetails";
import {
  automationNote,
  automationsPath,
  automationsPlace,
  nextRunText,
  useBotAutomations,
} from "./bot_automations";
import { botsPath } from "./bot_chats";

const EVERY = "every";

/** Makes one for a Bot. With several Bots it asks which one does it. */
function NewAutomation({
  bots,
  onAdd,
}: {
  bots: readonly StoredBotRecord[];
  onAdd(bot: StoredBotRecord): void;
}) {
  const [only] = bots;
  if (!only) return null;
  if (bots.length === 1)
    return (
      <Button size="sm" icon={Plus} onClick={() => onAdd(only)}>
        New automation
      </Button>
    );
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button size="sm" icon={Plus}>
          New automation
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        {bots.map((bot) => (
          <MenuItem key={bot.botId} icon={Bot} label={bot.name} onSelect={() => onAdd(bot)} />
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** What every Bot does by itself at set times. Asking a Bot for one in its chat makes it here too. */
export function AutomationsPage({ route }: { route: string }) {
  const navigate = useNavigate();
  const account = useAuth().user?.id ?? "";
  const botsById = useBotsStore((state) => state.botsById);
  const ready = useBotsStore((state) => state.hydrated);
  const automations = useBotAutomations({ account });
  const { api, act, put, items, problem, load, setEnabled, remove } = automations;
  const place = automationsPlace(route);

  const bots = useMemo(
    () =>
      Object.values(botsById)
        .filter((bot) => !bot.archived)
        .sort((a, b) => a.name.localeCompare(b.name)),
    [botsById],
  );
  const chosen = bots.find((bot) => bot.botId === place.bot);
  const shown = useMemo(
    () =>
      (items ?? [])
        .filter((item) =>
          chosen
            ? item.bot_id === chosen.botId
            : botsById[item.bot_id] && !botsById[item.bot_id]!.archived,
        )
        .sort((a, b) => a.created_at.localeCompare(b.created_at)),
    [botsById, chosen, items],
  );
  const open = shown.find((item) => item.id === place.automation);
  const openBot = open && botsById[open.bot_id];

  const go = (automation?: string, bot = chosen?.botId) =>
    void navigate(automationsPath({ bot, automation }), { replace: true });

  // A new one starts paused, so it never runs before its owner has said what it does.
  const add = (bot: StoredBotRecord) =>
    void act(async () => {
      const made = await api.save({
        bot_id: bot.botId,
        device_id: bot.defaultDeviceId ?? "",
        name: "New automation",
        cron_expr: cronFromScheduleValue(defaultAutomationSchedule()).cron ?? "0 9 * * 1-5",
        timezone: localTimezoneName(),
        enabled: false,
        prompt: "Tell me what changed since last time.",
      });
      put(made);
      go(made.id);
    });

  const row = (automation: BotAutomationRecord) => {
    const bot = botsById[automation.bot_id];
    if (!bot) return null;
    const note = automationNote(automation);
    const next =
      automation.enabled && automation.next_run_at
        ? `next ${nextRunText(automation.next_run_at)}`
        : "";
    return (
      <ListRow
        key={automation.id}
        data-testid={`automation-row-${automation.id}`}
        leading={
          <BotIcon
            state="idle"
            seed={bot.botId}
            variant={bot.avatar || undefined}
            className="size-5"
          />
        }
        label={automation.name}
        description={[bot.name, ...(note ? [note] : [whenText(automation.cron_expr), next])]
          .filter(Boolean)
          .join(", ")}
        selected={automation.id === open?.id}
        onOpen={() => go(automation.id)}
        trailing={
          <Switch
            aria-label={`Run ${automation.name}`}
            checked={automation.enabled}
            onCheckedChange={(on) => void setEnabled(automation, on)}
          />
        }
        menu={
          <>
            <MenuItem
              icon={Bot}
              label={`Open ${bot.name}`}
              onSelect={() => requestOpenRoute(botsPath({ bot: bot.botId }))}
            />
            <MenuItem
              icon={Trash2}
              label="Remove"
              danger
              onSelect={() => void remove(automation)}
            />
          </>
        }
      />
    );
  };

  const groups = [
    { title: "Needs you", rows: shown.filter((item) => automationNote(item)) },
    { title: "On", rows: shown.filter((item) => !automationNote(item) && item.enabled) },
    { title: "Paused", rows: shown.filter((item) => !automationNote(item) && !item.enabled) },
  ].filter(({ rows }) => rows.length);
  const targets = chosen ? [chosen] : bots;
  const [only] = targets;

  const toolbar = (
    <FramedBar
      aria-label="Automations"
      start={
        bots.length > 1 ? (
          <DropdownMenu>
            <MenuTrigger label="Show" value={chosen?.name ?? "All Bots"} />
            <DropdownMenuContent align="start">
              <MenuRadioGroup
                value={chosen?.botId ?? EVERY}
                onValueChange={(next) =>
                  void navigate(automationsPath(next === EVERY ? {} : { bot: next }), {
                    replace: true,
                  })
                }
              >
                <MenuRadioItem value={EVERY} label="All Bots" />
                {bots.map((bot) => (
                  <MenuRadioItem key={bot.botId} value={bot.botId} label={bot.name} />
                ))}
              </MenuRadioGroup>
            </DropdownMenuContent>
          </DropdownMenu>
        ) : undefined
      }
    >
      {items ? <NewAutomation bots={targets} onAdd={add} /> : null}
    </FramedBar>
  );

  return (
    <FramedPage
      toolbar={toolbar}
      autoSaveId="automations"
      end={
        open && openBot
          ? {
              id: "automation",
              label: "Resize the automation",
              width: 380,
              minWidth: 320,
              maxWidth: 560,
              narrow: "cover",
              onClose: () => go(),
              header: (
                <FramedBar
                  start={
                    <Text size="control" weight="semibold" tone="bright">
                      {open.name}
                    </Text>
                  }
                >
                  <IconButton label="Close" onClick={() => go()}>
                    <X />
                  </IconButton>
                </FramedBar>
              ),
              content: (
                <AutomationDetails
                  key={open.id}
                  automation={open}
                  bot={openBot}
                  automations={automations}
                  onOpenBot={() => requestOpenRoute(botsPath({ bot: openBot.botId }))}
                />
              ),
            }
          : null
      }
    >
      {problem && !items ? (
        <ErrorState
          title="Automations couldn’t load"
          line={problem}
          action={{ label: "Try again", icon: RefreshCw, onClick: () => void load() }}
        />
      ) : !items || !ready ? (
        <PaneLoading label="Loading automations" />
      ) : !only ? (
        <EmptyState
          title="Make a Bot to automate something"
          action={{
            label: "New Bot",
            icon: Plus,
            onClick: () => requestOpenRoute(botsPath({ making: true })),
          }}
        />
      ) : !groups.length ? (
        <EmptyState
          title="Nothing scheduled"
          line={`Make one here, or ask ${targets.length === 1 ? only.name : "a Bot"} for something “every morning at 9”.`}
          explain
          action={
            targets.length === 1
              ? { label: "New automation", icon: Plus, onClick: () => add(only) }
              : undefined
          }
        />
      ) : (
        <div className="misty-scrollbar-rounded min-h-0 flex-1 overflow-y-auto">
          <RowGroupStack className="mx-auto w-full max-w-209 px-(--ui-page-inset) py-4">
            {groups.map(({ title, rows }) => (
              <RowGroupSection key={title} title={title} count={rows.length}>
                {rows.map(row)}
              </RowGroupSection>
            ))}
          </RowGroupStack>
        </div>
      )}
    </FramedPage>
  );
}
