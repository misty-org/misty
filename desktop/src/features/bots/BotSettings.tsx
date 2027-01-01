import { useEffect, useMemo, useState, type ReactNode } from "react";
import { RotateCcw } from "lucide-react";
import { useNavigate } from "react-router-dom";
import {
  AgentLogo,
  Button,
  ChoiceGroup,
  Disclosure,
  DropdownMenu,
  DropdownMenuContent,
  MenuCheckItem,
  MenuTrigger,
  OptionSelect,
  Progress,
  SettingsRow,
  SettingsSection,
  Text,
} from "@misty-ui/desktop";
import type { BotCardVersionRecord, BotPermissionMode } from "@misty/agent-kit/bots/botCardTypes";
import {
  cardTeams,
  formatDollarsCents,
  formatWorkingTime,
  isBypassRisky,
} from "@misty/agent-kit/bots/botCardWords";
import { cardFolderNames } from "@misty/agent-kit/bots/botAnswers";
import { createBotJobsApi } from "@misty/agent-kit/bots/botJobsApi";
import type { BotDailyUsage } from "@misty/agent-kit/bots/botJobTypes";
import { botEngines } from "@misty/agent-kit/bots/botSetup";
import { listCardVersions } from "@misty/agent-kit/bots/botsApi";
import { apiRequest } from "@api/client/request";
import { useEngineModels } from "@features/agents/composerControls";
import { engineDisplayName } from "@features/agents/engineCatalog";
import { useSpacesStore } from "@features/spaces";
import type { StoredBotRecord } from "@features/agents/sessions";
import { removeBot, saveBotChange, type BotChange } from "./botCards";
import { botsPath } from "./botChats";
import { BotAuditLogPanel } from "./BotAuditLogPanel";
import { BotExchangesPanel } from "./BotExchangesPanel";
import { BotServicesSection, BotSkillsSection } from "./BotExtensionsSections";
import { BotGroupChatView } from "./BotGroupChatView";
import { BotSitesPanel } from "./BotSitesPanel";
import { BotOwnComputer } from "./BotOwnComputer";
import { BotMascotEditor } from "./BotMascotEditor";
import { BotEventTriggersSection } from "./BotEventTriggersSection";
import { Reach } from "./BotReach";
import { SelfSavingText } from "./SelfSavingText";
import { computerOf, computerPickerOptions, type Computers } from "./useComputers";

export type BotSettingsTab = "about" | "websites" | "bots" | "log";

const tabs: { value: BotSettingsTab; label: string }[] = [
  { value: "about", label: "About" },
  { value: "websites", label: "Websites" },
  { value: "bots", label: "Bots" },
  { value: "log", label: "Log" },
];

const modes: { value: BotPermissionMode; label: string }[] = [
  { value: "ask", label: "Ask first" },
  { value: "approved_ahead", label: "Approved only" },
  { value: "bypass", label: "Don’t ask" },
];

const dailyTimes = [30, 60, 120, 240, 480, 1440];
const dailyDollars = [0, 500, 1000, 2500, 5000];

function Section({ children }: { children: ReactNode }) {
  return <div className="flex flex-col gap-4">{children}</div>;
}

function About({ bot, computers }: { bot: StoredBotRecord; computers: Computers }) {
  const navigate = useNavigate();
  const spaces = useSpacesStore((state) => state.spaces);
  const models = useEngineModels(bot.provider) ?? [];
  const [versions, setVersions] = useState<BotCardVersionRecord[]>([]);
  const [usage, setUsage] = useState<BotDailyUsage | null>(null);
  const { card } = bot;

  useEffect(() => {
    let live = true;
    void listCardVersions(apiRequest, bot.botId)
      .then((rows) => live && setVersions(rows.slice(0, 20)))
      .catch(() => undefined);
    void createBotJobsApi(apiRequest)
      .getDailyUsage(bot.botId)
      .then((rows) => live && setUsage(rows[0] ?? null))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [bot.botId, bot.cardVersion]);

  const save = (change: BotChange, words: string) => void saveBotChange(bot, change, words);

  const computer = computers.computers.find((item) => item.device_id === bot.defaultDeviceId);
  const computerOptions = useMemo(
    () => computerPickerOptions(computers, bot.defaultDeviceId),
    [bot.defaultDeviceId, computers],
  );
  const engines = botEngines.filter((engine) => {
    const state = computer?.capabilities.providers[engine];
    return state?.installed && state.signed_in;
  });
  const usedMinutes = Math.round((usage?.working_seconds ?? 0) / 60);
  const limit = bot.dailyMinutesLimit;
  const teamIds = cardTeams(card.allowed_projects);
  const folders = card.allowed_projects.filter((entry) => !teamIds.includes(entry));
  const folderNames = cardFolderNames(card);
  const spaceWords = card.allowed_spaces.length
    ? card.allowed_spaces
        .map((id) => spaces.find((space) => space.id === id)?.name ?? "A Space you left")
        .join(", ")
    : "Every Space";
  const withCurrent = (list: number[], value: number) =>
    [...new Set([...list, value])].sort((a, b) => a - b);

  const remove = () =>
    void removeBot(bot).then((gone) => {
      if (gone) void navigate(botsPath(), { replace: true });
    });

  return (
    <Section>
      <SettingsSection>
        <SettingsRow label="Face" stacked>
          <BotMascotEditor
            botId={bot.botId}
            botName={bot.name}
            avatar={bot.avatar}
            onSelect={(nextAvatar, note) => save({ avatar: nextAvatar }, note)}
          />
        </SettingsRow>
        <SettingsRow label="Name">
          <SelfSavingText
            label="Name"
            value={bot.name}
            onSave={(name) => save({ name }, `Renamed to ${name}`)}
          />
        </SettingsRow>
        <SettingsRow label="Job" stacked>
          <SelfSavingText
            label="Job"
            lines={4}
            value={card.job}
            onSave={(job) => save({ card: { job } }, "Changed the job")}
          />
        </SettingsRow>
        <SettingsRow label="Way of talking" stacked>
          <SelfSavingText
            label="Way of talking"
            lines={2}
            value={card.manner ?? ""}
            onSave={(manner) => save({ card: { manner } }, "Changed the way of talking")}
          />
        </SettingsRow>
      </SettingsSection>

      <BotEventTriggersSection botId={bot.botId} botName={bot.name} />

      <SettingsSection title="Runs on">
        <SettingsRow label="Computer">
          <OptionSelect
            aria-label="Computer"
            value={bot.defaultDeviceId ?? ""}
            placeholder="Choose a computer"
            options={computerOptions}
            onValueChange={(id) =>
              save(
                { card: { default_device_id: id } },
                `Moved to ${computerOptions.find((item) => item.value === id)?.label ?? "another computer"}`,
              )
            }
          />
        </SettingsRow>
        <SettingsRow label="Agent">
          <OptionSelect
            aria-label="Agent"
            value={bot.provider}
            options={[...new Set([bot.provider, ...engines])].filter(Boolean).map((id) => ({
              value: id,
              icon: <AgentLogo agent={id} />,
              label: engineDisplayName(id),
            }))}
            onValueChange={(provider) =>
              save({ card: { provider, model: "" } }, `Runs on ${engineDisplayName(provider)}`)
            }
          />
        </SettingsRow>
        <SettingsRow label="Model">
          <OptionSelect
            aria-label="Model"
            value={bot.model}
            options={[
              { value: "", label: "Default" },
              ...models.map((model) => ({ value: model.id, label: model.label })),
              ...(bot.model && !models.some((model) => model.id === bot.model)
                ? [{ value: bot.model, label: bot.model }]
                : []),
            ]}
            onValueChange={(model) => save({ card: { model } }, "Changed the model")}
          />
        </SettingsRow>
        <BotOwnComputer bot={bot} computer={computerOf(computers, bot.defaultDeviceId)} />
      </SettingsSection>

      <SettingsSection title="May do">
        <SettingsRow label="Before it acts" stacked>
          <ChoiceGroup<BotPermissionMode>
            label="Before it acts"
            value={bot.permissionMode}
            options={modes}
            onChange={(mode) =>
              save(
                { card: { permission_mode: mode } },
                modes.find((item) => item.value === mode)?.label ?? "",
              )
            }
          />
        </SettingsRow>
        {isBypassRisky(card) ? (
          <Text size="meta" tone="waiting" wrap className="px-3 pb-2">
            It can run commands and reach the internet without asking you.
          </Text>
        ) : null}
        <SettingsRow label="Spaces">
          <DropdownMenu>
            <MenuTrigger label="Spaces" value={spaceWords} />
            <DropdownMenuContent align="end">
              {spaces.map((space) => {
                const every = !card.allowed_spaces.length;
                const on = every || card.allowed_spaces.includes(space.id);
                return (
                  <MenuCheckItem
                    key={space.id}
                    label={space.name}
                    checked={on}
                    onCheckedChange={(next) => {
                      const now = every ? spaces.map((item) => item.id) : card.allowed_spaces;
                      const list = next ? [...now, space.id] : now.filter((id) => id !== space.id);
                      if (!list.length) return;
                      save(
                        {
                          card: {
                            allowed_spaces: spaces.every((item) => list.includes(item.id))
                              ? []
                              : list,
                          },
                        },
                        next ? `May use ${space.name}` : `Stays out of ${space.name}`,
                      );
                    }}
                  />
                );
              })}
            </DropdownMenuContent>
          </DropdownMenu>
        </SettingsRow>
        <Reach
          label="Projects"
          none="Asks the first time"
          items={folders.map((id, at) => ({ id, name: folderNames[at] ?? id }))}
          onRemove={(id) =>
            save(
              {
                card: { allowed_projects: card.allowed_projects.filter((entry) => entry !== id) },
              },
              "Took the project away",
            )
          }
        />
        <Reach
          label="Websites"
          none="Asks the first time"
          items={card.sites.map((site) => ({ id: site.origin, name: site.label || site.origin }))}
          onRemove={(id) =>
            save(
              { card: { sites: card.sites.filter((site) => site.origin !== id) } },
              "Took the website away",
            )
          }
        />
        <Reach
          label="Always allowed"
          none="Nothing"
          items={card.approved_actions.map((id) => ({
            id,
            name: id.replace(/[._]/g, " "),
          }))}
          onRemove={(id) =>
            save(
              { card: { approved_actions: card.approved_actions.filter((item) => item !== id) } },
              "It asks again",
            )
          }
        />
        <SettingsRow label="Commands">
          <Text size="meta" tone="muted">
            {!card.command_line_enabled
              ? "Asks the first time"
              : card.own_computer
                ? "In its own computer"
                : "In a locked copy of the project"}
          </Text>
          {card.command_line_enabled ? (
            <Button
              size="sm"
              onClick={() =>
                save({ card: { command_line_enabled: false } }, "Commands are off again")
              }
            >
              Turn off
            </Button>
          ) : null}
        </SettingsRow>
      </SettingsSection>

      <BotServicesSection bot={bot} />
      <BotSkillsSection bot={bot} />

      <SettingsSection title="Each day">
        <SettingsRow label="Working time">
          <OptionSelect
            aria-label="Working time each day"
            value={String(limit)}
            options={withCurrent(dailyTimes, limit).map((minutes) => ({
              value: String(minutes),
              label: formatWorkingTime(minutes),
            }))}
            onValueChange={(minutes) =>
              save(
                { card: { daily_minutes_limit: Number(minutes) } },
                `Works up to ${formatWorkingTime(Number(minutes))} a day`,
              )
            }
          />
        </SettingsRow>
        <SettingsRow label="Spending">
          <OptionSelect
            aria-label="Spending each day"
            value={String(bot.dailyUsdLimitCents)}
            options={withCurrent(dailyDollars, bot.dailyUsdLimitCents).map((cents) => ({
              value: String(cents),
              label: formatDollarsCents(cents) ?? "No limit",
            }))}
            onValueChange={(cents) =>
              save({ card: { daily_usd_limit_cents: Number(cents) } }, "Changed the daily limit")
            }
          />
        </SettingsRow>
        <SettingsRow label="Used today" stacked>
          <div className="flex flex-col gap-1.5">
            <Progress
              value={limit > 0 ? Math.min(100, Math.round((usedMinutes / limit) * 100)) : 0}
              aria-label="Working time used today"
            />
            <Text size="meta" tone="muted">
              {[
                usedMinutes ? formatWorkingTime(usedMinutes) : "No time yet",
                formatDollarsCents(usage?.cost_cents ?? 0),
              ]
                .filter(Boolean)
                .join(", ")}
            </Text>
          </div>
        </SettingsRow>
      </SettingsSection>

      {versions.length > 1 ? (
        <Disclosure title="Earlier versions" kind="row">
          <div className="flex flex-col">
            {versions
              .filter((version) => version.card_version !== bot.cardVersion)
              .map((version) => (
                <div key={version.id} className="flex h-9 items-center justify-between gap-2">
                  <Text size="meta" tone="muted">
                    {new Date(version.created_at).toLocaleString()}
                  </Text>
                  <Button
                    size="sm"
                    variant="quiet"
                    icon={RotateCcw}
                    onClick={() =>
                      save(
                        // A card leaves optional powers out when off, and what is left out would stay as it is now.
                        {
                          card: {
                            ...version.card,
                            own_computer: version.card.own_computer,
                            allowed_mcp_servers: version.card.allowed_mcp_servers,
                          },
                        },
                        "Went back to that version",
                      )
                    }
                  >
                    Restore
                  </Button>
                </div>
              ))}
          </div>
        </Disclosure>
      ) : null}

      <div>
        <Button variant="danger" onClick={remove}>
          {`Delete ${bot.name}`}
        </Button>
      </div>
    </Section>
  );
}

/** A Bot's settings, beside its chat. Every change saves itself and can be undone. */
export function BotSettings({
  bot,
  computers,
  tab,
  onTab,
  onSignIn,
}: {
  bot: StoredBotRecord;
  computers: Computers;
  tab: BotSettingsTab;
  onTab(tab: BotSettingsTab): void;
  onSignIn(origin: string): void;
}) {
  const nameOf = useMemo(
    () => (id: string) => computers.computers.find((item) => item.device_id === id)?.name ?? id,
    [computers.computers],
  );
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="shrink-0 px-3 pt-2">
        <ChoiceGroup<BotSettingsTab>
          label="Settings of this Bot"
          track="bare"
          value={tab}
          options={tabs}
          onChange={onTab}
        />
      </div>
      <div className="misty-scrollbar-rounded min-h-0 flex-1 overflow-y-auto p-3">
        {tab === "about" ? (
          <About bot={bot} computers={computers} />
        ) : tab === "websites" ? (
          <BotSitesPanel bot={bot} computers={computers} onSignIn={onSignIn} />
        ) : tab === "bots" ? (
          <Section>
            <BotExchangesPanel bot={bot} deviceNameOf={nameOf} />
            <BotGroupChatView />
          </Section>
        ) : (
          <BotAuditLogPanel botId={bot.botId} deviceNameOf={nameOf} />
        )}
      </div>
    </div>
  );
}
