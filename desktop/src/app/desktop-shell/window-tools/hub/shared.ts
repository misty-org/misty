import { confirmAction, useConfirmRequest } from "@shared/lib/confirmAction";
import type { HubPart, HubSection } from "@shared/lib/hubRoute";

export type Input = Record<string, unknown>;

export const text = (value: unknown) => (typeof value === "string" ? value.trim() : "");

/** A field that was given, also an empty one or false. */
export const has = (input: Input, field: string) =>
  input[field] !== undefined && input[field] !== null;

/** The agent stops waiting for an answer a little after this. */
const WAIT_MS = 150_000;

/** Asks the owner in the app's own dialog. No answer in time is a no, and takes the question away. */
export async function ownerAgrees(message: string, title: string): Promise<boolean> {
  const answer = confirmAction(message, title);
  const { request } = useConfirmRequest.getState();
  const late = setTimeout(() => request?.answer(false), WAIT_MS);
  try {
    return await answer;
  } finally {
    clearTimeout(late);
  }
}

export async function needAgreement(message: string, title: string) {
  if (!(await ownerAgrees(message, title)))
    throw new Error("The owner didn't agree, so nothing changed. Ask them before you try again.");
}

/** Waits for long work as long as the agent does. Work that takes longer goes on, and `finished` is false. */
export async function waitFor<T>(
  work: Promise<T>,
): Promise<{ finished: true; value: T } | { finished: false }> {
  let late: ReturnType<typeof setTimeout> | undefined;
  const waited = new Promise<{ finished: false }>((resolve) => {
    late = setTimeout(() => resolve({ finished: false }), WAIT_MS);
  });
  try {
    return await Promise.race([work.then((value) => ({ finished: true as const, value })), waited]);
  } finally {
    clearTimeout(late);
  }
}

/** Where the owner does what an agent can't, for the end of a sentence. */
export const ownerPlace = (section: HubPart | HubSection) =>
  `Show them where with hub_open ${section}.`;

export const dateOf = (ms: number | null | undefined) => (ms ? new Date(ms).toISOString() : null);

/** An address without what somebody may have signed in with. */
export function plainAddress(address: string): string {
  if (!URL.canParse(address)) return "";
  const { protocol, host, pathname } = new URL(address);
  return `${protocol}//${host}${pathname}`;
}
