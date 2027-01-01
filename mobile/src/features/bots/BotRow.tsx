import type { SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import { botSummary, type BotConversation } from "@misty/agent-kit/bots/botConversations";
import { BotIcon, ChatRow, StateMark, type RowActions } from "@misty-ui/mobile";
import { shortTime } from "@/features/spaces/chats/time";
import { useBots } from "@/state/botStore";

type BotState = BotConversation["state"];

const faces = { waiting: "needs_you", working: "working", failed: "idle", idle: "idle" } as const;

/** What a Bot is doing, in its chat or for a group. */
export const useBotState = (bot?: SignedBotRecord): BotState =>
  useBots((state) => (bot ? botSummary(state.conversations, bot.id).state : "idle"));

/** A Bot's face, moving with what it does. */
export const BotFace = ({
  bot,
  state = "idle",
  size = 27,
}: {
  bot: Pick<SignedBotRecord, "id" | "avatar">;
  state?: BotState;
  size?: number;
}) => <BotIcon seed={bot.id} variant={bot.avatar || undefined} size={size} state={faces[state]} />;

const words = {
  waiting: "Waiting for you",
  working: "Working",
  failed: "Stuck",
  unread: "Something new",
} as const;

/** The one dot at a row's end. What it does goes before that something in it is new. */
function dotOf(state: BotState, unread: boolean) {
  const mark = state === "idle" ? (unread ? "unread" : undefined) : state;
  return mark && { end: <StateMark state={mark} />, hint: words[mark] };
}

const lastWords = (talk: BotConversation | undefined, otherwise: string) =>
  talk?.last_text ? `${talk.last_from === "you" ? "You: " : ""}${talk.last_text}` : otherwise;
const whenOf = (talk?: BotConversation) =>
  talk?.last_text ? shortTime(Date.parse(talk.last_at)) : undefined;

type RowProps = {
  /** It is open beside the list. */ active?: boolean;
  onPress: () => void;
  onLongPress?: () => void;
} & RowActions;

/** A Bot as someone to text: its face, its last words and one dot. */
export function BotRow({ bot, ...row }: { bot: SignedBotRecord } & RowProps) {
  const { chat, state, unread } = botSummary(
    useBots((all) => all.conversations),
    bot.id,
  );
  return (
    <ChatRow
      {...row}
      {...dotOf(state, unread)}
      face={<BotFace bot={bot} state={state} size={36} />}
      name={bot.name}
      line={lastWords(chat, bot.card.job || "Say hello.")}
      when={whenOf(chat)}
    />
  );
}
