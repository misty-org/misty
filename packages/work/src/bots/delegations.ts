import type { BotExchangeRecord, BotExchangeState } from "./bot_exchange_types";

export const exchangeStates: Record<
  BotExchangeState,
  { label: string; tone?: "green" | "amber" | "red" }
> = {
  pending_approval: { label: "Needs approval", tone: "amber" },
  queued: { label: "Queued", tone: "amber" },
  running: { label: "Running", tone: "amber" },
  completed: { label: "Completed", tone: "green" },
  refused: { label: "Refused", tone: "red" },
  expired: { label: "Expired" },
  canceled: { label: "Canceled" },
};

export const exchangeIsOpen = ({ state }: BotExchangeRecord) =>
  state === "pending_approval" || state === "queued" || state === "running";
