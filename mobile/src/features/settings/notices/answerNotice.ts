import { turnIsOver } from "@misty/agent-kit/conversation/savedTurns";
import type { Question } from "@misty/agent-kit/turns/turnItemTypes";
import { approvalChoices } from "@misty-ui/mobile";
import { useAccount } from "@/state/accountStore";
import { reasonOf } from "@/state/reason";
import { useStore } from "@/state/store";
import { readTurn } from "@/state/turnReading";
import { textOfUnsent, useUnsent } from "@/state/unsentStore";
import { onNoticeAnswered, type NoticeAnswer, type NoticeSaid } from "../../../../modules/notices";

const text = (value: unknown) => (typeof value === "string" ? value : "");
/** About what a phone shows of a notification that is opened up. */
const FITS = 600;
const clipped = (words: string) =>
  words.length > FITS ? `${words.slice(0, FITS).trimEnd()}…` : words;
/** What the agent asks. It can be answered on the notification only when all of it is there to read. */
const askedThere = (title: string, words: string): NoticeSaid =>
  words.length > FITS
    ? { title, body: `${clipped(words)}\nOpen the chat to read the rest and answer.` }
    : { title, body: words, shown: true };
const LATE = "It was answered already, or the agent went on. Nothing was sent.";

/** What was typed, as an answer to a question. An option can be named by its number or its words. */
function answerTo(question: Question, typed: string): string | string[] {
  const picked = question.options.find(
    (option, at) => typed === String(at + 1) || typed.toLowerCase() === option.label.toLowerCase(),
  );
  if (!picked && !question.freeText)
    throw new Error("Only one of its own answers counts. Open the chat to pick one.");
  const answer = picked?.label ?? typed;
  return question.multiple ? [answer] : answer;
}

async function carryOut({
  action,
  notice,
  text: typed,
}: NoticeAnswer): Promise<NoticeSaid | undefined> {
  const told = (notice ?? {}) as Record<string, unknown>;
  const [id, turnId, requestId, ask] = [
    text(told.conversation),
    text(told.turn),
    text(told.request),
    text(told.ask),
  ];
  const { account, stop, unconfirmed } = useAccount.getState();
  if (!account || unconfirmed || (stop && stop !== "unreachable"))
    throw new Error("Open Misty and sign in first.");
  if (!id || !turnId) throw new Error("Open the chat to answer.");
  const store = useStore.getState();
  const find = () => useStore.getState().conversations.find((item) => item.id === id);
  // The account that is open may be another than the one the notification was for, and it knows no such chat.
  if (!find() || !find()?.device_id) await store.loadAll();
  if (!find()) throw new Error(useStore.getState().problem ?? "This account has no such chat.");

  const reply = typed?.trim() ?? "";
  if (action === "reply" && !reply) throw new Error("There was nothing in it.");
  if (action === "reply" && ask === "reply") {
    await store.send(id, { text: reply });
    const waits = useUnsent
      .getState()
      .items.some(
        (item) => item.conversationId === id && !item.removed && textOfUnsent(item) === reply,
      );
    return waits
      ? { title: "Your reply isn’t sent yet", body: "Misty sends it once it can reach the server." }
      : undefined;
  }

  // Whether a computer can be reached changes, and the request may have been answered elsewhere.
  await Promise.all([store.loadAll(), store.load(id)]);
  const chat = find();
  if (chat?.problem) throw new Error(chat.problem);
  const turn = chat?.turns.find((item) => item.run.id === turnId);
  if (!turn) throw new Error("Open the chat to answer.");
  const reading = readTurn(turn);
  if (!reading.view) throw new Error("Open the chat to answer.");
  const approval = reading.view.approvals.find((item) => item.requestId === requestId);
  const question = reading.view.questions.find((item) => item.requestId === requestId);
  const asked = question?.questions.length === 1 ? question.questions[0] : undefined;

  if (action === "show") {
    if (ask === "reply")
      return {
        title: chat?.title || "An agent finished",
        body: clipped(reading.answer || reading.line),
        shown: true,
      };
    if (turnIsOver(turn.status) || !(approval || asked))
      return { title: "It’s no longer waiting", body: LATE.replace(" Nothing was sent.", "") };
    const title = chat?.title || "An agent needs you";
    if (approval)
      return askedThere(
        title,
        [approval.prompt, approval.reason, ...approvalChoices(approval.options).warnings.keys()]
          .filter(Boolean)
          .join("\n"),
      );
    return askedThere(
      title,
      [
        asked?.question,
        ...(asked?.options ?? []).map((option, at) => `${at + 1}. ${option.label}`),
      ].join("\n"),
    );
  }

  if (turnIsOver(turn.status)) throw new Error(LATE);
  if (action === "reply") {
    if (!asked) throw new Error(LATE);
    await store.answer(id, turnId, requestId, {
      kind: "input",
      answer: { [asked.question]: answerTo(asked, reply) },
    });
    return;
  }
  if (!approval) throw new Error(LATE);
  await store.answer(id, turnId, requestId, {
    kind: "approval",
    answer: { decision: action === "allow" ? "allow_once" : "deny" },
  });
}

/** Lets the person answer an agent on the notification itself. The computer refuses an answer to a request that is gone. */
export const answerFromNotices = () =>
  onNoticeAnswered((answer) =>
    carryOut(answer).catch((reason): NoticeSaid => ({
      title: answer.action === "show" ? "Misty couldn’t load it" : "Your answer wasn’t sent",
      body: reasonOf(reason),
    })),
  );
