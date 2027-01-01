/** How many lines the background program keeps of a terminal. Older ones are gone once there are more. */
const MOST_LINES = 5_000;
/** How many lines must match before a read counts as the same output moved up. */
const SURE = 5;
const KEPT_READS = 24;

/** What a terminal says as it asks for something nobody should see typed. */
const ASKS_SECRET =
  /\b(password|passphrase|passcode|pin|one-time code|verification code|security code|otp|token|secret)\b[^\n]{0,80}[:?]\s*$/i;

export const linesOf = (text: string) =>
  text
    .trimEnd()
    .split("\n")
    .map((line) => line.trimEnd());

export const asksSecret = (lines: readonly string[]) => ASKS_SECRET.test(lines.at(-1) ?? "");

/**
 * What came after an earlier read, or null when the two have nothing in common, as after the screen was cleared. The
 * last line of a read may have been half written, so it comes again once it changed.
 */
export function linesAfter(before: readonly string[], now: readonly string[]): string[] | null {
  const whole = before.slice(0, -1);
  const last = before.at(-1);
  const moved = before.length >= MOST_LINES - 1 || now.length >= MOST_LINES - 1;
  for (let gone = 0; gone <= whole.length; gone++) {
    if (gone && (!moved || whole.length - gone < SURE)) break;
    if (!whole.every((line, index) => index < gone || line === now[index - gone])) continue;
    const rest = now.slice(whole.length - gone);
    return rest[0] === last ? rest.slice(1) : rest;
  }
  return null;
}

const reads = new Map<string, { terminal: string; lines: string[] }>();

/** Remembers a read, and gives the cursor that leads back to it. */
export function rememberRead(terminal: string, lines: string[]): string {
  const cursor = crypto.randomUUID().slice(0, 8);
  reads.set(cursor, { terminal, lines });
  for (const old of reads.keys()) {
    if (reads.size <= KEPT_READS) break;
    reads.delete(old);
  }
  return cursor;
}

export function readAt(terminal: string, cursor: string): string[] | undefined {
  const read = reads.get(cursor);
  return read?.terminal === terminal ? read.lines : undefined;
}
