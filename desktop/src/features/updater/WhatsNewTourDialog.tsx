import { useEffect, useState } from "react";
import { ArrowLeft, ArrowRight, Bot, Megaphone } from "lucide-react";
import {
  Badge,
  BotIcon,
  Button,
  ChoiceGroup,
  CodeText,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Pressable,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import { create } from "zustand";
import { requestOpenRoute } from "@/shared/lib/openRoute";

const TOUR_SEEN_KEY = "misty.whatsNewTour.seenVersion.v1";

interface TourStore {
  open: boolean;
  setOpen(open: boolean): void;
}

const useWhatsNewTourStore = create<TourStore>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

export function openWhatsNewTourDialog() {
  useWhatsNewTourStore.getState().setOpen(true);
}

const SLIDES = [
  {
    id: "bots",
    badge: "Bots",
    title: "Bots that keep working while you’re away",
    body: "Give each Bot a custom mascot, one continuous chat that never ends, schedules, app-event triggers, and an optional isolated Linux computer of its own.",
  },
  {
    id: "compare",
    badge: "Before & After",
    title: "Focused bubbles instead of noisy tool logs",
    body: "Bot chats now default to clean message bubbles with folded tool steps, emoji reactions, clickable reply quotes, and one-click next-step buttons — toggle the eye switch anytime for the full detailed trace.",
  },
  {
    id: "maker",
    badge: "Quick Bot Maker",
    title: "Spin up your first Bot in seconds",
    body: "Pick a goal below and jump straight into creating a signed Bot with its own schedule and computer.",
  },
  {
    id: "ecosystem",
    badge: "Tools & Voice",
    title: "47 MCP services, voice calls, and multi-computer sync",
    body: "Connect remote MCP services, approve agent proposals and local-only secrets safely, review skill edits with version history, call any agent by voice, and sync non-secret settings across your computers.",
  },
] as const;

export function WhatsNewTourDialog() {
  const open = useWhatsNewTourStore((s) => s.open);
  const setOpen = useWhatsNewTourStore((s) => s.setOpen);
  const [step, setStep] = useState(0);
  const [compareMode, setCompareMode] = useState<"before" | "after">("after");
  const [botIdea, setBotIdea] = useState("Review open PRs every weekday morning at 9 AM");

  useEffect(() => {
    if (!open) return;
    const onKey = (ev: KeyboardEvent) => {
      const target = ev.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable ||
          Boolean(target.closest('input, textarea, select, [contenteditable="true"]')))
      ) {
        return;
      }
      if (ev.key === "ArrowRight") setStep((s) => Math.min(SLIDES.length - 1, s + 1));
      if (ev.key === "ArrowLeft") setStep((s) => Math.max(0, s - 1));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  if (!open) return null;

  const slide = SLIDES[step]!;
  const isLast = step === SLIDES.length - 1;

  const finish = () => {
    try {
      window.localStorage.setItem(TOUR_SEEN_KEY, "2.0");
    } catch {}
    setOpen(false);
    setStep(0);
  };

  const launchBotMaker = () => {
    const idea = botIdea.trim();
    finish();
    const params = new URLSearchParams({ new: "1" });
    if (idea) params.set("seed_job", idea);
    requestOpenRoute(`/bots?${params.toString()}`);
    notify({ message: `Ready to create Bot: "${idea || "New Bot"}"` });
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && finish()}>
      <DialogContent size="lg">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <Megaphone className="text-tone-blue" aria-hidden="true" />
            <DialogTitle>What’s new in Misty</DialogTitle>
            <Badge tone="blue">{slide.badge}</Badge>
          </div>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div key={slide.id} className="flex flex-col gap-3 transition-opacity duration-200">
            <Text size="title" weight="medium">
              {slide.title}
            </Text>
            <Text size="meta" tone="muted" wrap>
              {slide.body}
            </Text>

            {slide.id === "bots" ? (
              <Surface tone="faint" radius="lg" className="flex items-center gap-4 p-4">
                <BotIcon
                  state="working"
                  seed="tour-bot"
                  variant="mascot:squircle:2e7cf6:glasses:antenna"
                  className="size-12 shrink-0"
                />
                <div className="flex flex-col gap-1">
                  <Text size="meta" weight="medium">
                    Mascot Studio + Results Dashboard
                  </Text>
                  <Text size="caption" tone="muted" wrap>
                    Customize shapes, colors, eyewear, and accessories, sleep &amp; wake its
                    isolated Linux VM, and track delivered work, revisions, defects, and cost.
                  </Text>
                </div>
              </Surface>
            ) : null}

            {slide.id === "compare" ? (
              <div className="flex flex-col gap-2">
                <ChoiceGroup<"before" | "after">
                  label="Compare old and new chat view"
                  size="sm"
                  value={compareMode}
                  onChange={setCompareMode}
                  options={[
                    { value: "before", label: "Before (raw tool log)" },
                    { value: "after", label: "After (focused bubbles)" },
                  ]}
                />
                <Surface tone="faint" radius="md" className="flex flex-col gap-2 p-3">
                  {compareMode === "before" ? (
                    <CodeText size="micro" tone="muted">
                      {`[tool_call] git.status { dir: "/repo" } -> 14 files\n[tool_call] shell.exec "npm run lint" -> exit 0 (218 lines)\n[tool_call] files.read "src/app.ts" -> 420 lines\nAssistant: Everything passed. Should I open a draft PR?`}
                    </CodeText>
                  ) : (
                    <div className="flex flex-col gap-2">
                      <div className="self-start rounded-2xl border border-[var(--workbench-divider)] bg-[var(--workbench-background)] px-3 py-2">
                        <div className="mb-1 flex items-center gap-1.5">
                          <Badge>3 tool steps folded</Badge>
                        </div>
                        <Text size="caption">
                          Everything passed cleanly. Want me to open a draft PR?
                        </Text>
                        <div className="mt-2 flex flex-wrap gap-1.5">
                          <Badge tone="blue">Open draft PR →</Badge>
                          <Badge>Show diff summary →</Badge>
                          <Text size="caption">👍</Text>
                        </div>
                      </div>
                    </div>
                  )}
                </Surface>
              </div>
            ) : null}

            {slide.id === "maker" ? (
              <Surface tone="faint" radius="lg" className="flex flex-col gap-2.5 p-4">
                <Text size="caption" weight="medium">
                  Describe a Bot you want Misty to run
                </Text>
                <Input
                  value={botIdea}
                  onChange={(e) => setBotIdea(e.target.value)}
                  placeholder="e.g. Watch release notes and summarize breaking changes every Friday"
                />
                <div className="flex flex-wrap gap-1.5">
                  {[
                    "Morning brief from calendar & tasks",
                    "Nightly security & dependency audit",
                    "Triage new Space issues",
                  ].map((preset) => (
                    <Button
                      key={preset}
                      size="sm"
                      variant="quiet"
                      onClick={() => setBotIdea(preset)}
                    >
                      {preset}
                    </Button>
                  ))}
                </div>
                <div className="flex justify-end">
                  <Button size="sm" variant="primary" icon={Bot} onClick={launchBotMaker}>
                    Open Bot maker
                  </Button>
                </div>
              </Surface>
            ) : null}

            {slide.id === "ecosystem" ? (
              <div className="grid grid-cols-2 gap-2.5">
                <Surface tone="faint" radius="md" className="p-3">
                  <Text size="caption" weight="medium">
                    Voice calls &amp; approvals
                  </Text>
                  <Text size="caption" tone="muted" wrap>
                    Click the phone icon in any thread or Bot chat for live speech, captions, and
                    voice approvals.
                  </Text>
                </Surface>
                <Surface tone="faint" radius="md" className="p-3">
                  <Text size="caption" weight="medium">
                    Local-only secrets
                  </Text>
                  <Text size="caption" tone="muted" wrap>
                    Secrets stay sealed on each computer with versions, rotation, and domain limits.
                  </Text>
                </Surface>
              </div>
            ) : null}
          </div>

          <div className="flex items-center justify-center gap-1.5 pt-1">
            {SLIDES.map((s, idx) => (
              <Pressable
                key={s.id}
                aria-label={`Step ${idx + 1}: ${s.badge}`}
                onClick={() => setStep(idx)}
                className={`h-2 rounded-full transition-all ${
                  idx === step
                    ? "w-6 bg-tone-blue"
                    : "w-2 bg-[var(--workbench-divider)] hover:opacity-70"
                }`}
              />
            ))}
          </div>
        </DialogBody>
        <DialogFooter
          start={
            <Text size="caption" tone="muted">
              {step + 1} / {SLIDES.length}
            </Text>
          }
        >
          {step > 0 ? (
            <Button variant="secondary" icon={ArrowLeft} onClick={() => setStep((s) => s - 1)}>
              Back
            </Button>
          ) : (
            <Button variant="quiet" onClick={finish}>
              Skip
            </Button>
          )}
          {isLast ? (
            <Button variant="primary" onClick={finish}>
              Get started
            </Button>
          ) : (
            <Button variant="primary" icon={ArrowRight} onClick={() => setStep((s) => s + 1)}>
              Next
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
