import { invoke } from "./invoke";

export type Answer = "yes" | "ask" | "no";

export const reaches = [
  "websites",
  "local_servers",
  "signed_in_tabs",
  "screen",
  "terminals",
  "other_computers",
  "mcp_servers",
] as const;
export type Reach = (typeof reaches)[number];

/** What one part of the permit says. What it leaves out holds nothing back. */
export interface PermitPart {
  reach: Partial<Record<Reach, Answer>>;
  /** Changes by work the person didn't start themselves. */
  alone: Answer | null;
  /** What agents may spend by themselves in 30 days, in hundredths. */
  monthCents: number | null;
  purchaseCents: number | null;
}

/** An agent's program, a project's folder, a chat or a Bot. */
export interface PermitWhom {
  kind: "provider" | "project" | "chat" | "bot";
  id: string;
}

export interface PermitException {
  for: PermitWhom;
  name: string;
  part: PermitPart;
}

export interface LastingYes {
  id: string;
  label: string;
  /** Empty when it counts in every chat. */
  chat: string;
  /** In seconds, as every time here. */
  since: number;
  until: number | null;
}

export interface Permit {
  everyone: PermitPart;
  exceptions: PermitException[];
  currency: string;
  spentCents: number;
  yeses: LastingYes[];
  outside: { folder: string; since: number }[];
}

export interface PermitDone {
  at: number;
  action: string;
  title: string;
  target?: string;
  provider?: string;
  chat?: string;
  /** `permit`, `you`, or the rule that refused it. */
  by: string;
  result: "done" | "failed" | "refused" | "unknown";
}

export interface ProviderRule {
  provider: string;
  rule: string;
  answer: Answer;
}

export const permitRead = (): Promise<Permit> => invoke("permit_read");
export const permitRecord = (): Promise<PermitDone[]> => invoke("permit_record");
export const permitProviderRules = (): Promise<ProviderRule[]> => invoke("permit_provider_rules");

/**
 * Changes what holds for everyone (no `whom`) or for one exception. Without a part the exception goes. What lets agents
 * do more first asks for Touch ID or the computer's password.
 */
export const permitSet = (
  whom: PermitWhom | null,
  name: string,
  part: PermitPart | null,
): Promise<void> => invoke("permit_set", { whom, name, part });

export const permitCurrencySet = (currency: string): Promise<void> =>
  invoke("permit_currency_set", { currency });
export const permitYesTakeBack = (id: string): Promise<void> =>
  invoke("permit_yes_take_back", { id });
export const permitOutsideTakeBack = (folder: string): Promise<void> =>
  invoke("permit_outside_take_back", { folder });
