import { useState } from "react";
import { CalendarClock, Plus } from "lucide-react";
import {
  Badge,
  BotIcon,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ListRow,
  Switch,
  Text,
  notify,
} from "@misty/ui";
import { engineOn, firstBotCard } from "@misty/work/bots/bot_setup";
import { createScheduledBotWorkflow } from "@/desktop/shell/DesktopLayout/workflows/workflow_files";
import { createBot, setBotDisabled } from "./bot_cards";
import { useComputers } from "./use_computers";
import { useBotsStore, type StoredBotRecord } from "@/features/sessions";
import { errorText } from "@/shared/lib/format";

export interface BotStarterTemplate {
  id: string;
  name: string;
  avatar: string;
  category: string;
  scheduleLabel: string;
  cron: string;
  job: string;
  manner: string;
}

export const BOT_STARTER_TEMPLATES: readonly BotStarterTemplate[] = [
  {
    id: "daily-brief",
    name: "Morning Brief",
    avatar: "mascot:cloud:f2a43b:none:halo",
    category: "Daily",
    scheduleLabel: "Weekdays 8:30 AM",
    cron: "30 8 * * 1-5",
    job: "Summarize my open tasks, unread mentions, pull requests awaiting review, and calendar events for today into a concise brief with next-step buttons.",
    manner: "Crisp, scannable bullet points with direct links.",
  },
  {
    id: "pr-reviewer",
    name: "PR Reviewer",
    avatar: "mascot:squircle:2e7cf6:glasses:antenna",
    category: "Engineering",
    scheduleLabel: "Every 2 hours",
    cron: "0 */2 * * 1-5",
    job: "Inspect new pull requests in my linked repositories, highlight logic bugs, security risks, and missing edge cases, and draft review comments for my approval.",
    manner: "Thorough, direct, cites exact file paths and line numbers.",
  },
  {
    id: "dep-audit",
    name: "Security & Deps Watch",
    avatar: "mascot:orb:43b3a0:visor:none",
    category: "Security",
    scheduleLabel: "Mondays 9:00 AM",
    cron: "0 9 * * 1",
    job: "Check repository dependencies for advisories and outdated packages, prepare a safe update plan in a separate clone, and report actionable findings.",
    manner: "Prioritize high-severity advisories first.",
  },
  {
    id: "inbox-triage",
    name: "Task Triage",
    avatar: "mascot:gumdrop:e84a9b:none:leaf",
    category: "Planning",
    scheduleLabel: "Daily 5:00 PM",
    cron: "0 17 * * 1-5",
    job: "Review newly filed Space tasks, group duplicates, suggest priority and assignee proposals, and summarize blockers without editing anything until I approve.",
    manner: "Organized and concise.",
  },
  {
    id: "release-notes",
    name: "Release Notes Writer",
    avatar: "mascot:pillow:8054f0:shades:crown",
    category: "Shipping",
    scheduleLabel: "Fridays 4:00 PM",
    cron: "0 16 * * 5",
    job: "Read merged pull requests and commits from the past week, draft clear user-facing release notes in Library, and list any breaking changes.",
    manner: "Friendly, accurate, plain English.",
  },
  {
    id: "site-monitor",
    name: "Competitor & Docs Watch",
    avatar: "mascot:drop:eb702b:monocle:none",
    category: "Research",
    scheduleLabel: "Daily 9:00 AM",
    cron: "0 9 * * *",
    job: "Check my tracked release pages and documentation sites for changes, compare against yesterday's notes, and highlight what changed.",
    manner: "Factual, concise diff summary.",
  },
];

const ASSISTANT_PREF_KEY = "misty.personalAssistant.enabled";
const ASSISTANT_BOT_TAG = "[personal-assistant]";

export function isPersonalAssistantEnabled(): boolean {
  try {
    return window.localStorage.getItem(ASSISTANT_PREF_KEY) === "true";
  } catch {
    return false;
  }
}

export function findPersonalAssistantBot(
  botsById: Record<string, StoredBotRecord>,
): StoredBotRecord | undefined {
  return Object.values(botsById).find(
    (b) =>
      !b.archived && (b.card.job?.includes(ASSISTANT_BOT_TAG) || b.name === "Personal Assistant"),
  );
}

export function BotTemplatesDialog({
  open,
  account,
  onCreated,
  onClose,
}: {
  open: boolean;
  account: string;
  onCreated(bot: StoredBotRecord): void;
  onClose(): void;
}) {
  const computers = useComputers();
  const [busyId, setBusyId] = useState<string | null>(null);

  const installTemplate = async (tpl: BotStarterTemplate) => {
    if (busyId) return;
    const targetComputer = computers.computers.find((c) => engineOn(c)) ?? computers.computers[0];
    const engine = targetComputer ? engineOn(targetComputer) : undefined;
    if (!targetComputer || !engine) {
      notify({
        tone: "error",
        message: "Sign in to a coding agent in Hub › Agents before creating a Bot from a template.",
      });
      return;
    }
    setBusyId(tpl.id);
    try {
      const card = firstBotCard(
        {
          job: `${tpl.job}\n\nRecommended schedule: ${tpl.scheduleLabel} (${tpl.cron})`,
          manner: tpl.manner,
          device_id: targetComputer.device_id,
        },
        engine,
      );
      const created = await createBot({
        account,
        name: tpl.name,
        avatar: tpl.avatar,
        card,
      });
      let scheduled = false;
      if (tpl.cron) {
        try {
          const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
          await createScheduledBotWorkflow({
            name: tpl.name,
            botId: created.botId,
            cron: tpl.cron,
            timezone,
            prompt: tpl.job,
            enabled: true,
          });
          scheduled = true;
        } catch (scheduleError) {
          notify({
            tone: "error",
            message: `Created Bot “${created.name}”, but couldn’t save its schedule: ${errorText(scheduleError)}`,
          });
        }
      }
      if (scheduled || !tpl.cron) {
        notify({
          message: scheduled
            ? `Created Bot “${created.name}” with schedule (${tpl.scheduleLabel}).`
            : `Created Bot “${created.name}” from template.`,
        });
      }
      onCreated(created);
      onClose();
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setBusyId(null);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && !busyId && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Bot starter templates</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-2">
            <Text size="meta" tone="muted" wrap>
              Start from a ready-made Bot and schedule template. You can customize its instructions,
              computer, and schedule anytime.
            </Text>
            {BOT_STARTER_TEMPLATES.map((tpl) => (
              <ListRow
                key={tpl.id}
                leading={
                  <BotIcon
                    state="idle"
                    seed={tpl.id}
                    variant={tpl.avatar}
                    className="size-7 shrink-0"
                  />
                }
                label={tpl.name}
                description={tpl.job}
                trailing={
                  <div className="flex shrink-0 items-center gap-2">
                    <Badge>
                      <CalendarClock />
                      {tpl.scheduleLabel}
                    </Badge>
                    <Button
                      variant="secondary"
                      size="sm"
                      icon={Plus}
                      disabled={busyId !== null}
                      onClick={() => void installTemplate(tpl)}
                    >
                      Use
                    </Button>
                  </div>
                }
              />
            ))}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" disabled={busyId !== null} onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function PersonalAssistantToggleRow({
  account,
  onOpenBot,
}: {
  account: string;
  onOpenBot(botId: string): void;
}) {
  const computers = useComputers();
  const botsById = useBotsStore((state) => state.botsById);
  const existing = findPersonalAssistantBot(botsById);
  const enabled = Boolean(existing && !existing.disabledAt);
  const [busy, setBusy] = useState(false);

  const toggle = async (next: boolean) => {
    setBusy(true);
    try {
      if (next) {
        if (existing) {
          if (existing.disabledAt) {
            await setBotDisabled(existing, false);
          }
          try {
            window.localStorage.setItem(ASSISTANT_PREF_KEY, "true");
          } catch {}
          onOpenBot(existing.botId);
          notify({ message: "Personal Assistant resumed." });
          return;
        }
        const target = computers.computers.find((c) => engineOn(c)) ?? computers.computers[0];
        const engine = target ? engineOn(target) : undefined;
        if (!target || !engine) {
          notify({
            tone: "error",
            message: "Sign in to an agent in Hub › Agents to enable your Personal Assistant.",
          });
          return;
        }
        const created = await createBot({
          account,
          name: "Personal Assistant",
          avatar: "mascot:orb:8054f0:none:halo",
          card: firstBotCard(
            {
              job: `${ASSISTANT_BOT_TAG} You are my fixed personal assistant across my Build threads, tasks, schedules, and notifications. Help me organize work, answer questions, and draft actions for my approval.`,
              manner: "Helpful, proactive, concise, and respectful of my privacy.",
              device_id: target.device_id,
            },
            engine,
          ),
        });
        try {
          window.localStorage.setItem(ASSISTANT_PREF_KEY, "true");
        } catch {}
        onOpenBot(created.botId);
        notify({ message: "Personal Assistant enabled and ready to tag from personal tasks." });
      } else {
        if (existing && !existing.disabledAt) {
          await setBotDisabled(existing, true);
        }
        try {
          window.localStorage.setItem(ASSISTANT_PREF_KEY, "false");
        } catch {}
        notify({ message: "Personal Assistant paused." });
      }
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex items-center justify-between gap-2 border-t border-[var(--workbench-divider)] px-3 py-2">
      <div className="min-w-0">
        <Text size="caption" weight="medium">
          Personal assistant
        </Text>
        <Text size="micro" tone="muted">
          {enabled ? "Ready, tag @Personal Assistant" : "Off by default"}
        </Text>
      </div>
      <Switch checked={enabled} disabled={busy} onCheckedChange={(v) => void toggle(v)} />
    </div>
  );
}
