import { useEffect, useState } from "react";
import { Repeat, X } from "lucide-react";
import {
  Button,
  ComposerStatusRow,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  IconButton,
  OptionSelect,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import type { ChatLoop } from "@misty/agent-kit/build/chats";
import { loopPace } from "@misty/agent-kit/composer/chatCommands";
import { createDeviceSettingMap } from "@shared/lib/deviceSettingMap";
import { errorText } from "@shared/lib/format";
import {
  endLoop,
  loopWords,
  openLoopDialog,
  startLoop,
  useChatLoop,
  useLoopDialog,
} from "./chatLoop";

// Which ended loop the person already saw, so its row goes away for good.
const seenEnds = createDeviceSettingMap<string>({
  scope: "agents.seen-loop-ends.v1",
  normalize: (stored) => (typeof stored === "string" ? stored : undefined),
});
const endOf = (loop: ChatLoop) => `${loop.until}:${loop.round}`;

const paces = [5, 10, 15, 30, 60, 120, 360, 720, 1440];
const hours = [1, 4, 8, 24, 72, 168];
const lasting = (count: number) =>
  count < 24
    ? `${count} hour${count === 1 ? "" : "s"}`
    : `${count / 24} day${count === 24 ? "" : "s"}`;

/** What this chat repeats, over its message box. The chat's computer goes on with it by itself. */
export function LoopBar({
  conversationId,
  hostId,
  working,
  canAct,
  onSend,
}: {
  conversationId: string;
  /** The chat's computer, when that isn't this one. */
  hostId?: string;
  working: boolean;
  canAct: boolean;
  /** Sends the first message of a loop in a chat that has none yet. */
  onSend(text: string): void;
}) {
  const loop = useChatLoop(conversationId, hostId, working);
  const seen = seenEnds.useEntry(conversationId);
  const [busy, setBusy] = useState(false);
  const running = loop?.state === "running" ? loop : null;
  const ended = loop?.state === "ended" && seen !== endOf(loop) ? loop : null;
  const stop = () => {
    setBusy(true);
    void endLoop(conversationId, hostId, running, onSend)
      .catch((cause: unknown) => notify({ tone: "error", message: errorText(cause) }))
      .finally(() => setBusy(false));
  };
  return (
    <>
      {running ? (
        <ComposerStatusRow
          icon={Repeat}
          label={`Repeats ${loopWords(running)}`}
          actions={
            canAct ? (
              <>
                <Button
                  size="sm"
                  variant="quiet"
                  disabled={busy}
                  onClick={() => openLoopDialog(conversationId)}
                >
                  Edit
                </Button>
                <Button size="sm" variant="quiet" disabled={busy} onClick={stop}>
                  Stop
                </Button>
              </>
            ) : null
          }
        >
          {running.prompt}
        </ComposerStatusRow>
      ) : ended ? (
        <ComposerStatusRow
          icon={Repeat}
          label="Loop ended"
          actions={
            <IconButton label="Dismiss" onClick={() => seenEnds.set(conversationId, endOf(ended))}>
              <X />
            </IconButton>
          }
        >
          {ended.why || ended.prompt}
        </ComposerStatusRow>
      ) : null}
      <LoopDialog
        conversationId={conversationId}
        hostId={hostId}
        loop={running}
        canAct={canAct}
        onSend={onSend}
      />
    </>
  );
}

function LoopDialog({
  conversationId,
  hostId,
  loop,
  canAct,
  onSend,
}: {
  conversationId: string;
  hostId?: string;
  loop: ChatLoop | null;
  canAct: boolean;
  onSend(text: string): void;
}) {
  const open = useLoopDialog((state) =>
    state.open?.conversationId === conversationId ? state.open : null,
  );
  const [prompt, setPrompt] = useState("");
  const [pace, setPace] = useState("");
  const [lasts, setLasts] = useState("24");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    if (!open) return;
    setPrompt(open.prompt || loop?.prompt || "");
    setPace(loop?.every_minutes ? String(loop.every_minutes) : "");
    setLasts(loop ? "" : "24");
    setError("");
    // The loop may be read again while the dialog is open, and must not undo what was typed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  const close = () => useLoopDialog.setState({ open: null });
  const current = Number(pace);
  const choices =
    current && !paces.includes(current) ? [...paces, current].sort((a, b) => a - b) : paces;
  const start = () => {
    const words = prompt.trim();
    if (!words || busy) return;
    setBusy(true);
    setError("");
    const until = lasts
      ? Math.floor(Date.now() / 1000) + Number(lasts) * 3600
      : (loop?.until ?? null);
    void startLoop(
      conversationId,
      hostId,
      { prompt: words, every_minutes: current || null, until },
      onSend,
    )
      .then(
        () => {
          open?.started?.();
          close();
        },
        (cause: unknown) => setError(errorText(cause)),
      )
      .finally(() => setBusy(false));
  };
  return (
    <Dialog open={Boolean(open)} onOpenChange={(next) => (next ? undefined : close())}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Repeat a prompt</DialogTitle>
          <DialogDescription>
            The chat’s computer goes on with it, also with no window open.
          </DialogDescription>
        </DialogHeader>
        <DialogBody className="grid gap-3">
          <Textarea
            aria-label="Prompt"
            value={prompt}
            rows={3}
            disabled={busy}
            placeholder="What should the agent do each time?"
            onChange={(event) => setPrompt(event.target.value)}
          />
          <Field label="How often">
            <OptionSelect
              value={pace}
              disabled={busy}
              onValueChange={setPace}
              options={[
                { value: "", label: "The agent decides when" },
                ...choices.map((minutes) => {
                  const words = loopPace(minutes);
                  return {
                    value: String(minutes),
                    label: words[0]!.toUpperCase() + words.slice(1),
                  };
                }),
              ]}
            />
          </Field>
          <Field label="For how long">
            <OptionSelect
              value={lasts}
              disabled={busy}
              onValueChange={setLasts}
              options={[
                ...(loop ? [{ value: "", label: "Until its current end" }] : []),
                ...hours.map((count) => ({
                  value: String(count),
                  label: `For ${lasting(count)}`,
                })),
              ]}
            />
          </Field>
          <FieldError message={error} />
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" disabled={busy || !canAct || !prompt.trim()} onClick={start}>
            {loop ? "Change loop" : "Start loop"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
