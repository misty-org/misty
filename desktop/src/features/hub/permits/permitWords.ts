import type { Answer, PermitDone, PermitPart, Reach } from "@api/native/permit";

export const reachWords: Record<Reach, { label: string; description?: string }> = {
  websites: { label: "Websites", description: "In pages agents open themselves, signed out." },
  local_servers: {
    label: "Servers on this computer",
    description: "Pages on localhost, such as the app you are building.",
  },
  signed_in_tabs: {
    label: "Your signed-in tabs",
    description: "Reading, clicking and typing in tabs you opened. Never in private ones.",
  },
  screen: {
    label: "This computer's screen",
    description: "Seeing, clicking and typing in any app.",
  },
  terminals: { label: "Your open terminals" },
  other_computers: { label: "Your other computers" },
  mcp_servers: { label: "MCP servers" },
};

const everyoneAnswers: { value: Answer; label: string }[] = [
  { value: "yes", label: "Yes" },
  { value: "ask", label: "Ask" },
  { value: "no", label: "No" },
];

/** An exception can only be stricter, so what it leaves out is what holds for every agent. */
export const answerOptions = (exception: boolean) =>
  exception
    ? [{ value: "yes" as const, label: "As others" }, ...everyoneAnswers.slice(1)]
    : everyoneAnswers;

export const currencies = [
  ...["USD", "EUR", "GBP", "CAD", "AUD", "NZD", "CHF", "JPY", "INR", "SEK", "NOK", "DKK", "PLN"],
  ...["MXN", "BRL", "SGD", "HKD"],
];

/** Whole amounts without decimals. Every currency is counted in hundredths here. */
export function money(cents: number, currency: string): string {
  const digits = cents % 100 === 0 ? 0 : 2;
  return new Intl.NumberFormat(undefined, {
    style: "currency",
    currency,
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(cents / 100);
}

const most = 1_000_000;

/** What someone typed as an amount, in hundredths. Null is no amount, and undefined can't be read as one. */
export function centsOf(typed: string): number | null | undefined {
  const text = typed.trim();
  if (!text) return null;
  const plain = text.replace(/^[^\d.,-]+|[^\d.,-]+$/g, "");
  if (!/^\d+([.,]\d{1,2})?$/.test(plain)) return undefined;
  const amount = Number(plain.replace(",", "."));
  return amount <= most ? Math.round(amount * 100) : undefined;
}

export const amountText = (cents: number | null): string =>
  cents === null ? "" : (cents / 100).toFixed(cents % 100 === 0 ? 0 : 2);

export const noPart: PermitPart = {
  reach: {},
  alone: null,
  monthCents: null,
  purchaseCents: null,
};

/** What an exception comes to, such as `Asks first: Websites. Never: Your open terminals.` */
export function partInShort(part: PermitPart, currency: string): string {
  const those = (wanted: Answer) =>
    (Object.keys(reachWords) as Reach[])
      .filter((reach) => part.reach[reach] === wanted)
      .map((reach) => reachWords[reach].label)
      .join(", ");
  const [asks, never] = [those("ask"), those("no")];
  return (
    [
      asks && `Asks first: ${asks}.`,
      never && `Never: ${never}.`,
      part.alone === "ask" && "Asks before changes in work you didn't start.",
      part.alone === "no" && "Only looks in work you didn't start.",
      part.monthCents !== null && `At most ${money(part.monthCents, currency)} in 30 days.`,
      part.purchaseCents !== null && `At most ${money(part.purchaseCents, currency)} a purchase.`,
    ]
      .filter(Boolean)
      .join(" ") || "As every other agent, so far."
  );
}

const results: Record<PermitDone["result"], string> = {
  done: "Done",
  failed: "Didn't work",
  refused: "Refused",
  unknown: "Cut off, so it may have been done",
};

export function doneInShort(done: PermitDone): string {
  if (done.result !== "done") return results[done.result];
  return done.by === "you" ? "You said yes" : "Done";
}
