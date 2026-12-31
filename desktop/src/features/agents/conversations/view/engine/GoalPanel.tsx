import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, ChevronRight, Pause, Pencil, Play, Target, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  Input,
  Pressable,
  RowTools,
  Surface,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { errorText } from "@/shared/lib/format";
import {
  formatDuration,
  formatTokenCount,
  goalSeconds,
  goalStatusLabel,
  goalStatusTone,
  onGoalCommand,
  openGoalDialog,
  useGoalDialogStore,
} from "./goalCommands";
import { goalSource, type GoalView } from "./goalSource";

const tellError = (message: string) => notify({ tone: "error", message });

/** How often a goal is read again where nothing says it changed. */
const readEveryMs = 5_000;

/** The goal a chat works toward, over its message box. It looks the same whichever agent it has. */
export function GoalPanel({
  conversationId,
  engine,
  hostId,
  working,
  canAct,
  onSend,
}: {
  conversationId: string;
  engine?: string;
  /** The chat's computer, when that isn't this one. */
  hostId?: string;
  working: boolean;
  canAct: boolean;
  /** Sends the first message of a goal in a chat with nothing under way. */
  onSend(text: string): void;
}) {
  const source = useMemo(
    () => (engine ? goalSource(conversationId, engine, hostId) : undefined),
    [conversationId, engine, hostId],
  );
  const [goal, setGoal] = useState<GoalView | null>(null);
  const [expanded, setExpanded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));
  const [draftObjective, setDraftObjective] = useState("");
  const [draftBudget, setDraftBudget] = useState("");
  const [formError, setFormError] = useState("");
  const newest = useRef(0);
  const dialogOpen = useGoalDialogStore((state) => state.openFor === conversationId);

  const read = useCallback(
    async (refresh = false) => {
      if (!source) return;
      const mine = ++newest.current;
      try {
        const next = await source.read(refresh);
        if (mine === newest.current) setGoal(next);
      } catch {
        // The computer can't be asked right now. What it said last stays.
      }
    },
    [source],
  );

  useEffect(() => {
    setGoal(null);
    if (!source) return;
    void read(true);
    const stop = source.follow(() => void read());
    const stopCommands = onGoalCommand(conversationId, () => void read());
    return () => {
      newest.current += 1;
      stop();
      stopCommands();
    };
  }, [conversationId, read, source]);

  const status = goal?.status;
  const moving = working || status === "active" || status === "waiting";
  useEffect(() => {
    // A turn that starts or ends moves the goal, so it is read then too.
    void read();
    if (!moving) return;
    const timer = window.setInterval(() => void read(), readEveryMs);
    return () => window.clearInterval(timer);
  }, [moving, read, working]);

  // An agent that wasn't running when its goal was set hears of it in its first turn.
  const untold = goal?.untold && status === "active" ? goal : undefined;
  const told = useRef("");
  useEffect(() => {
    if (!source || !untold || !working || told.current === untold.objective) return;
    told.current = untold.objective;
    void source
      .set(untold.objective, untold.tokenBudget)
      .then(() => read(true))
      .catch(() => undefined);
  }, [read, source, untold, working]);

  const counting = Boolean(goal?.countedAt);
  useEffect(() => {
    if (!counting) return;
    const tick = () => setNowSec(Math.floor(Date.now() / 1000));
    tick();
    const timer = window.setInterval(tick, 1000);
    return () => window.clearInterval(timer);
  }, [counting]);

  const objective = goal?.objective ?? "";
  const budget = goal?.tokenBudget ?? null;
  useEffect(() => {
    if (!dialogOpen) return;
    setDraftObjective(objective);
    setDraftBudget(budget ? String(budget) : "");
    setFormError("");
  }, [budget, dialogOpen, objective]);

  if (!source) return null;

  const tokens = goal
    ? goal.tokenBudget !== null
      ? `${formatTokenCount(goal.tokensUsed)} of ${formatTokenCount(goal.tokenBudget)} tokens`
      : `${formatTokenCount(goal.tokensUsed)} tokens`
    : "";
  const usageLine = goal ? `${tokens}, ${formatDuration(goalSeconds(goal, nowSec))}` : "";
  const closeDialog = () => useGoalDialogStore.getState().close();

  const act = async (work: () => Promise<void>, failed: (words: string) => void = tellError) => {
    if (busy) return;
    setBusy(true);
    // An answer to an earlier read must not undo what is changed now.
    newest.current += 1;
    try {
      await work();
    } catch (cause) {
      failed(errorText(cause));
    } finally {
      setBusy(false);
    }
  };
  const pause = () => act(async () => setGoal(await source.pause()));
  const resume = () => act(async () => setGoal(await source.resume()));
  const clear = () =>
    act(async () => {
      const { objective: words, tokenBudget, status: before } = goal!;
      await source.clear();
      setGoal(null);
      setExpanded(false);
      notify({
        message: "Goal cleared",
        action: {
          label: "Undo",
          onSelect: () =>
            void act(async () => {
              const result = await source.set(words, tokenBudget);
              // A goal that rested comes back resting, and starts nothing.
              const rested = before !== "active" && before !== "waiting";
              setGoal(rested ? await source.pause() : result.goal);
              if (!rested && result.first) onSend(result.first);
            }),
        },
      });
    });
  const set = () => {
    const words = draftObjective.trim();
    const asked = draftBudget.trim();
    const tokenBudget = asked ? Number(asked) : null;
    if (!words) return;
    if (tokenBudget !== null && (!Number.isInteger(tokenBudget) || tokenBudget <= 0)) {
      setFormError("The token budget must be a whole number above zero.");
      return;
    }
    setFormError("");
    void act(async () => {
      const result = await source.set(words, tokenBudget);
      setGoal(result.goal);
      closeDialog();
      if (result.first) onSend(result.first);
    }, setFormError);
  };

  const canPause = status === "active" || status === "waiting";
  const canResume =
    status === "paused" || status === "blocked" || status === "usage" || status === "budget";

  return (
    <>
      {goal ? (
        <Surface
          tone="card"
          edge="hairline"
          radius="lg"
          state={goal.status === "active" ? "working" : undefined}
          className="grid gap-2 px-3 py-2"
          data-slot="goal-panel"
          data-goal-status={goal.status}
        >
          <div className="flex min-w-0 items-center gap-2">
            <Pressable
              className="flex min-w-0 flex-1 items-center gap-2 text-left"
              aria-expanded={expanded}
              onClick={() => setExpanded((open) => !open)}
            >
              <Text bare tone="muted" className="flex shrink-0 items-center">
                {expanded ? (
                  <ChevronDown aria-hidden="true" />
                ) : (
                  <ChevronRight aria-hidden="true" />
                )}
              </Text>
              <Text
                bare
                tone={
                  goal.status === "active"
                    ? "working"
                    : goal.status === "complete"
                      ? "done"
                      : "muted"
                }
                className="flex shrink-0 items-center"
              >
                <Target aria-hidden="true" />
              </Text>
              <Text size="control" weight="medium" tone="bright" className="shrink-0">
                Goal
              </Text>
              <Badge tone={goalStatusTone[goal.status]}>{goalStatusLabel[goal.status]}</Badge>
              <Text size="meta" tone="muted" className="min-w-0 flex-1">
                {goal.objective}
              </Text>
            </Pressable>
            <Text size="caption" tone="muted" className="shrink-0 tabular-nums">
              {usageLine}
            </Text>
          </div>

          {expanded ? (
            <div className="grid gap-2 pl-6">
              <Text wrap size="body" tone="default" className="m-0">
                {goal.objective}
              </Text>
              {goal.why ? (
                <Text wrap size="meta" tone="muted" className="m-0">
                  {goal.why}
                </Text>
              ) : null}
              <div className="flex min-w-0 items-center justify-between gap-2">
                <Text size="meta" tone="muted" className="tabular-nums">
                  {usageLine}
                </Text>
                {canAct ? (
                  <RowTools reveal="always">
                    {canPause ? (
                      <Button
                        variant="secondary"
                        size="sm"
                        icon={Pause}
                        disabled={busy}
                        onClick={() => void pause()}
                      >
                        Pause
                      </Button>
                    ) : null}
                    {canResume ? (
                      <Button
                        variant="secondary"
                        size="sm"
                        icon={Play}
                        disabled={busy}
                        onClick={() => void resume()}
                      >
                        Resume
                      </Button>
                    ) : null}
                    {status !== "complete" ? (
                      <Button
                        variant="quiet"
                        size="sm"
                        icon={Pencil}
                        disabled={busy}
                        onClick={() => openGoalDialog(conversationId)}
                      >
                        Edit
                      </Button>
                    ) : null}
                    <Button
                      variant="quiet"
                      size="sm"
                      icon={Trash2}
                      disabled={busy}
                      onClick={() => void clear()}
                    >
                      Clear
                    </Button>
                  </RowTools>
                ) : null}
              </div>
            </div>
          ) : null}
        </Surface>
      ) : null}

      <Dialog open={dialogOpen} onOpenChange={(next) => (!next ? closeDialog() : undefined)}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>{goal ? "Edit goal" : "Set goal"}</DialogTitle>
            <DialogDescription>
              The agent keeps working toward this until it is done, or you pause or clear it.
            </DialogDescription>
          </DialogHeader>
          <DialogBody className="grid gap-3">
            <Textarea
              aria-label="Goal"
              value={draftObjective}
              disabled={busy}
              rows={3}
              placeholder="What should be true when the work is done?"
              onChange={(event) => {
                setDraftObjective(event.target.value);
                if (formError) setFormError("");
              }}
            />
            <Input
              aria-label="Token budget"
              type="number"
              min={1}
              value={draftBudget}
              disabled={busy}
              placeholder="Optional token budget"
              onChange={(event) => {
                setDraftBudget(event.target.value);
                if (formError) setFormError("");
              }}
            />
            {formError ? <FieldError message={formError} /> : null}
          </DialogBody>
          <DialogFooter>
            <Button
              variant="primary"
              disabled={busy || !canAct || !draftObjective.trim()}
              onClick={set}
            >
              Set goal
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
