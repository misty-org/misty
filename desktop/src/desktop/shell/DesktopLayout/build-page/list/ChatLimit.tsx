import { useCallback, useEffect, useRef, useState } from "react";
import { CirclePause } from "lucide-react";
import { create } from "zustand";
import {
  Button,
  ComposerStatusRow,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  Text,
} from "@misty-ui/desktop";
import { chatWork, setChatLimit, type ChatLimit, type ChatWork } from "@misty/work/build/chats";
import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { failureText } from "@/desktop/shell/DesktopLayout/build-page/worktrees";
import { chatHost, lookAtChat, useChatFacts } from "./chatFacts";

const SAVE_AFTER_MS = 700;

const useLimitDialog = create<{ thread: BuildThread | null }>(() => ({ thread: null }));

export const openChatLimit = (thread: BuildThread) => useLimitDialog.setState({ thread });

const tokenWords = (tokens: number) => tokens.toLocaleString();
const moneyWords = (dollars: number) =>
  dollars.toLocaleString(undefined, { style: "currency", currency: "USD" });

/** How much one chat may use. Mounted once in a window. */
export function ChatLimitDialog() {
  const thread = useLimitDialog((state) => state.thread);
  return (
    <Dialog
      open={thread !== null}
      onOpenChange={(open) => !open && useLimitDialog.setState({ thread: null })}
    >
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Limit for this chat</DialogTitle>
          <DialogDescription>
            At the limit the chat pauses. It goes on when you raise the limit.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>{thread ? <LimitFields key={thread.id} thread={thread} /> : null}</DialogBody>
      </DialogContent>
    </Dialog>
  );
}

/** The number a person typed, `null` for an empty field, and undefined for anything else. */
function amount(text: string, whole: boolean): number | null | undefined {
  const plain = text.replace(/[\s,$]/g, "");
  if (!plain) return null;
  const number = Number(plain);
  if (!Number.isFinite(number) || number <= 0) return undefined;
  return whole && !Number.isInteger(number) ? undefined : number;
}

function LimitFields({ thread }: { thread: BuildThread }) {
  const currentDeviceId = useCurrentDeviceId();
  const host = chatHost(thread, currentDeviceId);
  const [work, setWork] = useState<ChatWork | null>(null);
  const [tokens, setTokens] = useState("");
  const [cost, setCost] = useState("");
  const [error, setError] = useState("");
  const unsaved = useRef<ChatLimit | null>(null);

  useEffect(() => {
    if (host === undefined) {
      setError("The computer this chat works on is offline.");
      return;
    }
    let stopped = false;
    chatWork(thread.id, host).then(
      (now) => {
        if (stopped) return;
        setWork(now);
        setTokens(now.limit.tokens === null ? "" : String(now.limit.tokens));
        setCost(now.limit.cost_usd === null ? "" : String(now.limit.cost_usd));
      },
      (cause: unknown) => !stopped && setError(failureText(cause)),
    );
    return () => {
      stopped = true;
    };
  }, [host, thread.id]);

  const save = useCallback(async () => {
    const limit = unsaved.current;
    if (!limit || host === undefined) return;
    unsaved.current = null;
    try {
      setWork(await setChatLimit(thread.id, limit, host));
      setError("");
      void lookAtChat(thread.id, host);
    } catch (cause) {
      setError(failureText(cause));
    }
  }, [host, thread.id]);

  const change = (nextTokens: string, nextCost: string) => {
    setTokens(nextTokens);
    setCost(nextCost);
    const some = amount(nextTokens, true);
    const money = amount(nextCost, false);
    unsaved.current = null;
    if (some === undefined || money === undefined) {
      setError(
        some === undefined ? "Give a whole number of tokens." : "Give an amount in dollars.",
      );
      return;
    }
    setError("");
    unsaved.current = { tokens: some, cost_usd: work?.tells_cost ? money : null };
  };

  useEffect(() => {
    if (!unsaved.current) return;
    const timer = setTimeout(() => void save(), SAVE_AFTER_MS);
    return () => clearTimeout(timer);
  }, [cost, save, tokens]);
  // Closing the dialog right after typing keeps the limit too.
  useEffect(() => () => void save(), [save]);

  const used = work
    ? [
        `${tokenWords(work.spent.tokens)} tokens`,
        ...(work.spent.cost_usd === null ? [] : [moneyWords(work.spent.cost_usd)]),
      ].join(" and ")
    : "";

  return (
    <div className="flex flex-col gap-3">
      <Field label="Tokens" hint="Leave it empty for no limit." error={error || undefined}>
        <Input
          inputMode="numeric"
          value={tokens}
          disabled={!work}
          onChange={(event) => change(event.target.value, cost)}
          onBlur={() => void save()}
        />
      </Field>
      {work?.tells_cost ? (
        <Field label="US dollars">
          <Input
            inputMode="decimal"
            value={cost}
            onChange={(event) => change(tokens, event.target.value)}
            onBlur={() => void save()}
          />
        </Field>
      ) : null}
      {work ? (
        <Text size="meta" tone="muted" wrap>
          {`Used so far: ${used}.`}
          {work.tells_cost ? "" : " This chat's agent doesn't say what it costs."}
        </Text>
      ) : null}
    </div>
  );
}

/**
 * Says over the message box that the chat is at its limit. `onGoOn` is called once when the limit was raised, with what
 * it said while the chat was paused, so what waited in this window can go on. The chat's computer sees to its own.
 */
export function ChatLimitBar({
  thread,
  onGoOn,
}: {
  thread: BuildThread;
  onGoOn(why: string): void;
}) {
  const paused = useChatFacts((state) => state.work[thread.id]?.paused ?? null);
  const before = useRef(paused);
  const goOn = useRef(onGoOn);
  useEffect(() => {
    goOn.current = onGoOn;
  }, [onGoOn]);
  useEffect(() => {
    const why = before.current;
    before.current = paused;
    if (why && !paused) goOn.current(why);
  }, [paused]);

  if (!paused) return null;
  return (
    <ComposerStatusRow
      icon={CirclePause}
      label="Paused"
      actions={
        <Button size="sm" variant="quiet" onClick={() => openChatLimit(thread)}>
          Change limit
        </Button>
      }
    >
      {paused}
    </ComposerStatusRow>
  );
}
