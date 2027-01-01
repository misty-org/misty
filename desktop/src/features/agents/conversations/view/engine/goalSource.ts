import { followBuild } from "@api/native/build";
import {
  codexGoalClear,
  codexGoalGet,
  codexGoalPause,
  codexGoalResume,
  codexGoalSet,
  onCodexGoalUpdated,
  type CodexGoalRecord,
  type CodexGoalStatus,
} from "@api/native/codexGoals";
import {
  clearGoal,
  goalState,
  pauseGoal,
  resumeGoal,
  setGoal,
  type ChatGoal,
  type ChatGoalState,
} from "@misty/agent-kit/build/chats";

export type GoalStatus =
  | "active"
  | "waiting"
  | "paused"
  | "blocked"
  | "usage"
  | "budget"
  | "complete"
  | "unknown";

/** A chat's goal, whether its agent keeps goals itself or Misty does. */
export interface GoalView {
  objective: string;
  status: GoalStatus;
  /** Why it waits, stopped or is held back. */
  why: string;
  tokenBudget: number | null;
  tokensUsed: number;
  seconds: number;
  /** While time runs, when `seconds` was right. In seconds since 1970. */
  countedAt?: number;
  /** The agent's own goal that it hasn't heard of yet, because it isn't running. */
  untold?: boolean;
}

export interface GoalSource {
  read(refresh: boolean): Promise<GoalView | null>;
  /** `first` is what to send when the chat has nothing under way that would pick the goal up. */
  set(
    objective: string,
    tokenBudget: number | null,
  ): Promise<{ goal: GoalView | null; first: string | null }>;
  pause(): Promise<GoalView | null>;
  resume(): Promise<GoalView | null>;
  clear(): Promise<void>;
  follow(changed: () => void): () => void;
}

const nowSeconds = () => Math.floor(Date.now() / 1000);

const codexStatus: Record<CodexGoalStatus, GoalStatus> = {
  active: "active",
  paused: "paused",
  blocked: "blocked",
  usageLimited: "usage",
  budgetLimited: "budget",
  complete: "complete",
  unknown: "unknown",
};

const fromCodex = (record: CodexGoalRecord): GoalView => ({
  objective: record.objective,
  status: codexStatus[record.status],
  why: "",
  tokenBudget: record.tokenBudget,
  tokensUsed: record.tokensUsed,
  seconds: record.timeUsedSeconds,
  countedAt:
    record.status === "active"
      ? record.updatedAt > 0
        ? record.updatedAt
        : (record.startedAt ?? nowSeconds())
      : undefined,
  untold: record.syncedWithCodex === false,
});

/** Codex keeps goals itself, on this computer. */
const codexGoals = (conversation: string): GoalSource => ({
  read: async (refresh) => {
    const record = await codexGoalGet(conversation, refresh);
    return record && fromCodex(record);
  },
  set: async (objective, tokenBudget) => {
    const before = await codexGoalGet(conversation).catch(() => null);
    const record = await codexGoalSet(conversation, objective, tokenBudget);
    const starts = record.syncedWithCodex === false && !before;
    return { goal: fromCodex(record), first: starts ? objective : null };
  },
  pause: async () => fromCodex(await codexGoalPause(conversation)),
  resume: async () => fromCodex(await codexGoalResume(conversation)),
  clear: () => codexGoalClear(conversation),
  follow: (changed) =>
    onCodexGoalUpdated((event) => {
      if (event.conversationId === conversation) changed();
    }),
});

const mistyStatus: Record<ChatGoalState, GoalStatus> = {
  active: "active",
  paused: "paused",
  reached: "complete",
  blocked: "blocked",
  used_up: "budget",
};

const fromMisty = (goal: ChatGoal): GoalView => {
  const status = goal.state === "active" && goal.waiting ? "waiting" : mistyStatus[goal.state];
  return {
    objective: goal.objective,
    status: status ?? "unknown",
    why: goal.why ?? "",
    tokenBudget: goal.token_budget,
    tokensUsed: goal.tokens,
    seconds: goal.seconds,
    countedAt: status === "active" ? nowSeconds() : undefined,
  };
};

/** Goals Misty keeps for every other agent, in the background program of the chat's computer. */
const mistyGoals = (conversation: string, hostId?: string): GoalSource => ({
  read: async () => {
    const goal = await goalState(conversation, hostId);
    return goal && fromMisty(goal);
  },
  set: async (objective, tokenBudget) => {
    const work = await setGoal(conversation, { objective, token_budget: tokenBudget }, hostId);
    return { goal: work.goal && fromMisty(work.goal), first: work.first_message };
  },
  pause: async () => {
    const { goal } = await pauseGoal(conversation, hostId);
    return goal && fromMisty(goal);
  },
  resume: async () => {
    const { goal } = await resumeGoal(conversation, hostId);
    return goal && fromMisty(goal);
  },
  clear: async () => {
    await clearGoal(conversation, hostId);
  },
  follow: (changed) => followChatWork(conversation, changed),
});

/** Says when what Misty does by itself in a chat of this computer changed. */
export function followChatWork(conversation: string, changed: () => void): () => void {
  let stopped = false;
  let stop: (() => void) | undefined;
  void followBuild("chats", (event) => {
    if (event.type === "state" && event.conversation === conversation) changed();
  })
    .then((unlisten) => {
      if (stopped) unlisten();
      else stop = unlisten;
    })
    .catch(() => undefined);
  return () => {
    stopped = true;
    stop?.();
  };
}

/** Who keeps the goal of this chat. Only one of them ever does. */
export const goalSource = (conversation: string, engine: string, hostId?: string): GoalSource =>
  engine === "codex" && !hostId ? codexGoals(conversation) : mistyGoals(conversation, hostId);
